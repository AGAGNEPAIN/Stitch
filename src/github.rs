use crate::config::Config;
use crate::model::{Caps, Check, CheckState, Ci, Details, MergeMethod, MergeState, Pr, PrCommit, Review, TicketMatcher};
use anyhow::{Context, Result, anyhow, bail};
use chrono::{DateTime, Utc};
use reqwest::{StatusCode, header};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::process::Command;

mod actions;

const API: &str = "https://api.github.com";

/// Résout le jeton : config, puis variables d'environnement, puis `gh auth token`.
/// Lancée depuis le Finder, l'app n'a pas le PATH du shell : on essaie les emplacements usuels de `gh`.
pub fn resolve_token(cfg: &Config) -> Result<String> {
    if let Some(t) = cfg.token.as_ref().filter(|t| !t.is_empty()) {
        return Ok(t.clone());
    }
    for var in ["GITHUB_TOKEN", "GH_TOKEN"] {
        if let Ok(t) = std::env::var(var)
            && !t.is_empty() {
                return Ok(t);
            }
    }
    for gh in ["/opt/homebrew/bin/gh", "/usr/local/bin/gh", "gh"] {
        if let Ok(out) = Command::new(gh).args(["auth", "token"]).output() {
            let token = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if out.status.success() && !token.is_empty() {
                return Ok(token);
            }
        }
    }
    bail!("Aucun jeton GitHub trouvé. Lance `gh auth login`, ou renseigne `token` dans ~/.config/pr-viewer/config.toml.")
}

/// Client HTTP authentifié, partagé entre la synchro et les actions.
#[derive(Clone)]
pub struct Api {
    http: reqwest::Client,
    token: String,
}

impl Api {
    pub fn new(token: String) -> Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent("pr-viewer")
            .timeout(std::time::Duration::from_secs(30))
            .build()?;
        Ok(Self { http, token })
    }

    /// Client factice du mode démo : les actions sont simulées.
    pub fn demo() -> Self {
        Self { http: reqwest::Client::new(), token: "demo".into() }
    }
    pub fn is_demo(&self) -> bool {
        self.token == "demo"
    }

    /// Requête ou mutation GraphQL ; les erreurs GraphQL deviennent des `Err` lisibles.
    pub async fn graphql(&self, query: &str, variables: Value) -> Result<Value> {
        let res = self
            .http
            .post(format!("{API}/graphql"))
            .bearer_auth(&self.token)
            .json(&json!({ "query": query, "variables": variables }))
            .send()
            .await
            .context("GitHub injoignable")?;
        if res.status() == StatusCode::UNAUTHORIZED {
            bail!("Jeton GitHub refusé (401). Relance `gh auth login`.");
        }
        let body: Value = res.error_for_status()?.json().await?;
        if let Some(errors) = body.get("errors").and_then(Value::as_array).filter(|e| !e.is_empty()) {
            let msgs: Vec<&str> = errors.iter().filter_map(|e| e["message"].as_str()).collect();
            bail!("{}", msgs.join(" · "));
        }
        body.get("data").cloned().ok_or_else(|| anyhow!("Réponse GitHub sans données"))
    }
}

/// Description et checks d'une PR, chargés à la demande (à l'ouverture du panneau de détails).
const DETAILS_QUERY: &str = r#"
query($id: ID!) {
  node(id: $id) {
    ... on PullRequest {
      bodyHTML
      allCommits: commits(first: 100) {
        totalCount
        nodes { commit { abbreviatedOid messageHeadline committedDate url author { name user { login } } } }
      }
      commits(last: 1) {
        nodes {
          commit {
            statusCheckRollup {
              contexts(first: 100) {
                totalCount
                nodes {
                  __typename
                  ... on CheckRun {
                    name status conclusion detailsUrl startedAt completedAt
                    checkSuite { workflowRun { workflow { name } } }
                  }
                  ... on StatusContext { context state targetUrl }
                }
              }
            }
          }
        }
      }
    }
  }
}"#;

