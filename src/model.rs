use chrono::{DateTime, Utc};
use regex::Regex;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub enum Review {
    Draft,
    /// Une review m'est demandée (directement ou via une équipe).
    RequestedFromMe,
    Approved(usize),
    ChangesRequested,
    /// En attente, avec les reviewers demandés (logins ou équipes).
    Pending(Vec<String>),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ci {
    Ok,
    Fail,
    Running,
    None,
}

/// État d'un check CI (check run GitHub Actions ou statut commit).
/// L'ordre des variantes est celui de l'affichage : les échecs d'abord.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CheckState {
    Failure,
    Running,
    Cancelled,
    Success,
    Skipped,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub name: String,
    /// Workflow d'origine (absent pour un simple statut de commit).
    pub group: Option<String>,
    pub state: CheckState,
    /// Page de détails / logs.
    pub url: Option<String>,
    pub duration_secs: Option<i64>,
}

/// Un commit de la PR.
#[derive(Debug, Clone, PartialEq)]
pub struct PrCommit {
    /// Identifiant abrégé (7 caractères).
    pub sha: String,
    /// Première ligne du message.
    pub headline: String,
    /// Login GitHub, à défaut le nom de l'auteur du commit.
    pub author: String,
    pub date: Option<DateTime<Utc>>,
    pub url: Option<String>,
}

/// Contenu chargé à l'ouverture d'une PR : description rendue par GitHub et détail des checks.
#[derive(Debug, Clone, PartialEq)]
pub struct Details {
    /// Description rendue en HTML par GitHub (déjà assainie côté GitHub).
    pub body_html: String,
    pub checks: Vec<Check>,
    /// Nombre total de checks sur le commit (peut dépasser `checks`, la requête en charge 100 max).
    pub total_checks: usize,
    /// Commits de la PR, du plus ancien au plus récent (100 au plus).
    pub commits: Vec<PrCommit>,
    pub total_commits: usize,
}

impl Details {
    pub fn count(&self, state: CheckState) -> usize {
        self.checks.iter().filter(|c| c.state == state).count()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pr {
    pub id: String,
    pub number: u64,
    pub title: String,
    pub url: String,
    pub owner: String,
    pub repo: String,
    pub branch: String,
    pub author: String,
    /// Photo de profil de l'auteur (vide si inconnue).
    pub avatar_url: String,
    pub mine: bool,
    pub review: Review,
    pub ci: Ci,
    pub additions: u64,
    pub deletions: u64,
    pub updated_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub ticket: Option<String>,
    pub draft: bool,
    /// PR ouverte depuis un fork : sa branche n'existe pas sur le repo.
    pub cross_repo: bool,
    /// Actions permises et paramètres de merge du repo.
    pub caps: Caps,
    /// PR citées dans la description.
    pub refs: Vec<PrRef>,
    /// Rempli au regroupement : PR de la liste liées à celle-ci (dans un sens ou l'autre).
    pub linked: Vec<String>,
}

impl Pr {
    pub fn reference(&self) -> PrRef {
        PrRef::new(&self.owner, &self.repo, self.number)
    }

    /// « front#1904 »
    pub fn short_ref(&self) -> String {
        format!("{}#{}", self.repo, self.number)
    }

    /// Demande une action de ma part : review à faire, ou ma PR bloquée.
    pub fn needs_me(&self) -> bool {
        match self.review {
            Review::RequestedFromMe => true,
            Review::Draft => false,
            Review::ChangesRequested => self.mine,
            _ => self.mine && self.ci == Ci::Fail,
        }
    }

    /// Ma PR approuvée, CI verte ou absente : prête à merger.
    pub fn ready(&self) -> bool {
        self.mine && matches!(self.review, Review::Approved(_)) && matches!(self.ci, Ci::Ok | Ci::None)
    }

    /// Faut-il proposer le bouton « Merger » sur la ligne ? Ma PR, CI verte ou absente, et :
    /// approuvée, ou sans review demandée quand GitHub la juge mergeable (repo sans review obligatoire).
    /// Une PR dont des reviews sont en attente n'est jamais proposée.
    pub fn merge_offered(&self) -> bool {
        self.mine
            && !self.draft
            && self.caps.can_merge
            && matches!(self.ci, Ci::Ok | Ci::None)
            && match &self.review {
                Review::Approved(_) => true,
                Review::Pending(reviewers) => reviewers.is_empty() && self.caps.merge_state == MergeState::Clean,
                Review::ChangesRequested | Review::Draft | Review::RequestedFromMe => false,
            }
    }

    pub fn requested_from_me(&self) -> bool {
        self.review == Review::RequestedFromMe
    }

    /// Mis à jour il y a moins de 5 minutes.
    pub fn is_fresh(&self, now: DateTime<Utc>) -> bool {
        now.signed_duration_since(self.updated_at).num_seconds() < 300
    }
}

// ---------------------------------------------------------------------------
// Actions possibles
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MergeMethod {
    Squash,
    Merge,
    Rebase,
}

impl MergeMethod {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "SQUASH" => Some(Self::Squash),
            "MERGE" => Some(Self::Merge),
            "REBASE" => Some(Self::Rebase),
            _ => None,
        }
    }
    pub fn api(self) -> &'static str {
        match self {
            Self::Squash => "SQUASH",
            Self::Merge => "MERGE",
            Self::Rebase => "REBASE",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Squash => "Squash and merge",
            Self::Merge => "Merge commit",
            Self::Rebase => "Rebase and merge",
        }
    }
}

