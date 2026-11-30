//! Écran principal : barre du haut, barre latérale, groupes de PR, et orchestration des actions.

use super::action_dialog::{ActionDialog, Dialog, can_delete_branch};
use super::action_menu::{ActionMenu, MenuAt, MenuChoice};
use super::checkout_dialog::CheckoutDialog;
use super::feature_dialog::FeatureDialog;
use super::group_card::GroupCard;
use super::icons::gear_icon;
use super::pr_drawer::PrDrawer;
use super::settings_dialog::SettingsDialog;
use super::toast::{Toast, ToastKind, push_toast};
use super::update_banner::UpdateBanner;
use crate::SyncState;
use crate::checkout::{self, LocalClone, RepoIndex};
use crate::config::Config;
use crate::github::Api;
use crate::model::{self, Action, GroupBy, GroupKind, Pr, View};
use crate::update::Release;
use chrono::Utc;
use dioxus::desktop::use_window;
use dioxus::prelude::*;
use std::collections::{BTreeMap, HashSet};
use std::time::Duration;

#[component]
pub fn Dashboard(
    prs: Signal<Vec<Pr>>,
    login: Signal<String>,
    api: Signal<Option<Api>>,
    sync: Signal<SyncState>,
    config: Signal<Config>,
    config_error: Signal<Option<String>>,
    update: Signal<Option<Release>>,
    on_refresh: EventHandler<()>,
) -> Element {
    let mut settings_open = use_signal(|| false);
    // Actions : menu ⋯ ouvert, dialogue de confirmation, PR en cours de traitement, toasts.
    let mut menu = use_signal(|| None::<MenuAt>);
    let mut dialog = use_signal(|| None::<Dialog>);
    // PR ouverte dans le panneau de détails (description + CI).
    let mut selected = use_signal(|| None::<String>);
    let mut busy = use_signal(|| None::<String>);
    let toasts = use_signal(Vec::<Toast>::new);
    let window = use_window();

    // Checkout local : clones repérés dans les dossiers de code (scan au démarrage et à chaque changement des réglages).
    let mut repo_index = use_signal(RepoIndex::new);
    let mut checkout_dialog = use_signal(|| None::<(String, Vec<Pr>)>);
    let mut checking_out = use_signal(|| false);
    let _scan = use_resource(move || {
        let dirs = config.read().code_dirs.clone();
        async move {
            let index = tokio::task::spawn_blocking(move || checkout::scan(&dirs)).await.unwrap_or_default();
            repo_index.set(index);
        }
    });
    let do_checkout = use_callback(move |jobs: Vec<(Pr, LocalClone)>| {
        checkout_dialog.set(None);
        checking_out.set(true);
        spawn(async move {
            for (pr, clone) in jobs {
                let label = pr.short_ref();
                let result = tokio::task::spawn_blocking(move || checkout::checkout(&clone, &pr))
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()));
                match result {
                    Ok(out) => {
                        push_toast(toasts, ToastKind::Ok, format!("{label} : sur la branche {}", out.branch));
                        if let Some(note) = out.note {
                            push_toast(toasts, ToastKind::Error, format!("{label} : {note}"));
                        }
                    }
                    Err(e) => push_toast(toasts, ToastKind::Error, format!("{label} : {e}")),
                }
            }
            checking_out.set(false);
        });
    });
    // Une seule PR : on retrouve son clone (nouveau scan si besoin) et on bascule directement.
    let checkout_pr = use_callback(move |pr: Pr| {
        let dirs = config.peek().code_dirs.clone();
        if dirs.is_empty() {
            push_toast(toasts, ToastKind::Error, "Indique tes dossiers de code dans Réglages pour utiliser le checkout.".into());
            return;
        }
        spawn(async move {
            let mut found = checkout::find(&repo_index.peek(), &pr);
            if found.is_none() {
                let index = tokio::task::spawn_blocking(move || checkout::scan(&dirs)).await.unwrap_or_default();
                found = checkout::find(&index, &pr);
                repo_index.set(index);
            }
            match found {
                Some(clone) => do_checkout.call(vec![(pr, clone)]),
                None => push_toast(
                    toasts,
                    ToastKind::Error,
                    format!("Aucun clone de {}/{} trouvé dans tes dossiers de code.", pr.owner, pr.repo),
                ),
            }
        });
    });
    let checkout_feature = use_callback(move |(label, prs): (String, Vec<Pr>)| {
        if config.peek().code_dirs.is_empty() {
            push_toast(toasts, ToastKind::Error, "Indique tes dossiers de code dans Réglages pour utiliser le checkout.".into());
        } else {
            checkout_dialog.set(Some((label, prs)));
        }
    });

    let run = use_callback(move |(pr, action): (Pr, Action)| {
        let Some(client) = api.read().clone() else {
            push_toast(toasts, ToastKind::Error, "Pas encore connecté à GitHub.".into());
            return;
        };
        dialog.set(None);
        busy.set(Some(pr.id.clone()));
        spawn(async move {
            let label = pr.short_ref();
            match client.run(&pr, &action).await {
                Ok(warning) => {
                    if action.removes_pr() {
                        prs.write().retain(|p| p.id != pr.id);
                    }
                    push_toast(toasts, ToastKind::Ok, action.done(&label));
                    if let Some(w) = warning {
                        push_toast(toasts, ToastKind::Error, w);
                    }
                    if !client.is_demo() {
                        on_refresh.call(());
                    }
                }
                Err(e) => push_toast(toasts, ToastKind::Error, format!("{label} : {e:#}")),
            }
            busy.set(None);
        });
    });
    // Merge d'une feature : une PR après l'autre, arrêt à la première erreur.
    let run_feature = use_callback(move |(label, plan, delete): (String, Vec<Pr>, bool)| {
        let Some(client) = api.read().clone() else {
            push_toast(toasts, ToastKind::Error, "Pas encore connecté à GitHub.".into());
            return;
        };
        dialog.set(None);
        spawn(async move {
            let total = plan.len();
            let mut merged = 0;
            for pr in plan {
                busy.set(Some(pr.id.clone()));
                let action = Action::Merge { method: pr.caps.default_method, delete_branch: delete && can_delete_branch(&pr) };
                match client.run(&pr, &action).await {
                    Ok(warning) => {
                        merged += 1;
                        prs.write().retain(|p| p.id != pr.id);
                        if let Some(w) = warning {
                            push_toast(toasts, ToastKind::Error, w);
                        }
                    }
                    Err(e) => {
                        push_toast(
                            toasts,
                            ToastKind::Error,
                            format!("{label} : arrêt sur {} ({merged}/{total} mergées) — {e:#}", pr.short_ref()),
                        );
                        break;
                    }
                }
            }
            busy.set(None);
            if merged == total {
                push_toast(toasts, ToastKind::Ok, format!("{label} : {total} PR mergées"));
            }
            if !client.is_demo() {
                on_refresh.call(());
            }
        });
    });
    let open_menu = use_callback(move |(pr, x, y): (Pr, f64, f64)| {
        // Ouvre vers le haut si le clic est trop bas dans la fenêtre.
        let size = window.inner_size();
        let height = size.height as f64 / window.scale_factor();
        menu.set(Some(MenuAt { pr, x, y, up: y > height - 380.0, height }));
    });

    let mut view = use_signal(|| View::Todo);
    let mut group_by = use_signal(|| GroupBy::Feature);
    let mut query = use_signal(String::new);
    let mut hidden = use_signal(|| config.peek().hidden_repos.iter().cloned().collect::<HashSet<String>>());
    let mut toggled = use_signal(HashSet::<String>::new);
    let mut now = use_signal(Utc::now);

    // Rafraîchit les « il y a X min » toutes les 30 s.
    use_future(move || async move {
        loop {
            tokio::time::sleep(Duration::from_secs(30)).await;
            now.set(Utc::now());
        }
    });
    // Et à chaque nouvelle synchro.
    use_effect(move || {
        let _ = sync.read();
        now.set(Utc::now());
    });

    // Repos connus, avec leur nombre de PR.
    let repos = use_memo(move || {
        let mut m: BTreeMap<String, usize> = BTreeMap::new();
        for p in prs.read().iter() {
            *m.entry(p.repo.clone()).or_default() += 1;
        }
        m.into_iter().collect::<Vec<_>>()
    });

    // Filtre repos + recherche (les compteurs des vues en dépendent).
    let base = use_memo(move || {
        let q = query.read().trim().to_lowercase();
        let hidden = hidden.read();
        prs.read()
            .iter()
            .filter(|p| !hidden.contains(&p.repo))
            .filter(|p| {
                q.is_empty()
                    || [p.title.as_str(), p.repo.as_str(), p.author.as_str(), p.branch.as_str(), p.ticket.as_deref().unwrap_or("")]
                        .iter()
                        .any(|f| f.to_lowercase().contains(&q))
                    || p.number.to_string() == q.trim_start_matches('#')
            })
            .cloned()
            .collect::<Vec<Pr>>()
    });
    let groups = use_memo(move || {
        let v = view();
        model::group(&base.read(), group_by(), |p| v.matches(p))
    });

    let s = sync.read().clone();
    let now_v = now();
    let total_prs: usize = groups.read().iter().map(|g| g.prs.len()).sum();
    let total_repos = {
        let gs = groups.read();
        gs.iter().flat_map(|g| g.prs.iter().map(|p| p.repo.clone())).collect::<HashSet<_>>().len()
    };
    let feature_count = groups.read().iter().filter(|g| matches!(g.kind, GroupKind::Ticket | GroupKind::Linked)).count();
    let summary = match group_by() {
        GroupBy::Feature => format!("{feature_count} features · {total_prs} PR · {total_repos} repos"),
        _ => format!("{total_prs} PR · {total_repos} repos"),
    };

    let (live_class, live_label) = if s.syncing {
        ("live syncing", "Synchro…")
    } else if s.error.is_some() {
        ("live error", "Erreur de synchro")
    } else if s.last_ok.is_some() {
        ("live", "En direct")
    } else {
        ("live syncing", "Connexion…")
    };
    let last_sync = s.last_ok.map(|t| match model::age(t, now_v).as_str() {
        "à l’instant" => "Synchro à l’instant".to_string(),
        a => format!("Synchro il y a {a}"),
    });
    let loading = s.last_ok.is_none() && s.error.is_none();
    let ticket_url = config.read().ticket_url.clone();

    rsx! {
        div { class: "app",
            header { class: "topbar",
                div { class: "brand",
                    svg { width: "20", height: "20", view_box: "0 0 24 24", fill: "none", stroke: "#ef9511", stroke_width: "1.8", stroke_linecap: "round", "aria-hidden": "true",
                        circle { cx: "6", cy: "6", r: "2.5" }
                        circle { cx: "6", cy: "18", r: "2.5" }
                        circle { cx: "18", cy: "18", r: "2.5" }
                        path { d: "M6 8.5v7M18 15.5V9a3 3 0 0 0-3-3h-4M13 4l-2 2 2 2" }
                    }
                    "PR viewer"
                }
                label { class: "search",
                    svg { width: "16", height: "16", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.8", stroke_linecap: "round", "aria-hidden": "true",
                        circle { cx: "11", cy: "11", r: "6.5" }
                        path { d: "M20 20l-4-4" }
                    }
                    input {
                        r#type: "search",
                        "aria-label": "Filtrer",
                        placeholder: "Ticket, repo, auteur, titre, #numéro…",
                        value: "{query}",
                        oninput: move |e| query.set(e.value()),
                    }
                }
                div { class: "sync",
                    span { class: "{live_class}", span { class: "dot" } "{live_label}" }
                    if let Some(t) = last_sync { span { "{t}" } }
                    button { class: "icon-btn", title: "Réglages", "aria-label": "Réglages", onclick: move |_| settings_open.set(true),
                        {gear_icon()}
                    }
                    button { class: "icon-btn", title: "Rafraîchir", "aria-label": "Rafraîchir", onclick: move |_| on_refresh.call(()),
                        svg { width: "16", height: "16", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.8", stroke_linecap: "round", "aria-hidden": "true",
                            path { d: "M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7" }
                        }
                    }
                }
            }

            div { class: "body",
                nav { class: "sidebar", "aria-label": "Vues",
                    div {
                        div { class: "side-title", "Vues" }
                        for v in View::ALL {
                            {
                                let n = base.read().iter().filter(|p| v.matches(p)).count();
                                let hot = v == View::Todo && n > 0;
                                rsx! {
                                    button {
                                        key: "{v.label()}",
                                        class: if view() == v { "nav-item active" } else { "nav-item" },
                                        onclick: move |_| view.set(v),
                                        "{v.label()}"
                                        span { class: if hot { "count hot" } else { "count" }, "{n}" }
                                    }
                                }
                            }
                        }
                    }
                    if !repos.read().is_empty() {
                        div {
                            div { class: "side-title", "Repos" }
                            for (name, n) in repos.read().clone() {
                                {
                                    let checked = !hidden.read().contains(&name);
                                    let toggle_name = name.clone();
                                    rsx! {
                                        label { key: "{name}", class: "repo",
                                            input {
                                                r#type: "checkbox",
                                                checked,
                                                onchange: move |_| {
                                                    {
                                                        let mut h = hidden.write();
                                                        if !h.remove(&toggle_name) {
                                                            h.insert(toggle_name.clone());
                                                        }
                                                    }
                                                    // Mémorisé dans les réglages pour le prochain lancement.
                                                    let mut next = config.peek().clone();
                                                    next.hidden_repos = hidden.peek().iter().cloned().collect();
                                                    next.hidden_repos.sort();
                                                    if let Err(e) = next.save() {
                                                        push_toast(toasts, ToastKind::Error, e);
                                                    }
                                                    config.set(next);
                                                },
                                            }
                                            span { class: "name mono", "{name}" }
                                            span { class: "count", "{n}" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    div { class: "hint",
                        if !login.read().is_empty() { div { "Connecté : @{login}" } }
                        button { class: "link-btn", onclick: move |_| settings_open.set(true),
                            {gear_icon()}
                            "Réglages"
                        }
                    }
                }

                main { class: "main",
                    div { class: "main-head",
                        h1 { "{view().label()}" }
                        if !loading { span { class: "summary", "{summary}" } }
                        div { class: "seg", role: "group", "aria-label": "Grouper par",
                            for (g, label) in [(GroupBy::Feature, "Feature"), (GroupBy::Repo, "Repo"), (GroupBy::List, "Liste")] {
                                button { key: "{label}", class: if group_by() == g { "on" } else { "" }, onclick: move |_| group_by.set(g), "{label}" }
                            }
                        }
                    }

                    if let Some(release) = update() {
                        UpdateBanner { key: "{release.version}", release }
                    }
                    if let Some(err) = config_error() {
                        div { class: "banner",
                            "Fichier de réglages illisible, valeurs par défaut utilisées. Ouvre les "
                            button { class: "link-btn inline", onclick: move |_| settings_open.set(true), "Réglages" }
                            " et enregistre pour le corriger. ({err})"
                        }
                    }
                    if let Some(err) = s.error.clone() {
                        if prs.read().is_empty() {
                            div { class: "empty",
                                h2 { "Impossible de charger les PR" }
                                p { "{err}" }
                            }
                        } else {
                            div { class: "banner", "Dernière synchro en échec, affichage des données précédentes. {err}" }
                        }
                    }

                    if loading {
                        div { class: "skeleton" }
                        div { class: "skeleton" }
                        div { class: "skeleton" }
                    } else if total_prs == 0 && s.error.is_none() {
                        div { class: "empty",
                            h2 { "Rien ici pour l’instant" }
                            p { "Aucune PR ne correspond à cette vue et à ces filtres." }
                        }
                    } else {
                        for g in groups.read().clone() {
                            {
                                let id = g.id.clone();
                                let default_closed = g.kind == GroupKind::Rest && group_by() == GroupBy::Feature;
                                let closed = default_closed ^ toggled.read().contains(&id);
                                let id2 = id.clone();
                                rsx! {
                                    GroupCard {
                                        key: "{id}",
                                        group: g,
                                        by: group_by(),
                                        closed,
                                        now: now_v,
                                        ticket_url: ticket_url.clone(),
                                        busy: busy(),
                                        show_author: view() != View::Mine,
                                        on_menu: open_menu,
                                        on_open: move |id: String| selected.set(Some(id)),
                                        on_merge: move |pr: Pr| dialog.set(Some(Dialog::Merge(pr))),
                                        on_merge_feature: move |(label, plan): (String, Vec<Pr>)| dialog.set(Some(Dialog::Feature(label, plan))),
                                        on_checkout: checkout_feature,
                                        on_toggle: move |_| {
                                            let mut t = toggled.write();
                                            if !t.remove(&id2) {
                                                t.insert(id2.clone());
                                            }
                                        },
                                    }
                                }
                            }
                        }
                    }
                }
            }

            if let Some(id) = selected() {
                if let Some(pr) = prs.read().iter().find(|p| p.id == id).cloned() {
                    PrDrawer { key: "{id}", pr, api, sync, now: now_v, on_close: move |_| selected.set(None) }
                }
            }
            if let Some(m) = menu() {
                ActionMenu {
                    at: m,
                    on_close: move |_| menu.set(None),
                    on_pick: move |(pr, choice): (Pr, MenuChoice)| {
                        menu.set(None);
                        match choice {
                            MenuChoice::Open => selected.set(Some(pr.id.clone())),
                            MenuChoice::Checkout => checkout_pr.call(pr),
                            MenuChoice::Run(action) => run((pr, action)),
                            MenuChoice::Ask(make) => dialog.set(Some(make(pr))),
                            MenuChoice::Copy(text, what) => match copy(&text) {
                                Ok(()) => push_toast(toasts, ToastKind::Ok, format!("{what} copié")),
                                Err(e) => push_toast(toasts, ToastKind::Error, format!("Copie impossible : {e}")),
                            },
                        }
                    },
                }
            }
            if let Some((label, prs)) = checkout_dialog() {
                CheckoutDialog {
                    label,
                    prs,
                    index: repo_index(),
                    busy: checking_out(),
                    on_cancel: move |_| checkout_dialog.set(None),
                    on_confirm: move |jobs: Vec<(Pr, LocalClone)>| do_checkout.call(jobs),
                }
            } else if let Some(Dialog::Feature(label, plan)) = dialog() {
                FeatureDialog {
                    label,
                    plan,
                    busy: busy().is_some(),
                    on_cancel: move |_| dialog.set(None),
                    on_confirm: move |args: (String, Vec<Pr>, bool)| run_feature(args),
                }
            } else if let Some(d) = dialog() {
                ActionDialog {
                    dialog: d,
                    busy: busy().is_some(),
                    on_cancel: move |_| dialog.set(None),
                    on_confirm: move |(pr, action): (Pr, Action)| run((pr, action)),
                }
            }
            if settings_open() {
                SettingsDialog {
                    config: config.peek().clone(),
                    on_cancel: move |_| settings_open.set(false),
                    on_test: move |_| {
                        spawn(async move {
                            let result = tokio::task::spawn_blocking(crate::notify::send_test)
                                .await
                                .unwrap_or_else(|e| Err(e.to_string()));
                            match result {
                                Ok(()) => push_toast(
                                    toasts,
                                    ToastKind::Ok,
                                    "Notification de test envoyée. Rien à l’écran ? Réglages Système › Notifications › PR viewer.".into(),
                                ),
                                Err(e) => push_toast(toasts, ToastKind::Error, format!("Notification impossible : {e}")),
                            }
                        });
                    },
                    on_save: move |next: Config| match next.save() {
                        Ok(()) => {
                            config.set(next);
                            config_error.set(None);
                            settings_open.set(false);
                            push_toast(toasts, ToastKind::Ok, "Réglages enregistrés".into());
                            on_refresh.call(());
                        }
                        Err(e) => push_toast(toasts, ToastKind::Error, e),
                    },
                }
            }
            div { class: "toasts", role: "status",
                for t in toasts() {
                    div { key: "{t.id}", class: if t.kind == ToastKind::Error { "toast error" } else { "toast" }, "{t.text}" }
                }
            }
        }
    }
}

pub(super) fn copy(text: &str) -> Result<(), String> {
    arboard::Clipboard::new().and_then(|mut c| c.set_text(text.to_string())).map_err(|e| e.to_string())
}
