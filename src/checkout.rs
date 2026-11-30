//! Checkout local des branches de PR : repérage des clones sur le disque, puis `git fetch` + `git switch`.
//!
//! Rien n'est jamais écrasé : un clone avec des modifications non commitées est refusé, et une branche
//! locale qui a divergé de celle de la PR n'est pas touchée (on bascule dessus sans la mettre à jour).

use crate::model::Pr;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Un clone local d'un repo GitHub, et le nom du remote qui pointe vers ce repo (`origin`, `upstream`…).
#[derive(Debug, Clone, PartialEq)]
pub struct LocalClone {
    pub path: PathBuf,
    pub remote: String,
}

/// Clones trouvés, par « owner/repo » en minuscules.
pub type RepoIndex = HashMap<String, Vec<LocalClone>>;

/// Profondeur maximale de recherche sous chaque dossier de code.
const MAX_DEPTH: usize = 5;
/// Dossiers jamais parcourus.
const SKIP: [&str; 4] = ["node_modules", "target", "Library", "Applications"];

pub fn repo_key(owner: &str, repo: &str) -> String {
    format!("{owner}/{repo}").to_lowercase()
}

/// `~/Projects` → `/Users/moi/Projects`.
pub fn expand_home(s: &str) -> PathBuf {
    let s = s.trim();
    match (s.strip_prefix("~/"), dirs::home_dir()) {
        (Some(rest), Some(home)) => home.join(rest),
        (None, Some(home)) if s == "~" => home,
        _ => PathBuf::from(s),
    }
}

/// `git@github.com:acme/api.git`, `https://github.com/acme/api` ou `ssh://git@github.com/acme/api.git` → (acme, api).
pub fn parse_remote(url: &str) -> Option<(String, String)> {
    let rest = url.trim().split_once("github.com")?.1;
    if !rest.starts_with([':', '/']) {
        return None;
    }
    let rest = rest.trim_start_matches([':', '/']).trim_end_matches('/');
    let rest = rest.strip_suffix(".git").unwrap_or(rest);
    let (owner, repo) = rest.split_once('/')?;
    if owner.is_empty() || repo.is_empty() || repo.contains('/') {
        return None;
    }
    Some((owner.to_string(), repo.to_string()))
}

/// Remotes déclarés dans le texte d'un `.git/config` : (nom, url).
fn remotes_in_config(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut current: Option<String> = None;
    for line in text.lines().map(str::trim) {
        if let Some(section) = line.strip_prefix('[') {
            current = section
                .strip_prefix("remote \"")
                .and_then(|s| s.strip_suffix("\"]"))
                .map(String::from);
        } else if let (Some(name), Some(url)) = (&current, line.strip_prefix("url")) {
            if let Some(url) = url.trim_start().strip_prefix('=') {
                out.push((name.clone(), url.trim().to_string()));
            }
        }
    }
    out
}

/// Cherche les clones git sous ces dossiers, récursivement (un dépôt trouvé n'est pas fouillé plus loin).
pub fn scan(dirs: &[String]) -> RepoIndex {
    let mut index = RepoIndex::new();
    for d in dirs.iter().filter(|d| !d.trim().is_empty()) {
        walk(&expand_home(d), MAX_DEPTH, &mut index);
    }
    for clones in index.values_mut() {
        clones.sort_by_key(|c| c.path.as_os_str().len());
        clones.dedup_by(|a, b| a.path == b.path);
    }
    index
}

fn walk(dir: &Path, depth: usize, index: &mut RepoIndex) {
    let git = dir.join(".git");
    if git.is_dir() {
        if let Ok(text) = std::fs::read_to_string(git.join("config")) {
            for (remote, url) in remotes_in_config(&text) {
                if let Some((owner, repo)) = parse_remote(&url) {
                    index.entry(repo_key(&owner, &repo)).or_default().push(LocalClone { path: dir.to_path_buf(), remote });
                }
            }
        }
        return;
    }
    if depth == 0 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let name = e.file_name();
        let name = name.to_string_lossy();
        // `file_type` ne suit pas les liens symboliques : pas de boucle possible.
        if e.file_type().is_ok_and(|t| t.is_dir()) && !name.starts_with('.') && !SKIP.contains(&&*name) {
            walk(&e.path(), depth - 1, index);
        }
    }
}

/// Le clone à utiliser pour cette PR, s'il y en a un (le chemin le plus court en cas de plusieurs copies).
pub fn find(index: &RepoIndex, pr: &Pr) -> Option<LocalClone> {
    index.get(&repo_key(&pr.owner, &pr.repo))?.first().cloned()
}