/// `mergeStateStatus` de GitHub.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MergeState {
    Clean,
    /// Bloquée par les règles de protection (reviews, checks requis…).
    Blocked,
    /// En retard sur la branche de base.
    Behind,
    /// Conflits.
    Dirty,
    /// Mergeable, mais des checks non requis échouent.
    Unstable,
    Draft,
    Unknown,
}

impl MergeState {
    pub fn parse(s: &str) -> Self {
        match s {
            "CLEAN" | "HAS_HOOKS" => Self::Clean,
            "BLOCKED" => Self::Blocked,
            "BEHIND" => Self::Behind,
            "DIRTY" => Self::Dirty,
            "UNSTABLE" => Self::Unstable,
            "DRAFT" => Self::Draft,
            _ => Self::Unknown,
        }
    }
    /// Avertissement à afficher avant un merge.
    pub fn warning(self) -> Option<&'static str> {
        match self {
            Self::Blocked => Some("GitHub bloque le merge pour l’instant (review ou check requis manquant)."),
            Self::Behind => Some("La branche est en retard sur la base : mets-la à jour avant de merger."),
            Self::Dirty => Some("La PR a des conflits à résoudre."),
            Self::Unstable => Some("Des checks non obligatoires échouent."),
            Self::Draft => Some("La PR est encore en brouillon."),
            Self::Unknown => Some("GitHub calcule encore si la PR est mergeable."),
            Self::Clean => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Caps {
    /// Droit d'écriture sur le repo.
    pub can_merge: bool,
    pub can_close: bool,
    pub can_update: bool,
    pub can_update_branch: bool,
    pub can_enable_auto_merge: bool,
    pub can_disable_auto_merge: bool,
    /// Auto-merge déjà activé.
    pub auto_merge: bool,
    /// Méthodes autorisées par le repo, la préférée en premier.
    pub merge_methods: Vec<MergeMethod>,
    pub default_method: MergeMethod,
    /// Le repo supprime déjà la branche après merge.
    pub delete_branch_on_merge: bool,
    /// Ref de la branche (absente pour une PR venant d'un fork).
    pub head_ref_id: Option<String>,
    /// Commit de tête au moment de la synchro : le merge échoue si la branche a bougé depuis.
    pub head_oid: String,
    pub merge_state: MergeState,
}

impl Caps {
    pub fn demo(draft: bool) -> Self {
        Self {
            can_merge: true,
            can_close: true,
            can_update: true,
            can_update_branch: false,
            can_enable_auto_merge: !draft,
            can_disable_auto_merge: false,
            auto_merge: false,
            merge_methods: vec![MergeMethod::Squash, MergeMethod::Merge],
            default_method: MergeMethod::Squash,
            delete_branch_on_merge: false,
            head_ref_id: Some("demo".into()),
            head_oid: "0000000".into(),
            merge_state: if draft { MergeState::Draft } else { MergeState::Clean },
        }
    }
}

/// Une action sur une PR.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Merge { method: MergeMethod, delete_branch: bool },
    EnableAutoMerge { method: MergeMethod },
    DisableAutoMerge,
    Approve { comment: String },
    ReadyForReview,
    ConvertToDraft,
    UpdateBranch,
    Close,
}

impl Action {
    /// Message de succès.
    pub fn done(&self, pr: &str) -> String {
        match self {
            Action::Merge { delete_branch: true, .. } => format!("{pr} mergée, branche supprimée"),
            Action::Merge { .. } => format!("{pr} mergée"),
            Action::EnableAutoMerge { .. } => format!("Auto-merge activé sur {pr}"),
            Action::DisableAutoMerge => format!("Auto-merge désactivé sur {pr}"),
            Action::Approve { .. } => format!("{pr} approuvée"),
            Action::ReadyForReview => format!("{pr} prête pour review"),
            Action::ConvertToDraft => format!("{pr} repassée en brouillon"),
            Action::UpdateBranch => format!("Branche de {pr} mise à jour"),
            Action::Close => format!("{pr} fermée"),
        }
    }
    /// La PR disparaît de la liste (on la retire sans attendre la synchro).
    pub fn removes_pr(&self) -> bool {
        matches!(self, Action::Merge { .. } | Action::Close)
    }
}

// ---------------------------------------------------------------------------
// Liens entre PR dans les descriptions
// ---------------------------------------------------------------------------

/// Référence à une PR, normalisée en minuscules pour la comparaison.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PrRef {
    pub owner: String,
    pub repo: String,
    pub number: u64,
}