impl Api {
    /// Charge la description et les checks d'une PR.
    pub async fn details(&self, pr: &Pr) -> Result<Details> {
        if self.is_demo() {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            return Ok(demo_details(pr));
        }
        let data = self.graphql(DETAILS_QUERY, json!({ "id": pr.id })).await?;
        let node = &data["node"];
        if node.is_null() {
            bail!("PR introuvable (supprimée ou inaccessible ?)");
        }
        Ok(parse_details(node))
    }
}

fn parse_details(node: &Value) -> Details {
    let contexts = &node["commits"]["nodes"][0]["commit"]["statusCheckRollup"]["contexts"];
    let mut checks: Vec<Check> = contexts["nodes"]
        .as_array()
        .map(|nodes| nodes.iter().filter_map(parse_check).collect())
        .unwrap_or_default();
    checks.sort_by(|a, b| a.state.cmp(&b.state).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    let commits: Vec<PrCommit> = node["allCommits"]["nodes"]
        .as_array()
        .map(|nodes| nodes.iter().filter_map(parse_commit).collect())
        .unwrap_or_default();
    Details {
        body_html: node["bodyHTML"].as_str().unwrap_or_default().to_string(),
        total_checks: contexts["totalCount"].as_u64().map_or(checks.len(), |n| n as usize),
        checks,
        total_commits: node["allCommits"]["totalCount"].as_u64().map_or(commits.len(), |n| n as usize),
        commits,
    }
}

fn parse_commit(v: &Value) -> Option<PrCommit> {
    let c = &v["commit"];
    Some(PrCommit {
        sha: c["abbreviatedOid"].as_str()?.to_string(),
        headline: c["messageHeadline"].as_str().unwrap_or_default().to_string(),
        author: c["author"]["user"]["login"].as_str().or(c["author"]["name"].as_str()).unwrap_or_default().to_string(),
        date: c["committedDate"].as_str().and_then(|s| DateTime::parse_from_rfc3339(s).ok()).map(|d| d.with_timezone(&Utc)),
        url: c["url"].as_str().map(String::from),
    })
}

fn parse_check(v: &Value) -> Option<Check> {
    match v["__typename"].as_str()? {
        "CheckRun" => {
            let state = match v["status"].as_str() {
                Some("COMPLETED") => match v["conclusion"].as_str() {
                    Some("SUCCESS") => CheckState::Success,
                    Some("SKIPPED" | "NEUTRAL" | "STALE") => CheckState::Skipped,
                    Some("CANCELLED") => CheckState::Cancelled,
                    _ => CheckState::Failure,
                },
                // QUEUED, IN_PROGRESS, WAITING, PENDING, REQUESTED
                _ => CheckState::Running,
            };
            let time = |key: &str| {
                v[key].as_str().and_then(|s| DateTime::parse_from_rfc3339(s).ok()).map(|d| d.with_timezone(&Utc))
            };
            let duration_secs = match (time("startedAt"), time("completedAt")) {
                (Some(start), Some(end)) => Some(end.signed_duration_since(start).num_seconds().max(0)),
                _ => None,
            };
            Some(Check {
                name: v["name"].as_str()?.to_string(),
                group: v["checkSuite"]["workflowRun"]["workflow"]["name"].as_str().map(String::from),
                state,
                url: v["detailsUrl"].as_str().map(String::from),
                duration_secs,
            })
        }
        "StatusContext" => Some(Check {
            name: v["context"].as_str()?.to_string(),
            group: None,
            state: match v["state"].as_str() {
                Some("SUCCESS") => CheckState::Success,
                Some("PENDING" | "EXPECTED") => CheckState::Running,
                _ => CheckState::Failure,
            },
            url: v["targetUrl"].as_str().map(String::from),
            duration_secs: None,
        }),
        _ => None,
    }
}

/// État de synchro : le client et la date de dernière modification des notifications.
pub struct GitHub {
    pub api: Api,
    last_modified: Option<String>,
}

pub struct Snapshot {
    pub login: String,
    pub prs: Vec<Pr>,
}

const QUERY: &str = r#"
fragment P on PullRequest {
  id number state title body url isDraft createdAt updatedAt headRefName headRefOid additions deletions reviewDecision
  mergeStateStatus isCrossRepository
  viewerCanClose viewerCanUpdate viewerCanUpdateBranch viewerCanEnableAutoMerge viewerCanDisableAutoMerge
  autoMergeRequest { mergeMethod }
  headRef { id }
  author { login avatarUrl(size: 48) }
  repository {
    name owner { login } viewerPermission viewerDefaultMergeMethod
    mergeCommitAllowed squashMergeAllowed rebaseMergeAllowed deleteBranchOnMerge
  }
  reviewRequests(first: 20) { nodes { requestedReviewer { ... on User { login } ... on Team { slug } } } }
  latestOpinionatedReviews(first: 20) { nodes { state } }
  commits(last: 1) { nodes { commit { statusCheckRollup { state } } } }
}
query($mine: String!, $review: String!, $reviewed: String!) {
  viewer { login }
  mine: search(query: $mine, type: ISSUE, first: 50) { nodes { ...P } }
  review: search(query: $review, type: ISSUE, first: 50) { nodes { ...P } }
  reviewed: search(query: $reviewed, type: ISSUE, first: 50) { nodes { ...P } }
}"#;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Node {
    id: String,
    number: u64,
    /// Lu en direct, contrairement à l'index de recherche qui garde une PR mergée « ouverte » quelques secondes.
    #[serde(default)]
    state: Option<String>,
    title: String,
    body: String,
    url: String,
    is_draft: bool,
    updated_at: DateTime<Utc>,
    created_at: DateTime<Utc>,
    head_ref_name: String,
    head_ref_oid: String,
    merge_state_status: String,
    is_cross_repository: bool,
    viewer_can_close: bool,
    viewer_can_update: bool,
    viewer_can_update_branch: bool,
    viewer_can_enable_auto_merge: bool,
    viewer_can_disable_auto_merge: bool,
    auto_merge_request: Option<Value>,
    head_ref: Option<IdNode>,
    additions: u64,
    deletions: u64,
    review_decision: Option<String>,
    author: Option<Author>,
    repository: Repo,
    review_requests: Conn<ReviewRequest>,
    latest_opinionated_reviews: Conn<State>,
    commits: Conn<CommitNode>,
}
#[derive(Deserialize)]
struct Login {
    login: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Author {
    login: String,
    avatar_url: Option<String>,
}
#[derive(Deserialize)]
struct IdNode {
    id: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Repo {
    name: String,
    owner: Login,
    viewer_permission: Option<String>,
    viewer_default_merge_method: String,
    merge_commit_allowed: bool,
    squash_merge_allowed: bool,
    rebase_merge_allowed: bool,
    delete_branch_on_merge: bool,
}
#[derive(Deserialize)]
struct Conn<T> {
    nodes: Vec<Option<T>>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReviewRequest {
    requested_reviewer: Option<Value>,
}
#[derive(Deserialize)]
struct State {
    state: String,
}
#[derive(Deserialize)]
struct CommitNode {
    commit: Commit,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Commit {
    status_check_rollup: Option<State>,
}

impl GitHub {
    pub fn new(token: String) -> Result<Self> {
        Ok(Self { api: Api::new(token)?, last_modified: None })
    }