/// Ce qui s'est passé : la branche locale active, et une remarque éventuelle.
#[derive(Debug, PartialEq)]
pub struct Outcome {
    pub branch: String,
    pub note: Option<String>,
}

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let mut last = String::new();
    for bin in ["git", "/usr/bin/git", "/opt/homebrew/bin/git"] {
        let out = Command::new(bin)
            .arg("-C")
            .arg(dir)
            .args(args)
            // Jamais de question posée dans le vide : un mot de passe demandé ferait attendre l'app.
            .env("GIT_TERMINAL_PROMPT", "0")
            .output();
        match out {
            Ok(o) if o.status.success() => return Ok(String::from_utf8_lossy(&o.stdout).trim().to_string()),
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr);
                let err = err.trim();
                return Err(if err.is_empty() { format!("git {} a échoué", args.first().unwrap_or(&"")) } else { err.to_string() });
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => last = "git est introuvable".into(),
            Err(e) => return Err(e.to_string()),
        }
    }
    Err(last)
}

/// Bascule le clone sur la branche de la PR (la récupère d'abord depuis GitHub).
///
/// PR d'un fork : la branche n'existe pas sur le repo, on passe par `pull/N/head` dans une branche `pr-N`.
pub fn checkout(clone: &LocalClone, pr: &Pr) -> Result<Outcome, String> {
    let dir = clone.path.as_path();
    if !pr.cross_repo {
        git(dir, &["check-ref-format", "--branch", &pr.branch]).map_err(|_| format!("Nom de branche invalide : {}", pr.branch))?;
        if pr.branch.starts_with('-') {
            return Err(format!("Nom de branche invalide : {}", pr.branch));
        }
    }
    if !git(dir, &["status", "--porcelain"])?.is_empty() {
        return Err("modifications non commitées dans le clone : commit ou stash d’abord, rien n’a été changé".into());
    }

    let remote = clone.remote.as_str();
    let (local, tracking, fetch_spec) = if pr.cross_repo {
        let local = format!("pr-{}", pr.number);
        let tracking = format!("refs/remotes/pr-viewer/{}", pr.number);
        let spec = format!("+pull/{}/head:{tracking}", pr.number);
        (local, tracking, spec)
    } else {
        let tracking = format!("refs/remotes/{remote}/{}", pr.branch);
        let spec = format!("+refs/heads/{0}:{tracking}", pr.branch);
        (pr.branch.clone(), tracking, spec)
    };
    git(dir, &["fetch", "--quiet", remote, &fetch_spec]).map_err(|e| format!("git fetch impossible : {e}"))?;

    let exists = git(dir, &["rev-parse", "--verify", "--quiet", &format!("refs/heads/{local}")]).is_ok();
    let mut note = None;
    if exists {
        git(dir, &["switch", &local]).map_err(|e| format!("git switch impossible : {e}"))?;
        if git(dir, &["merge", "--ff-only", "--quiet", &tracking]).is_err() {
            note = Some("la branche locale a divergé de la PR : elle n’a pas été mise à jour".into());
        }
    } else if pr.cross_repo {
        git(dir, &["switch", "-c", &local, "--no-track", &tracking]).map_err(|e| format!("git switch impossible : {e}"))?;
    } else {
        git(dir, &["switch", "-c", &local, "--track", &format!("{remote}/{}", pr.branch)]).map_err(|e| format!("git switch impossible : {e}"))?;
    }
    Ok(Outcome { branch: local, note })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_remote_urls() {
        let want = Some(("acme".to_string(), "api".to_string()));
        assert_eq!(parse_remote("git@github.com:acme/api.git"), want);
        assert_eq!(parse_remote("https://github.com/acme/api"), want);
        assert_eq!(parse_remote("https://tok@github.com/acme/api.git/"), want);
        assert_eq!(parse_remote("ssh://git@github.com/acme/api.git"), want);
        assert_eq!(parse_remote("git@gitlab.com:acme/api.git"), None);
        assert_eq!(parse_remote("https://github.com.evil.io/acme/api"), None);
        assert_eq!(parse_remote("https://github.com/acme"), None);
    }

    #[test]
    fn reads_remotes_from_git_config() {
        let cfg = "[core]\n\turl = nope\n[remote \"origin\"]\n\turl = git@github.com:me/api.git\n\tfetch = +refs/heads/*:refs/remotes/origin/*\n[remote \"upstream\"]\n\turl = https://github.com/acme/api\n[branch \"main\"]\n\tremote = origin\n";
        assert_eq!(
            remotes_in_config(cfg),
            vec![("origin".into(), "git@github.com:me/api.git".into()), ("upstream".into(), "https://github.com/acme/api".into())]
        );
    }

    fn sh(dir: &Path, args: &[&str]) {
        let ok = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", "-c", "protocol.file.allow=always"])
            .args(args)
            .status()
            .unwrap()
            .success();
        assert!(ok, "git {args:?}");
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("prv-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn finds_clones_recursively_and_checks_out() {
        let root = tmp("co");
        // « GitHub » : un dépôt nu avec une branche de PR.
        let bare = root.join("gh/acme/api.git");
        std::fs::create_dir_all(&bare).unwrap();
        sh(&bare, &["init", "-q", "--bare", "-b", "main"]);
        let seed = root.join("seed");
        std::fs::create_dir_all(&seed).unwrap();
        sh(&seed, &["init", "-q", "-b", "main"]);
        std::fs::write(seed.join("a.txt"), "1").unwrap();
        sh(&seed, &["add", "."]);
        sh(&seed, &["commit", "-q", "-m", "init"]);
        sh(&seed, &["checkout", "-q", "-b", "feat/x"]);
        std::fs::write(seed.join("b.txt"), "2").unwrap();
        sh(&seed, &["add", "."]);
        sh(&seed, &["commit", "-q", "-m", "feat"]);
        sh(&seed, &["push", "-q", bare.to_str().unwrap(), "main", "feat/x"]);

        // Le clone local, rangé dans un sous-dossier, avec l'URL GitHub (réécrite vers le dépôt nu pour le test).
        let work = root.join("code/Perso/api");
        std::fs::create_dir_all(work.parent().unwrap()).unwrap();
        sh(&root, &["clone", "-q", bare.to_str().unwrap(), work.to_str().unwrap()]);
        sh(&work, &["remote", "set-url", "--push", "origin", "git@github.com:acme/api.git"]);
        let cfg = std::fs::read_to_string(work.join(".git/config")).unwrap();
        std::fs::write(work.join(".git/config"), format!("{cfg}[remote \"gh\"]\n\turl = git@github.com:Acme/API.git\n")).unwrap();

        let index = scan(&[root.join("code").to_string_lossy().into_owned(), "/chemin/inexistant".into()]);
        let mut pr = crate::github::demo_snapshot().prs.remove(0);
        pr.owner = "acme".into();
        pr.repo = "api".into();
        pr.branch = "feat/x".into();
        let clone = find(&index, &pr).expect("clone repéré malgré les majuscules et le sous-dossier");
        assert_eq!(clone.path, work);
        assert_eq!(clone.remote, "gh");

        // Le remote `gh` pointe vers GitHub (inaccessible ici) : on utilise `origin`, qui pointe vers le dépôt nu.
        let clone = LocalClone { path: work.clone(), remote: "origin".into() };
        let out = checkout(&clone, &pr).unwrap();
        assert_eq!(out, Outcome { branch: "feat/x".into(), note: None });
        assert_eq!(git(&work, &["branch", "--show-current"]).unwrap(), "feat/x");
        assert!(work.join("b.txt").exists());

        // Retour sur main, puis une modification non commitée : refus, rien ne bouge.
        sh(&work, &["switch", "-q", "main"]);
        std::fs::write(work.join("a.txt"), "sale").unwrap();
        let err = checkout(&clone, &pr).unwrap_err();
        assert!(err.contains("non commitées"), "{err}");
        assert_eq!(git(&work, &["branch", "--show-current"]).unwrap(), "main");

        // Branche locale divergente : on bascule dessus sans l'écraser.
        std::fs::write(work.join("a.txt"), "1").unwrap();
        sh(&work, &["switch", "-q", "feat/x"]);
        std::fs::write(work.join("c.txt"), "3").unwrap();
        sh(&work, &["add", "."]);
        sh(&work, &["commit", "-q", "-m", "local"]);
        sh(&seed, &["commit", "-q", "--allow-empty", "-m", "distant"]);
        sh(&seed, &["push", "-q", bare.to_str().unwrap(), "feat/x"]);
        sh(&work, &["switch", "-q", "main"]);
        let out = checkout(&clone, &pr).unwrap();
        assert_eq!(out.branch, "feat/x");
        assert!(out.note.unwrap().contains("divergé"));
        assert!(work.join("c.txt").exists(), "le commit local est conservé");

        // Nom de branche hostile.
        pr.branch = "--upload-pack=x".into();
        assert!(checkout(&clone, &pr).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