impl PrRef {
    pub fn new(owner: &str, repo: &str, number: u64) -> Self {
        Self { owner: owner.to_lowercase(), repo: repo.to_lowercase(), number }
    }
}

/// Extrait les PR citées dans une description :
/// `https://github.com/org/repo/pull/12`, `org/repo#12`, et `#12` (même repo).
/// Les blocs de code sont ignorés.
pub fn parse_refs(body: &str, owner: &str, repo: &str) -> Vec<PrRef> {
    use std::sync::LazyLock;
    static CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)```.*?```|`[^`\n]*`").unwrap());
    static URL: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"https?://github\.com/([\w.-]+)/([\w.-]+)/(?:pull|issues)/(\d+)").unwrap());
    static FULL: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?:^|[^\w/.-])([\w.-]+)/([\w.-]+)#(\d+)\b").unwrap());
    static SHORT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:^|[\s(\[,;:])#(\d+)\b").unwrap());

    let text = CODE.replace_all(body, " ");
    let mut out: Vec<PrRef> = Vec::new();
    let mut push = |r: PrRef| {
        if !out.contains(&r) {
            out.push(r);
        }
    };
    let without_urls = URL.replace_all(&text, |c: &regex::Captures| {
        if let Ok(n) = c[3].parse() {
            push(PrRef::new(&c[1], &c[2], n));
        }
        " "
    });
    for c in FULL.captures_iter(&without_urls) {
        if let Ok(n) = c[3].parse() {
            push(PrRef::new(&c[1], &c[2], n));
        }
    }
    for c in SHORT.captures_iter(&without_urls) {
        if let Ok(n) = c[1].parse() {
            push(PrRef::new(owner, repo, n));
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Extraction de la clé de ticket
// ---------------------------------------------------------------------------

pub struct TicketMatcher {
    re: Regex,
}

impl TicketMatcher {
    /// Avec des préfixes : insensible à la casse (`feat/lw-1482-x` → `LW-1482`).
    /// Sans préfixe : toute clé en majuscules, hors faux positifs courants.
    pub fn new(prefixes: &[String]) -> Self {
        let pattern = if prefixes.is_empty() {
            r"(?:^|[^A-Za-z0-9])([A-Z][A-Z0-9]{1,9})-(\d{1,6})(?:[^0-9]|$)".to_string()
        } else {
            let alts: Vec<String> = prefixes.iter().map(|p| regex::escape(p)).collect();
            format!(r"(?i)(?:^|[^A-Za-z0-9])({})-(\d{{1,6}})(?:[^0-9]|$)", alts.join("|"))
        };
        Self { re: Regex::new(&pattern).expect("regex de ticket valide") }
    }

    fn find(&self, text: &str) -> Option<String> {
        const IGNORED: [&str; 6] = ["UTF", "ISO", "RFC", "SHA", "CVE", "HTTP"];
        self.re.captures_iter(text).find_map(|c| {
            let prefix = c[1].to_uppercase();
            (!IGNORED.contains(&prefix.as_str())).then(|| format!("{prefix}-{}", &c[2]))
        })
    }

    /// Cherche d'abord dans le titre, puis dans le nom de branche.
    pub fn extract(&self, title: &str, branch: &str) -> Option<String> {
        self.find(title).or_else(|| self.find(branch))
    }
}

/// Retire la clé de ticket et le préfixe conventionnel d'un titre : « feat(api): [LW-12] Foo » → « Foo ».
pub fn clean_title(title: &str, ticket: Option<&str>) -> String {
    let mut t = title.to_string();
    if let Some(key) = ticket {
        let re = Regex::new(&format!(r"(?i)[\[(]?{}[\])]?\s*[:\-–]?\s*", regex::escape(key))).unwrap();
        t = re.replace(&t, "").to_string();
    }
    let conv = Regex::new(r"^(?i)(feat|fix|chore|refactor|perf|docs|test|ci|build|style|wip)(\([^)]*\))?!?\s*:\s*").unwrap();
    let t = conv.replace(&t, "").trim().to_string();
    let mut chars = t.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => title.to_string(),
    }
}

// ---------------------------------------------------------------------------
// Vues et regroupement
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum View {
    Todo,
    ToReview,
    Mine,
    All,
}

impl View {
    pub const ALL: [View; 4] = [View::Todo, View::ToReview, View::Mine, View::All];

    pub fn label(self) -> &'static str {
        match self {
            View::Todo => "À traiter",
            View::ToReview => "À reviewer",
            View::Mine => "Mes PR",
            View::All => "Toutes",
        }
    }

    pub fn matches(self, pr: &Pr) -> bool {
        match self {
            View::Todo => pr.needs_me() || pr.ready(),
            View::ToReview => pr.requested_from_me(),
            View::Mine => pr.mine,
            View::All => true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GroupBy {
    Feature,
    Repo,
    List,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GroupKind {
    /// Même clé de ticket (et les PR qui y sont liées par leur description).
    Ticket,
    /// PR sans ticket, reliées entre elles par leur description.
    Linked,
    /// Un repo (mode Repo).
    Repo,
    /// PR isolées sans ticket, ou liste complète.
    Rest,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    /// Identifiant stable (pour l'état replié/déplié).
    pub id: String,
    pub kind: GroupKind,
    /// Clé de ticket (Ticket) ou nom du repo (Repo).
    pub key: Option<String>,
    pub title: String,
    /// PR affichées (filtrées par la vue).
    pub prs: Vec<Pr>,
    /// Toutes les PR de la feature, quelle que soit la vue (vide hors mode Feature).
    pub members: Vec<Pr>,
}

impl Group {
    pub fn action_count(&self) -> usize {
        self.prs.iter().filter(|p| p.needs_me()).count()
    }
    pub fn ready_count(&self) -> usize {
        self.prs.iter().filter(|p| p.ready()).count()
    }
    pub fn approved_count(&self) -> usize {
        self.prs.iter().filter(|p| matches!(p.review, Review::Approved(_))).count()
    }
    pub fn repo_count(&self) -> usize {
        let mut repos: Vec<&str> = self.prs.iter().map(|p| p.repo.as_str()).collect();
        repos.sort();
        repos.dedup();
        repos.len()
    }
    fn latest(&self) -> DateTime<Utc> {
        self.prs.iter().map(|p| p.updated_at).max().unwrap_or_default()
    }
}

pub const NO_TICKET: &str = "Sans ticket";

fn sort_prs(prs: &mut [Pr]) {
    prs.sort_by(|a, b| b.needs_me().cmp(&a.needs_me()).then(b.updated_at.cmp(&a.updated_at)));
}

/// Pour chaque PR, les PR de la liste qui la citent ou qu'elle cite (« front#1904 »).
fn link_labels(prs: &[Pr]) -> HashMap<String, Vec<String>> {
    let index: HashMap<PrRef, usize> = prs.iter().enumerate().map(|(i, p)| (p.reference(), i)).collect();
    let mut out: HashMap<String, Vec<String>> = HashMap::new();
    for (i, p) in prs.iter().enumerate() {
        for r in &p.refs {
            let Some(&j) = index.get(r) else { continue };
            if i == j {
                continue;
            }
            for (a, b) in [(i, j), (j, i)] {
                let label = prs[b].short_ref();
                let list = out.entry(prs[a].id.clone()).or_default();
                if !list.contains(&label) {
                    list.push(label);
                }
            }
        }
    }
    out
}

/// Composantes « feature » : même ticket, ou reliées par un lien de description.
/// Un lien entre deux tickets différents ne les fusionne pas.
fn feature_components(prs: &[Pr]) -> Vec<(Option<String>, Vec<usize>)> {
    let n = prs.len();
    let mut parent: Vec<usize> = (0..n).collect();
    let mut ticket: Vec<Option<String>> = prs.iter().map(|p| p.ticket.clone()).collect();

    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    let mut union = |parent: &mut Vec<usize>, a: usize, b: usize| {
        let (ra, rb) = (find(parent, a), find(parent, b));
        if ra == rb {
            return;
        }
        match (&ticket[ra], &ticket[rb]) {
            (Some(x), Some(y)) if x != y => return,
            _ => {}
        }
        parent[rb] = ra;
        if ticket[ra].is_none() {
            ticket[ra] = ticket[rb].take();
        }
    };

    // 1. Même ticket.
    let mut by_ticket: HashMap<&str, usize> = HashMap::new();
    for (i, p) in prs.iter().enumerate() {
        if let Some(t) = &p.ticket {
            match by_ticket.get(t.as_str()) {
                Some(&j) => union(&mut parent, j, i),
                None => {
                    by_ticket.insert(t, i);
                }
            }
        }
    }
    // 2. Liens dans les descriptions.
    let index: HashMap<PrRef, usize> = prs.iter().enumerate().map(|(i, p)| (p.reference(), i)).collect();
    for (i, p) in prs.iter().enumerate() {
        for r in &p.refs {
            if let Some(&j) = index.get(r) {
                union(&mut parent, i, j);
            }
        }
    }

    let mut comps: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..n {
        let r = find(&mut parent, i);
        comps.entry(r).or_default().push(i);
    }
    comps.into_iter().map(|(root, members)| (ticket[root].clone(), members)).collect()
}

/// Regroupe les PR ; les groupes avec une action en attente passent devant,
/// puis les plus récents. « Sans ticket » reste en dernier.
///
/// Les liens et les groupes sont calculés sur toutes les PR, puis seules celles
/// qui passent `keep` (la vue courante) sont affichées : une PR front reste
/// rattachée à sa PR back même quand la vue masque cette dernière.
pub fn group(all: &[Pr], by: GroupBy, keep: impl Fn(&Pr) -> bool) -> Vec<Group> {
    let labels = link_labels(all);
    let all: Vec<Pr> = all
        .iter()
        .map(|p| Pr { linked: labels.get(&p.id).cloned().unwrap_or_default(), ..p.clone() })
        .collect();
    let prs: Vec<Pr> = if by == GroupBy::Feature { all.clone() } else { all.into_iter().filter(|p| keep(p)).collect() };

    let mut groups: Vec<Group> = match by {
        GroupBy::List => {
            let mut all = prs;
            sort_prs(&mut all);
            return vec![Group {
                id: "__all".into(),
                kind: GroupKind::Rest,
                key: None,
                title: "Toutes les PR".into(),
                prs: all,
                members: Vec::new(),
            }];
        }
        GroupBy::Repo => {
            let mut map: HashMap<String, Vec<Pr>> = HashMap::new();
            for p in prs {
                map.entry(p.repo.clone()).or_default().push(p);
            }
            map.into_iter()
                .map(|(repo, mut prs)| {
                    sort_prs(&mut prs);
                    Group { id: format!("repo:{repo}"), kind: GroupKind::Repo, key: Some(repo.clone()), title: repo, prs, members: Vec::new() }
                })
                .collect()
        }
        GroupBy::Feature => {
            let mut rest: Vec<Pr> = Vec::new();
            let mut groups = Vec::new();
            for (ticket, members) in feature_components(&prs) {
                let members: Vec<Pr> = members.into_iter().map(|i| prs[i].clone()).collect();
                // Titre et identifiant viennent du groupe complet, pour rester stables d'une vue à l'autre.
                // La première PR ouverte décrit généralement le mieux la feature.
                let first = members.iter().min_by_key(|p| p.created_at).unwrap();
                let title = clean_title(&first.title, ticket.as_deref());
                let (id, kind) = match &ticket {
                    Some(t) => (format!("ticket:{t}"), GroupKind::Ticket),
                    None => (format!("link:{}", first.short_ref()), GroupKind::Linked),
                };
                let single = ticket.is_none() && members.len() == 1;
                let mut shown: Vec<Pr> = members.iter().filter(|p| keep(p)).cloned().collect();
                if shown.is_empty() {
                    continue;
                }
                if single {
                    rest.append(&mut shown);
                    continue;
                }
                sort_prs(&mut shown);
                groups.push(Group { id, kind, key: ticket, title, prs: shown, members });
            }
            if !rest.is_empty() {
                sort_prs(&mut rest);
                groups.push(Group { id: "__none".into(), kind: GroupKind::Rest, key: None, title: NO_TICKET.into(), prs: rest, members: Vec::new() });
            }
            groups
        }
    };

    groups.sort_by(|a, b| {
        (a.kind == GroupKind::Rest)
            .cmp(&(b.kind == GroupKind::Rest))
            .then((b.action_count() > 0).cmp(&(a.action_count() > 0)))
            .then(b.latest().cmp(&a.latest()))
    });
    groups
}

/// Ordre et faisabilité du merge d'une feature complète.
///
/// Toutes les PR doivent être prêtes : ni brouillon, ni conflit, ni bloquée, CI verte, pas de review
/// en attente de ma part, et droit d'écriture sur chaque repo.
/// Une PR qui en cite une autre passe après elle : la PR back avant la PR front qui la référence.
pub fn feature_merge_plan(members: &[Pr]) -> Result<Vec<Pr>, String> {
    if members.len() < 2 {
        return Err("Une seule PR dans la feature".into());
    }
    for p in members {
        let why = if p.draft {
            Some("brouillon")
        } else if !p.caps.can_merge {
            Some("pas de droit d’écriture sur le repo")
        } else if p.review == Review::ChangesRequested {
            Some("changements demandés")
        } else if p.review == Review::RequestedFromMe {
            Some("ta review est attendue")
        } else if p.ci == Ci::Fail {
            Some("CI en échec")
        } else if p.ci == Ci::Running {
            Some("CI en cours")
        } else {
            match p.caps.merge_state {
                MergeState::Clean | MergeState::Unstable => None,
                MergeState::Dirty => Some("conflits"),
                MergeState::Behind => Some("branche en retard"),
                MergeState::Blocked => Some("bloquée par GitHub (review ou check requis)"),
                MergeState::Draft => Some("brouillon"),
                MergeState::Unknown => Some("mergeabilité en cours de calcul"),
            }
        };
        if let Some(why) = why {
            return Err(format!("{} : {why}", p.short_ref()));
        }
    }

    // Tri topologique (Kahn) ; à égalité, la plus ancienne d'abord.
    let index: HashMap<PrRef, usize> = members.iter().enumerate().map(|(i, p)| (p.reference(), i)).collect();
    let n = members.len();
    let mut deps: Vec<Vec<usize>> = vec![Vec::new(); n]; // deps[i] = PR à merger avant i
    for (i, p) in members.iter().enumerate() {
        for r in &p.refs {
            if let Some(&j) = index.get(r)
                && j != i && !deps[i].contains(&j) {
                    deps[i].push(j);
                }
        }
    }
    let mut done = vec![false; n];
    let mut order = Vec::with_capacity(n);
    while order.len() < n {
        let next = (0..n)
            .filter(|&i| !done[i] && deps[i].iter().all(|&d| done[d]))
            .min_by_key(|&i| members[i].created_at)
            // Cycle de liens : on le casse par ancienneté.
            .or_else(|| (0..n).filter(|&i| !done[i]).min_by_key(|&i| members[i].created_at))
            .unwrap();
        done[next] = true;
        order.push(members[next].clone());
    }
    Ok(order)
}

/// « à l'instant », « 12 min », « 3 h », « 2 j ».
pub fn age(updated: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let s = now.signed_duration_since(updated).num_seconds().max(0);
    match s {
        0..=59 => "à l’instant".into(),
        60..=3599 => format!("{} min", s / 60),
        3600..=86399 => format!("{} h", s / 3600),
        _ => format!("{} j", s / 86400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pr(number: u64, repo: &str, title: &str, branch: &str, mine: bool, review: Review, ci: Ci) -> Pr {
        let m = TicketMatcher::new(&[]);
        let draft = review == Review::Draft;
        Pr {
            id: format!("{repo}#{number}"),
            number,
            title: title.into(),
            url: String::new(),
            owner: "acme".into(),
            repo: repo.into(),
            branch: branch.into(),
            author: if mine { "me".into() } else { "julie".into() },
            avatar_url: String::new(),
            cross_repo: false,
            mine,
            ticket: m.extract(title, branch),
            review,
            ci,
            additions: 1,
            deletions: 1,
            updated_at: Utc::now(),
            created_at: Utc::now(),
            refs: Vec::new(),
            linked: Vec::new(),
            draft,
            caps: Caps::demo(draft),
        }
    }

    #[test]
    fn ticket_from_title_or_branch() {
        let m = TicketMatcher::new(&[]);
        assert_eq!(m.extract("feat: [LW-1482] paiement", "main"), Some("LW-1482".into()));
        assert_eq!(m.extract("paiement en 3 fois", "feature/LW-1482-paiement"), Some("LW-1482".into()));
        assert_eq!(m.extract("fix encoding UTF-8", "fix/encoding"), None);
        assert_eq!(m.extract("bump deps", "dependabot/npm/foo-1.2"), None);
    }

    #[test]
    fn ticket_with_prefixes_is_case_insensitive() {
        let m = TicketMatcher::new(&["LW".into()]);
        assert_eq!(m.extract("paiement", "feat/lw-1482_paiement"), Some("LW-1482".into()));
        assert_eq!(m.extract("ABC-12 autre projet", "x"), None);
    }

    #[test]
    fn clean_titles() {
        assert_eq!(clean_title("feat(api): [LW-1482] échéancier de paiement", Some("LW-1482")), "Échéancier de paiement");
        assert_eq!(clean_title("LW-1482: Paiement", Some("LW-1482")), "Paiement");
    }

    #[test]
    fn groups_across_repos() {
        let prs = vec![
            pr(1, "api", "feat: LW-1 paiement", "a", true, Review::Approved(2), Ci::Ok),
            pr(2, "front", "feat: LW-1 checkout", "b", true, Review::ChangesRequested, Ci::Ok),
            pr(3, "bo", "suivi", "feature/LW-1-suivi", false, Review::RequestedFromMe, Ci::Running),
            pr(4, "api", "chore: bump", "deps", false, Review::Pending(vec![]), Ci::Ok),
            pr(5, "api", "LW-2 upload", "c", true, Review::Pending(vec![]), Ci::Ok),
        ];
        let g = group(&prs, GroupBy::Feature, |_| true);
        assert_eq!(g.len(), 3);
        assert_eq!(g[0].key.as_deref(), Some("LW-1"));
        assert_eq!(g[0].prs.len(), 3);
        assert_eq!(g[0].repo_count(), 3);
        assert_eq!(g[0].action_count(), 2);
        assert_eq!(g[0].ready_count(), 1);
        assert_eq!(g.last().unwrap().title, NO_TICKET);
    }

    #[test]
    fn parses_refs_from_description() {
        let body = "Back : https://github.com/Acme/API/pull/2318\nVoir aussi acme/workers#412 et #77.\n```\n#999 acme/x#1\n```";
        let refs = parse_refs(body, "acme", "front");
        assert_eq!(
            refs,
            vec![PrRef::new("acme", "api", 2318), PrRef::new("acme", "workers", 412), PrRef::new("acme", "front", 77)]
        );
        assert!(parse_refs("couleur #fff et issue#3", "acme", "front").is_empty());
    }

    #[test]
    fn description_links_join_groups() {
        let mut front = pr(10, "front", "feat: bandeau cookies", "feat/cookies", true, Review::Pending(vec![]), Ci::Ok);
        front.refs = vec![PrRef::new("acme", "api", 20)];
        let back = pr(20, "api", "feat: endpoint consentement", "feat/consent", true, Review::Pending(vec![]), Ci::Ok);
        // PR sans ticket qui cite une PR de LW-1 : elle rejoint LW-1.
        let mut bo = pr(30, "bo", "feat: écran de suivi", "feat/suivi", false, Review::RequestedFromMe, Ci::Ok);
        bo.refs = vec![PrRef::new("acme", "api", 1)];
        let api = pr(1, "api", "LW-1 paiement", "a", true, Review::Pending(vec![]), Ci::Ok);
        // Lien entre deux tickets différents : pas de fusion.
        let mut other = pr(40, "api", "LW-2 autre", "b", true, Review::Pending(vec![]), Ci::Ok);
        other.refs = vec![PrRef::new("acme", "api", 1)];

        let all = [front, back, bo, api, other];
        // Même si la vue masque la PR back, la PR front reste dans le groupe « PR liées ».
        let only_front = group(&all, GroupBy::Feature, |p| p.number == 10);
        assert_eq!(only_front.len(), 1);
        assert_eq!(only_front[0].kind, GroupKind::Linked);
        assert_eq!(only_front[0].prs[0].linked, vec!["api#20".to_string()]);

        let g = group(&all, GroupBy::Feature, |_| true);
        let lw1 = g.iter().find(|g| g.key.as_deref() == Some("LW-1")).unwrap();
        assert_eq!(lw1.prs.len(), 2);
        let linked = g.iter().find(|g| g.kind == GroupKind::Linked).unwrap();
        assert_eq!(linked.prs.len(), 2);
        assert!(linked.prs.iter().any(|p| p.linked == vec!["api#20".to_string()]));
        assert!(g.iter().any(|g| g.key.as_deref() == Some("LW-2")));
        assert!(g.iter().all(|g| g.kind != GroupKind::Rest));
    }

    #[test]
    fn merge_states() {
        assert_eq!(MergeState::parse("BEHIND"), MergeState::Behind);
        assert_eq!(MergeState::parse("HAS_HOOKS"), MergeState::Clean);
        assert!(MergeState::Clean.warning().is_none());
        assert!(MergeState::Dirty.warning().is_some());
        assert!(Action::Close.removes_pr());
        assert!(!Action::ReadyForReview.removes_pr());
    }

    #[test]
    fn feature_plan_orders_by_links() {
        let mut front = pr(10, "front", "LW-1 front", "a", true, Review::Approved(1), Ci::Ok);
        front.refs = vec![PrRef::new("acme", "api", 20)];
        let back = pr(20, "api", "LW-1 back", "b", true, Review::Approved(1), Ci::Ok);
        let mut bo = pr(30, "bo", "LW-1 bo", "c", false, Review::Approved(1), Ci::Ok);
        bo.refs = vec![PrRef::new("acme", "front", 10)];
        bo.created_at = back.created_at - chrono::Duration::days(1); // la plus ancienne, mais dépend de front

        let plan = feature_merge_plan(&[bo.clone(), front.clone(), back.clone()]).unwrap();
        let order: Vec<u64> = plan.iter().map(|p| p.number).collect();
        assert_eq!(order, vec![20, 10, 30]);

        let mut blocked = back.clone();
        blocked.caps.merge_state = MergeState::Dirty;
        assert_eq!(feature_merge_plan(&[front, blocked]).unwrap_err(), "api#20 : conflits");
        assert!(feature_merge_plan(&[bo]).is_err());
    }

    #[test]
    fn merge_button_rules() {
        let mut p = pr(1, "api", "x", "x", true, Review::Pending(vec![]), Ci::Ok);
        assert!(p.merge_offered(), "sans review demandée et mergeable : proposé");
        p.review = Review::Pending(vec!["julie".into()]);
        assert!(!p.merge_offered(), "review en attente : pas proposé");
        p.review = Review::Approved(1);
        assert!(p.merge_offered());
        p.ci = Ci::Fail;
        assert!(!p.merge_offered());
        p.ci = Ci::Ok;
        p.caps.can_merge = false;
        assert!(!p.merge_offered());
        p.caps.can_merge = true;
        p.mine = false;
        assert!(!p.merge_offered());
        p.mine = true;
        p.review = Review::Pending(vec![]);
        p.caps.merge_state = MergeState::Blocked;
        assert!(!p.merge_offered(), "bloquée par GitHub et pas approuvée : pas proposé");
        p.review = Review::Approved(1);
        assert!(p.merge_offered(), "approuvée : proposé, le dialogue prévient si GitHub bloque");
    }

    #[test]
    fn views() {
        let mine_fail = pr(1, "api", "x", "x", true, Review::Pending(vec![]), Ci::Fail);
        let draft = pr(2, "api", "x", "x", true, Review::Draft, Ci::Fail);
        assert!(View::Todo.matches(&mine_fail));
        assert!(!View::Todo.matches(&draft));
        assert!(View::Mine.matches(&draft));
    }
}