    /// Récupère mes PR, les reviews qui me sont demandées et celles que j'ai déjà reviewées.
    pub async fn fetch(&self, cfg: &Config) -> Result<Snapshot> {
        let mut base = "is:pr is:open archived:false".to_string();
        for org in &cfg.orgs {
            base.push_str(&format!(" org:{org}"));
        }
        let vars = json!({
            "mine": format!("{base} author:@me"),
            "review": format!("{base} review-requested:@me"),
            "reviewed": format!("{base} reviewed-by:@me -author:@me"),
        });
        let data = self.api.graphql(QUERY, vars).await?;
        let login = data["viewer"]["login"].as_str().unwrap_or_default().to_string();

        let matcher = TicketMatcher::new(&cfg.ticket_prefixes);
        let mut prs: HashMap<String, Pr> = HashMap::new();
        for (alias, requested) in [("mine", false), ("reviewed", false), ("review", true)] {
            let nodes = data[alias]["nodes"].as_array().cloned().unwrap_or_default();
            for raw in nodes {
                // Les résultats non-PR arrivent sous forme d'objets vides : on les ignore.
                let Ok(node) = serde_json::from_value::<Node>(raw) else { continue };
                if node.state.as_deref().is_some_and(|s| s != "OPEN") {
                    continue;
                }
                let pr = to_pr(node, &login, requested, &matcher);
                prs.insert(pr.id.clone(), pr);
            }
        }
        // Ordre stable : permet de ne pas redessiner l'interface quand rien n'a changé.
        let mut prs: Vec<Pr> = prs.into_values().collect();
        prs.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(Snapshot { login, prs })
    }

