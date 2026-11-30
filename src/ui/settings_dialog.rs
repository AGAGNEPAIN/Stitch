//! Dialogue des réglages.

use crate::config::Config;
use dioxus::prelude::*;

/// « a, b ,c » → ["a", "b", "c"]
pub(super) fn split_list(s: &str) -> Vec<String> {
    s.split([',', ' ', '\n']).map(str::trim).filter(|x| !x.is_empty()).map(String::from).collect()
}

/// Un chemin par ligne (les chemins peuvent contenir des espaces).
pub(super) fn split_lines(s: &str) -> Vec<String> {
    s.lines().map(str::trim).filter(|x| !x.is_empty()).map(String::from).collect()
}

#[component]
pub(super) fn SettingsDialog(config: Config, on_cancel: EventHandler<()>, on_save: EventHandler<Config>, on_test: EventHandler<()>) -> Element {
    let mut orgs = use_signal(|| config.orgs.join(", "));
    let mut prefixes = use_signal(|| config.ticket_prefixes.join(", "));
    let mut ticket_url = use_signal(|| config.ticket_url.clone().unwrap_or_default());
    let mut code_dirs = use_signal(|| config.code_dirs.join("\n"));
    let mut interval = use_signal(|| config.full_refresh_secs.to_string());
    let mut notifications = use_signal(|| config.notifications);
    let mut check_updates = use_signal(|| config.check_updates);
    let mut token = use_signal(|| config.token.clone().unwrap_or_default());
    let mut error = use_signal(|| None::<String>);

    let save = move |_| {
        let secs = match interval().trim().parse::<u64>() {
            Ok(n) if n >= 10 => n,
            _ => return error.set(Some("L’intervalle de synchro doit être un nombre de secondes, 10 au minimum.".into())),
        };
        let url = ticket_url().trim().to_string();
        if !url.is_empty() && !url.starts_with("https://") && !url.starts_with("http://") {
            return error.set(Some("Le lien vers les tickets doit commencer par https://".into()));
        }
        let prefixes: Vec<String> = split_list(&prefixes()).into_iter().map(|p| p.to_uppercase()).collect();
        if let Some(bad) = prefixes.iter().find(|p| !p.chars().all(|c| c.is_ascii_alphanumeric())) {
            return error.set(Some(format!("Préfixe de ticket invalide : « {bad} » (lettres et chiffres seulement)")));
        }
        let token = token().trim().to_string();
        on_save.call(Config {
            orgs: split_list(&orgs()),
            ticket_prefixes: prefixes,
            ticket_url: (!url.is_empty()).then_some(url),
            full_refresh_secs: secs,
            code_dirs: split_lines(&code_dirs()),
            notifications: notifications(),
            check_updates: check_updates(),
            token: (!token.is_empty()).then_some(token),
            ..config.clone()
        });
    };

    rsx! {
        div { class: "backdrop", onclick: move |_| on_cancel.call(()) }
        div {
            class: "dialog settings",
            role: "dialog",
            "aria-modal": "true",
            "aria-labelledby": "settings-title",
            tabindex: "-1",
            onmounted: move |e| async move { let _ = e.set_focus(true).await; },
            onkeydown: move |e: KeyboardEvent| if e.key() == Key::Escape { on_cancel.call(()) },
            h2 { id: "settings-title", "Réglages" }

            div { class: "settings-section", "GitHub" }
            label { class: "field",
                "Organisations"
                input { r#type: "text", placeholder: "Toutes", value: "{orgs}", oninput: move |e| orgs.set(e.value()) }
                span { class: "help", "Limite la recherche à ces organisations, séparées par des virgules." }
            }
            label { class: "field",
                "Jeton GitHub"
                input { r#type: "password", placeholder: "Celui de gh (gh auth token)", value: "{token}", oninput: move |e| token.set(e.value()), autocomplete: "off" }
                span { class: "help", "À laisser vide si tu es connecté avec gh." }
            }

            div { class: "settings-section", "Tickets" }
            label { class: "field",
                "Préfixes de tickets"
                input { r#type: "text", placeholder: "ex. LABS", value: "{prefixes}", oninput: move |e| prefixes.set(e.value()) }
                span { class: "help", "Vide : toute clé du type ABC-123 en majuscules. Renseigné : reconnu aussi en minuscules dans les branches." }
            }
            label { class: "field",
                "Lien vers les tickets"
                input { r#type: "url", placeholder: "https://mon-org.atlassian.net/browse/", value: "{ticket_url}", oninput: move |e| ticket_url.set(e.value()) }
                span { class: "help", "La clé du ticket est ajoutée à la fin." }
            }

            div { class: "settings-section", "Checkout en local" }
            label { class: "field",
                "Dossiers de code"
                textarea { rows: "3", placeholder: "~/Projects", value: "{code_dirs}", oninput: move |e| code_dirs.set(e.value()), spellcheck: "false" }
                span { class: "help", "Un dossier par ligne, parcouru récursivement. Sert à retrouver tes clones (d’après leur remote GitHub) pour basculer sur la branche d’une PR." }
            }

            div { class: "settings-section", "Synchro et notifications" }
            label { class: "field",
                "Intervalle de synchro (secondes)"
                input { r#type: "number", min: "10", step: "5", value: "{interval}", oninput: move |e| interval.set(e.value()) }
            }
            label { class: "radio",
                input { r#type: "checkbox", checked: notifications(), onchange: move |e| notifications.set(e.checked()) }
                "Notifications macOS (review demandée, CI en échec, PR approuvée…)"
            }
            label { class: "radio",
                input { r#type: "checkbox", checked: check_updates(), onchange: move |e| check_updates.set(e.checked()) }
                "Prévenir quand une nouvelle version est disponible"
            }
            div { class: "test-row",
                button { class: "btn small", onclick: move |_| on_test.call(()), "Envoyer une notification de test" }
                span { class: "help", "Fait aussi apparaître PR viewer dans Réglages Système › Notifications." }
            }
            p { class: "help", "Les repos masqués se règlent avec les cases de la barre latérale." }

            if let Some(e) = error() { div { class: "banner", "{e}" } }
            div { class: "dialog-actions",
                button { class: "btn", onclick: move |_| on_cancel.call(()), "Annuler" }
                button { class: "btn primary", onclick: save, "Enregistrer" }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{split_lines, split_list};

    #[test]
    fn splits_lists() {
        assert_eq!(split_list(" acme, foo  bar,,"), vec!["acme", "foo", "bar"]);
        assert!(split_list("  ").is_empty());
        assert_eq!(split_lines(" ~/Projects \n\n ~/Mes Projets/Perso\n"), vec!["~/Projects", "~/Mes Projets/Perso"]);
    }
}
