//! Notifications macOS sur les changements importants entre deux synchros.

use crate::model::{Ci, MergeState, Pr, Review};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    pub title: &'static str,
    /// « api#2318 · julie »
    pub subtitle: String,
    pub body: String,
    pub url: String,
}

/// Compare deux synchros et renvoie ce qui mérite une notification.
pub fn diff(prev: &[Pr], next: &[Pr]) -> Vec<Notice> {
    let before: HashMap<&str, &Pr> = prev.iter().map(|p| (p.id.as_str(), p)).collect();
    let mut out = Vec::new();
    for pr in next {
        let old = before.get(pr.id.as_str()).copied();
        let notice = |title: &'static str| Notice {
            title,
            subtitle: if pr.mine { pr.short_ref() } else { format!("{} · {}", pr.short_ref(), pr.author) },
            body: pr.title.clone(),
            url: pr.url.clone(),
        };

        // Nouvelle demande de review (nouvelle PR ou review redemandée).
        if pr.requested_from_me() && !old.is_some_and(|o| o.requested_from_me()) {
            out.push(notice("Review demandée"));
            continue;
        }
        let (true, Some(old)) = (pr.mine, old) else { continue };

        if pr.ci == Ci::Fail && old.ci != Ci::Fail {
            out.push(notice("CI en échec"));
        }
        if pr.caps.merge_state == MergeState::Dirty && old.caps.merge_state != MergeState::Dirty {
            out.push(notice("Conflits à résoudre"));
        }
        let was_approved = matches!(old.review, Review::Approved(_));
        if pr.ready() && !old.ready() {
            out.push(notice("Prête à merger"));
        } else if matches!(pr.review, Review::Approved(_)) && !was_approved {
            out.push(notice("PR approuvée"));
        }
        if pr.review == Review::ChangesRequested && old.review != Review::ChangesRequested {
            out.push(notice("Changements demandés"));
        }
    }
    out
}

/// Identifiant de l'app installée. Doit rester identique à `BUNDLE_ID` dans `scripts/bundle-macos.sh`.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const BUNDLE_ID: &str = "io.github.agagnepain.pr-viewer";

/// Bundle id utilisé pour les notifications : celui de l'app installée,
/// ou le Terminal quand l'app tourne via `cargo run` (sinon macOS ignore la notification).
#[cfg(target_os = "macos")]
fn bundle_id() -> &'static str {
    let in_bundle = std::env::current_exe()
        .map(|p| p.to_string_lossy().contains(".app/Contents/MacOS/"))
        .unwrap_or(false);
    if in_bundle { BUNDLE_ID } else { "com.apple.Terminal" }
}

/// Déclare l'app auprès du centre de notifications (une seule fois). En cas d'échec,
/// la librairie retombe sur le Terminal ; on garde le message pour le diagnostic.
#[cfg(target_os = "macos")]
fn init() -> Result<(), String> {
    use mac_notification_sys::error::{ApplicationError, Error};
    use std::sync::OnceLock;
    static INIT: OnceLock<Result<(), String>> = OnceLock::new();
    INIT.get_or_init(|| match mac_notification_sys::set_application(bundle_id()) {
        Ok(()) | Err(Error::Application(ApplicationError::AlreadySet(_))) => Ok(()),
        Err(e) => Err(e.to_string()),
    })
    .clone()
}

/// Envoie la notification ; un clic ouvre la PR dans le navigateur.
#[cfg(target_os = "macos")]
pub fn send(n: Notice) {
    use mac_notification_sys::{Notification, NotificationResponse};
    // Chaque notification attend un éventuel clic : un thread dédié pour ne pas bloquer l'interface.
    std::thread::spawn(move || {
        let _ = init();
        let response = Notification::new()
            .title(n.title)
            .subtitle(&n.subtitle)
            .message(&n.body)
            .wait_for_click(true)
            .send();
        if let Ok(NotificationResponse::Click) = response {
            let _ = std::process::Command::new("open").arg(&n.url).status();
        }
    });
}

/// Notification de test (bouton des Réglages). Le premier envoi fait aussi apparaître
/// l'app dans Réglages Système › Notifications. Bloquant : à appeler hors du thread de l'interface.
#[cfg(target_os = "macos")]
pub fn send_test() -> Result<(), String> {
    init().map_err(|e| format!("macOS ne reconnaît pas l’app ({e}). Lance-la depuis /Applications."))?;
    mac_notification_sys::Notification::new()
        .title("PR viewer")
        .subtitle("Notification de test")
        .message("Les notifications fonctionnent. Un clic sur une vraie notification ouvre la PR.")
        .send()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(not(target_os = "macos"))]
pub fn send_test() -> Result<(), String> {
    eprintln!("[notification] test");
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub fn send(n: Notice) {
    eprintln!("[notification] {} — {} — {}", n.title, n.subtitle, n.body);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Caps, MergeState};
    use chrono::Utc;

    #[test]
    fn bundle_id_matches_bundle_script() {
        let script = include_str!("../scripts/bundle-macos.sh");
        assert!(script.contains(&format!("BUNDLE_ID=\"{BUNDLE_ID}\"")));
    }

    fn pr(id: &str, mine: bool, review: Review, ci: Ci) -> Pr {
        let draft = review == Review::Draft;
        Pr {
            id: id.into(),
            number: 1,
            title: "titre".into(),
            url: "https://github.com/acme/api/pull/1".into(),
            owner: "acme".into(),
            repo: "api".into(),
            branch: "b".into(),
            author: if mine { "me".into() } else { "julie".into() },
            avatar_url: String::new(),
            cross_repo: false,
            mine,
            review,
            ci,
            additions: 0,
            deletions: 0,
            updated_at: Utc::now(),
            created_at: Utc::now(),
            ticket: None,
            draft,
            caps: Caps::demo(draft),
            refs: vec![],
            linked: vec![],
        }
    }

    #[test]
    fn notifies_meaningful_changes_only() {
        let prev = vec![
            pr("a", true, Review::Pending(vec![]), Ci::Running),
            pr("b", true, Review::Pending(vec![]), Ci::Ok),
            pr("c", false, Review::RequestedFromMe, Ci::Ok),
        ];
        let mut conflict = pr("b", true, Review::Pending(vec![]), Ci::Ok);
        conflict.caps.merge_state = MergeState::Dirty;
        let next = vec![
            pr("a", true, Review::Approved(1), Ci::Ok), // approuvée + verte → « Prête à merger » seulement
            conflict,
            pr("c", false, Review::RequestedFromMe, Ci::Fail), // déjà demandée, CI d'un autre : rien
            pr("d", false, Review::RequestedFromMe, Ci::Ok),   // nouvelle demande
        ];
        let titles: Vec<&str> = diff(&prev, &next).iter().map(|n| n.title).collect();
        assert_eq!(titles, vec!["Prête à merger", "Conflits à résoudre", "Review demandée"]);

        let failing = vec![pr("a", true, Review::ChangesRequested, Ci::Fail)];
        let titles: Vec<&str> = diff(&prev[..1], &failing).iter().map(|n| n.title).collect();
        assert_eq!(titles, vec!["CI en échec", "Changements demandés"]);
    }
}