    /// Poll léger de /notifications : un 304 ne consomme pas de quota.
    /// Renvoie (quelque chose a changé ?, délai minimal avant le prochain poll en secondes).
    pub async fn notifications_changed(&mut self) -> Result<(bool, u64)> {
        let mut req = self
            .api
            .http
            .get(format!("{API}/notifications"))
            .bearer_auth(&self.api.token)
            .header(header::ACCEPT, "application/vnd.github+json");
        if let Some(lm) = &self.last_modified {
            req = req.header(header::IF_MODIFIED_SINCE, lm);
        }
        let res = req.send().await?;
        let interval = res
            .headers()
            .get("x-poll-interval")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse().ok())
            .unwrap_or(60u64);
        match res.status() {
            StatusCode::NOT_MODIFIED => Ok((false, interval)),
            s if s.is_success() => {
                let first = self.last_modified.is_none();
                self.last_modified = res
                    .headers()
                    .get(header::LAST_MODIFIED)
                    .and_then(|v| v.to_str().ok())
                    .map(String::from);
                // Le premier appel sert de référence : rien n'a « changé » depuis le chargement initial.
                Ok((!first, interval))
            }
            // Jeton sans accès aux notifications (ex. fine-grained) : on retombe sur le rechargement périodique.
            StatusCode::FORBIDDEN | StatusCode::UNAUTHORIZED => Ok((false, interval.max(120))),
            s => bail!("/notifications a répondu {s}"),
        }
    }
}

fn to_pr(n: Node, me: &str, requested: bool, matcher: &TicketMatcher) -> Pr {
    let avatar_url = n.author.as_ref().and_then(|a| a.avatar_url.clone()).unwrap_or_default();
    let author = n.author.map(|a| a.login).unwrap_or_else(|| "ghost".into());
    let mine = author.eq_ignore_ascii_case(me);
    let approvals = n
        .latest_opinionated_reviews
        .nodes
        .iter()
        .flatten()
        .filter(|r| r.state == "APPROVED")
        .count();
    let pending: Vec<String> = n
        .review_requests
        .nodes
        .iter()
        .flatten()
        .filter_map(|r| r.requested_reviewer.as_ref())
        .filter_map(|v| v.get("login").or_else(|| v.get("slug")).and_then(Value::as_str))
        .map(String::from)
        .collect();

    let review = if requested && !mine {
        Review::RequestedFromMe
    } else if n.is_draft {
        Review::Draft
    } else {
        match n.review_decision.as_deref() {
            Some("CHANGES_REQUESTED") => Review::ChangesRequested,
            Some("APPROVED") => Review::Approved(approvals.max(1)),
            _ if approvals > 0 && pending.is_empty() => Review::Approved(approvals),
            _ => Review::Pending(pending),
        }
    };

    let ci = n
        .commits
        .nodes
        .into_iter()
        .flatten()
        .next()
        .and_then(|c| c.commit.status_check_rollup)
        .map(|s| match s.state.as_str() {
            "SUCCESS" => Ci::Ok,
            "FAILURE" | "ERROR" => Ci::Fail,
            _ => Ci::Running,
        })
        .unwrap_or(Ci::None);

    let repo = &n.repository;
    let mut merge_methods = Vec::new();
    for (allowed, m) in [
        (repo.squash_merge_allowed, MergeMethod::Squash),
        (repo.merge_commit_allowed, MergeMethod::Merge),
        (repo.rebase_merge_allowed, MergeMethod::Rebase),
    ] {
        if allowed {
            merge_methods.push(m);
        }
    }
    let default_method = MergeMethod::parse(&repo.viewer_default_merge_method)
        .filter(|m| merge_methods.contains(m))
        .or(merge_methods.first().copied())
        .unwrap_or(MergeMethod::Merge);
    let caps = Caps {
        can_merge: matches!(repo.viewer_permission.as_deref(), Some("WRITE" | "MAINTAIN" | "ADMIN")),
        can_close: n.viewer_can_close,
        can_update: n.viewer_can_update,
        can_update_branch: n.viewer_can_update_branch,
        can_enable_auto_merge: n.viewer_can_enable_auto_merge,
        can_disable_auto_merge: n.viewer_can_disable_auto_merge,
        auto_merge: n.auto_merge_request.is_some(),
        merge_methods,
        default_method,
        delete_branch_on_merge: repo.delete_branch_on_merge,
        head_ref_id: if n.is_cross_repository { None } else { n.head_ref.map(|r| r.id) },
        head_oid: n.head_ref_oid.clone(),
        merge_state: MergeState::parse(&n.merge_state_status),
    };

    Pr {
        caps,
        draft: n.is_draft,
        cross_repo: n.is_cross_repository,
        ticket: matcher.extract(&n.title, &n.head_ref_name),
        refs: crate::model::parse_refs(&n.body, &n.repository.owner.login, &n.repository.name),
        linked: Vec::new(),
        owner: n.repository.owner.login,
        id: n.id,
        number: n.number,
        title: n.title,
        url: n.url,
        repo: n.repository.name,
        branch: n.head_ref_name,
        author,
        avatar_url,
        mine,
        review,
        ci,
        additions: n.additions,
        deletions: n.deletions,
        updated_at: n.updated_at,
        created_at: n.created_at,
    }
}

/// Description et checks fictifs du mode démo ; les checks suivent l'état CI de la PR.
fn demo_details(pr: &Pr) -> Details {
    let check = |name: &str, group: &str, state: CheckState, secs: i64| Check {
        name: name.into(),
        group: Some(group.into()),
        state,
        url: Some(format!("{}/checks", pr.url)),
        duration_secs: (state != CheckState::Running).then_some(secs),
    };
    let (lint, unit, e2e) = match pr.ci {
        Ci::Ok => (CheckState::Success, CheckState::Success, CheckState::Success),
        Ci::Fail => (CheckState::Success, CheckState::Failure, CheckState::Skipped),
        Ci::Running => (CheckState::Success, CheckState::Running, CheckState::Running),
        Ci::None => (CheckState::Skipped, CheckState::Skipped, CheckState::Skipped),
    };
    let mut checks = if pr.ci == Ci::None {
        Vec::new()
    } else {
        vec![
            check("lint", "CI", lint, 41),
            check("tests unitaires", "CI", unit, 187),
            check("e2e", "CI", e2e, 412),
            check("build", "CI", CheckState::Success, 96),
        ]
    };
    checks.sort_by(|a, b| a.state.cmp(&b.state).then_with(|| a.name.cmp(&b.name)));
    let now = Utc::now();
    let commit = |sha: &str, headline: &str, mins: i64| PrCommit {
        sha: sha.into(),
        headline: headline.into(),
        author: pr.author.clone(),
        date: Some(now - chrono::Duration::minutes(mins)),
        url: Some(format!("{}/commits", pr.url)),
    };
    let commits = vec![
        commit("a1b2c3d", "Premier jet de la fonctionnalité", 2900),
        commit("e4f5a6b", "Ajoute les tests", 1500),
        commit("9c8d7e6", "Corrige les erreurs de lint", 120),
    ];
    Details {
        body_html: format!(
            "<h2>Contexte</h2><p>{}</p><h2>Changements</h2><ul><li>Nouvelle logique côté serveur</li><li>Tests ajoutés</li></ul>\
             <p>Voir aussi <a href=\"{}\">la PR sur GitHub</a>.</p><ul class=\"contains-task-list\">\
             <li class=\"task-list-item\"><input type=\"checkbox\" checked disabled> Tests</li>\
             <li class=\"task-list-item\"><input type=\"checkbox\" disabled> Doc</li></ul>",
            pr.title, pr.url
        ),
        total_checks: checks.len(),
        checks,
        total_commits: commits.len(),
        commits,
    }
}

/// Données fictives pour tester l'interface sans GitHub : `PR_VIEWER_DEMO=1 cargo run`.
pub fn demo_snapshot() -> Snapshot {
    let now = Utc::now();
    let m = TicketMatcher::new(&[]);
    let mk = |n: u64, repo: &str, title: &str, branch: &str, author: &str, review: Review, ci: Ci, add: u64, del: u64, mins: i64| Pr {
        id: format!("{repo}#{n}"),
        number: n,
        title: title.into(),
        url: format!("https://github.com/acme/{repo}/pull/{n}"),
        owner: "acme".into(),
        repo: repo.into(),
        branch: branch.into(),
        author: author.into(),
        avatar_url: String::new(),
        cross_repo: false,
        refs: Vec::new(),
        linked: Vec::new(),
        mine: author == "antoine",
        ticket: m.extract(title, branch),
        draft: review == Review::Draft,
        caps: Caps::demo(review == Review::Draft),
        review,
        ci,
        additions: add,
        deletions: del,
        updated_at: now - chrono::Duration::minutes(mins),
        created_at: now - chrono::Duration::minutes(mins + 1440),
    };
    let link = |mut p: Pr, refs: &[(&str, u64)]| {
        p.refs = refs.iter().map(|(r, n)| crate::model::PrRef::new("acme", r, *n)).collect();
        p
    };
    let state = |mut p: Pr, st: MergeState, auto: bool| {
        p.caps.merge_state = st;
        p.caps.auto_merge = auto;
        p
    };
    Snapshot {
        login: "antoine".into(),
        prs: vec![
            // Sans ticket : liées uniquement par leur description.
            link(mk(1911, "front", "feat: bandeau de consentement cookies", "feat/cookies", "antoine", Review::Approved(1), Ci::Ok, 184, 20, 45), &[("api", 2350)]),
            mk(2350, "api", "feat: endpoint de consentement", "feat/consent", "antoine", Review::Approved(2), Ci::Ok, 92, 8, 90),
            // Sans ticket, mais cite une PR de LW-1517 : rejoint la feature.
            link(mk(415, "back-office", "feat: écran de validation des justificatifs", "feat/validation", "karim", Review::RequestedFromMe, Ci::Ok, 210, 31, 600), &[("api", 2331)]),
            mk(2318, "api", "feat: [LW-1482] échéancier de paiement", "feat/LW-1482-paiement", "antoine", Review::Approved(2), Ci::Ok, 412, 37, 2880),
            state(mk(1904, "front", "feat: choix du paiement en 3 fois", "feat/LW-1482-checkout", "antoine", Review::ChangesRequested, Ci::Ok, 268, 54, 2700), MergeState::Dirty, false),
            mk(877, "back-office", "LW-1482 suivi des échéances", "x", "julie", Review::RequestedFromMe, Ci::Running, 133, 12, 0),
            mk(2331, "api", "feat: LW-1517 upload des justificatifs", "y", "karim", Review::RequestedFromMe, Ci::Fail, 287, 19, 1440),
            mk(412, "workers", "feat: miniatures PDF", "feature/LW-1517-thumbs", "karim", Review::RequestedFromMe, Ci::Ok, 96, 4, 1400),
            mk(881, "back-office", "wip: LW-1530 vue semaine", "z", "antoine", Review::Draft, Ci::Ok, 540, 210, 180),
            state(mk(2340, "api", "feat: LW-1530 disponibilités par créneau", "w", "antoine", Review::Pending(vec!["theo".into()]), Ci::Ok, 158, 22, 360), MergeState::Behind, true),
            mk(2342, "api", "chore(deps): bump axios", "dependabot/npm/axios", "dependabot", Review::Pending(vec![]), Ci::Ok, 3, 3, 600),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_checks_and_sorts_failures_first() {
        let node = json!({
            "bodyHTML": "<p>Hello</p>",
            "allCommits": { "totalCount": 3, "nodes": [
                { "commit": { "abbreviatedOid": "a1b2c3d", "messageHeadline": "Premier jet", "committedDate": "2026-01-01T10:00:00Z",
                              "url": "https://github.com/acme/api/commit/a1b2c3d", "author": { "name": "Antoine", "user": { "login": "antoine" } } } },
                { "commit": { "abbreviatedOid": "e4f5a6b", "messageHeadline": "Sans compte GitHub", "committedDate": null,
                              "url": null, "author": { "name": "Julie", "user": null } } }
            ] },
            "commits": { "nodes": [{ "commit": { "statusCheckRollup": { "contexts": {
                "totalCount": 4,
                "nodes": [
                    { "__typename": "CheckRun", "name": "build", "status": "COMPLETED", "conclusion": "SUCCESS",
                      "detailsUrl": "https://x/1", "startedAt": "2026-01-01T10:00:00Z", "completedAt": "2026-01-01T10:01:30Z",
                      "checkSuite": { "workflowRun": { "workflow": { "name": "CI" } } } },
                    { "__typename": "CheckRun", "name": "test", "status": "COMPLETED", "conclusion": "FAILURE",
                      "detailsUrl": null, "startedAt": null, "completedAt": null, "checkSuite": null },
                    { "__typename": "CheckRun", "name": "e2e", "status": "IN_PROGRESS", "conclusion": null,
                      "detailsUrl": null, "startedAt": null, "completedAt": null, "checkSuite": null },
                    { "__typename": "StatusContext", "context": "ci/legacy", "state": "PENDING", "targetUrl": null },
                    { "__typename": "Other" }
                ]
            } } } }] }
        });
        let d = parse_details(&node);
        assert_eq!(d.body_html, "<p>Hello</p>");
        assert_eq!(d.total_checks, 4);
        let names: Vec<&str> = d.checks.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["test", "ci/legacy", "e2e", "build"]);
        assert_eq!(d.checks[0].state, CheckState::Failure);
        assert_eq!(d.checks[3].duration_secs, Some(90));
        assert_eq!(d.checks[3].group.as_deref(), Some("CI"));
        assert_eq!(d.count(CheckState::Running), 2);
        assert_eq!(d.total_commits, 3);
        assert_eq!(d.commits.len(), 2);
        assert_eq!(d.commits[0].author, "antoine");
        assert_eq!(d.commits[0].sha, "a1b2c3d");
        assert!(d.commits[0].date.is_some());
        assert_eq!(d.commits[1].author, "Julie", "sans compte GitHub : le nom du commit");
        assert!(d.commits[1].url.is_none());
    }

    #[test]
    fn no_checks_is_fine() {
        let d = parse_details(&json!({ "bodyHTML": "", "commits": { "nodes": [{ "commit": { "statusCheckRollup": null } }] } }));
        assert!(d.checks.is_empty());
        assert_eq!(d.total_checks, 0);
    }
}
