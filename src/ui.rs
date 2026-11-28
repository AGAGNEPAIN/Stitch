use crate::SyncState;
use crate::config::Config;
use crate::github::Api;
use crate::model::{self, Action, Ci, Group, GroupBy, GroupKind, MergeMethod, MergeState, NO_TICKET, Pr, Review, View};
use dioxus::desktop::use_window;
use std::sync::atomic::{AtomicU64, Ordering};
use chrono::{DateTime, Utc};
use dioxus::prelude::*;
use std::collections::{BTreeMap, HashSet};
use std::time::Duration;

#[component]
pub fn Dashboard(
    prs: Signal<Vec<Pr>>,
    login: Signal<String>,
    api: Signal<Option<Api>>,
    sync: Signal<SyncState>,
    cfg: Config,
    on_refresh: EventHandler<()>,
) -> Element {
    // Actions : menu ⋯ ouvert, dialogue de confirmation, PR en cours de traitement, toasts.
    let mut menu = use_signal(|| None::<MenuAt>);
    let mut dialog = use_signal(|| None::<Dialog>);
    let mut busy = use_signal(|| None::<String>);
    let toasts = use_signal(Vec::<Toast>::new);
    let window = use_window();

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
    let open_menu = use_callback(move |(pr, x, y): (Pr, f64, f64)| {
        // Ouvre vers le haut si le clic est trop bas dans la fenêtre.
        let size = window.inner_size();
        let height = size.height as f64 / window.scale_factor();
        menu.set(Some(MenuAt { pr, x, y, up: y > height - 380.0, height }));
    });

    let mut view = use_signal(|| View::Todo);
    let mut group_by = use_signal(|| GroupBy::Feature);
    let mut query = use_signal(String::new);
    let mut hidden = use_signal(|| cfg.hidden_repos.iter().cloned().collect::<HashSet<String>>());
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
    let ticket_url = cfg.ticket_url.clone();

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
                                                    let mut h = hidden.write();
                                                    if !h.remove(&toggle_name) {
                                                        h.insert(toggle_name.clone());
                                                    }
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
                        div { "Config : ~/.config/pr-viewer/config.toml" }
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
                                        on_menu: open_menu,
                                        on_merge: move |pr: Pr| dialog.set(Some(Dialog::Merge(pr))),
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

            if let Some(m) = menu() {
                ActionMenu {
                    at: m,
                    on_close: move |_| menu.set(None),
                    on_pick: move |(pr, choice): (Pr, MenuChoice)| {
                        menu.set(None);
                        match choice {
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
            if let Some(d) = dialog() {
                ActionDialog {
                    dialog: d,
                    busy: busy().is_some(),
                    on_cancel: move |_| dialog.set(None),
                    on_confirm: move |(pr, action): (Pr, Action)| run((pr, action)),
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

#[component]
fn GroupCard(
    group: Group,
    by: GroupBy,
    closed: bool,
    now: DateTime<Utc>,
    ticket_url: Option<String>,
    busy: Option<String>,
    on_menu: EventHandler<(Pr, f64, f64)>,
    on_merge: EventHandler<Pr>,
    on_toggle: EventHandler<MouseEvent>,
) -> Element {
    let is_feature = by == GroupBy::Feature;
    let no_ticket = is_feature && group.kind == GroupKind::Rest;
    let linked_group = group.kind == GroupKind::Linked;
    let actions = group.action_count();
    let ready = group.ready_count();
    let n = group.prs.len();
    let meta = if is_feature && !no_ticket {
        format!("{} repo{} · {n} PR", group.repo_count(), if group.repo_count() > 1 { "s" } else { "" })
    } else {
        format!("{n} PR")
    };
    let action_label = if actions > 1 { format!("{actions} actions pour toi") } else { "1 action pour toi".to_string() };
    let ready_label = if ready > 1 { format!("{ready} prêtes à merger") } else { "1 prête à merger".to_string() };
    let progress = format!("{} / {n} approuvée{}", group.approved_count(), if group.approved_count() > 1 { "s" } else { "" });
    let link = match (is_feature, &group.key, &ticket_url) {
        (true, Some(k), Some(base)) => Some(format!("{base}{k}")),
        _ => None,
    };
    let show_head = by != GroupBy::List;

    rsx! {
        section { class: if no_ticket { "group noticket" } else { "group" },
            if show_head {
                div { class: "group-head", onclick: move |e| on_toggle.call(e),
                    span { class: if closed { "chev closed" } else { "chev" },
                        svg { width: "16", height: "16", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", "aria-hidden": "true",
                            path { d: "M6 9l6 6 6-6" }
                        }
                    }
                    if is_feature {
                        if let Some(k) = &group.key { span { class: "ticket", "{k}" } }
                        if linked_group {
                            span { class: "ticket linked", title: "Regroupées grâce aux liens dans leurs descriptions",
                                {link_icon()}
                                "PR liées"
                            }
                        }
                        span { class: "group-title", if no_ticket { "{NO_TICKET}" } else { "{group.title}" } }
                    } else {
                        span { class: "group-title mono", "{group.title}" }
                    }
                    span { class: "meta", "{meta}" }
                    div { class: "group-right",
                        if actions > 0 { span { class: "pill me", "{action_label}" } }
                        if ready > 0 { span { class: "pill ok", "{ready_label}" } }
                        if is_feature && !no_ticket {
                            span { class: "bars", "aria-hidden": "true",
                                for p in group.prs.iter() { span { key: "{p.id}", class: bar_class(p) } }
                            }
                            span { class: "meta", "{progress}" }
                        }
                        if let Some(href) = link {
                            a { href: "{href}", onclick: move |e: MouseEvent| e.stop_propagation(), "Ticket ↗" }
                        }
                    }
                }
            }
            if !closed || !show_head {
                div { class: "rows",
                    for p in group.prs.iter().cloned() {
                        PrRow { key: "{p.id}", busy: busy.as_deref() == Some(p.id.as_str()), pr: p, now, on_menu, on_merge }
                    }
                }
            }
        }
    }
}

fn link_icon() -> Element {
    rsx! {
        svg { width: "12", height: "12", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", "aria-hidden": "true",
            path { d: "M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1" }
        }
    }
}

fn bar_class(p: &Pr) -> &'static str {
    match p.review {
        Review::Approved(_) => "ok",
        Review::ChangesRequested => "chg",
        Review::RequestedFromMe => "me",
        Review::Draft => "draft",
        Review::Pending(_) => "",
    }
}

#[component]
fn PrRow(pr: Pr, now: DateTime<Utc>, busy: bool, on_menu: EventHandler<(Pr, f64, f64)>, on_merge: EventHandler<Pr>) -> Element {
    let (pill_class, pill_label) = match &pr.review {
        Review::Draft => ("pill draft", "Brouillon".to_string()),
        Review::RequestedFromMe => ("pill me", "Review demandée".to_string()),
        Review::Approved(n) => ("pill ok", format!("Approuvée · {n}")),
        Review::ChangesRequested => ("pill chg", "Changements demandés".to_string()),
        Review::Pending(r) if r.is_empty() => ("pill", "En attente".to_string()),
        Review::Pending(r) => ("pill", format!("En attente · {}", r.join(", "))),
    };
    let initials: String = pr.author.chars().take(2).collect();
    let author = if pr.mine { "Moi".to_string() } else { pr.author.clone() };
    let age = model::age(pr.updated_at, now);
    let fresh = pr.is_fresh(now);
    let linked = pr.linked.join(", ");
    let show_merge = pr.ready() && pr.caps.can_merge;
    let merge_pr = pr.clone();
    let menu_pr = pr.clone();

    rsx! {
        div { class: "row",
            span { class: if pr.needs_me() { "flag on" } else { "flag" } }
            span { class: "cell-main",
                span { class: "cell-title",
                    a { href: "{pr.url}", title: "{pr.title}", "{pr.title}" }
                    span { class: "num", "#{pr.number}" }
                }
                span { class: "cell-repo", title: "{pr.branch}",
                    "{pr.repo}"
                    if !pr.linked.is_empty() {
                        span { class: "linked", title: "Liée par la description", {link_icon()} "{linked}" }
                    }
                    span { class: "branch", " · {pr.branch}" }
                }
            }
            span { class: "author", span { class: "avatar", "{initials}" } "{author}" }
            span { span { class: pill_class, title: "{pill_label}", "{pill_label}" } }
            {ci_cell(pr.ci)}
            span { class: "diff", span { class: "add", "+{pr.additions}" } " " span { class: "del", "−{pr.deletions}" } }
            span { class: if fresh { "age fresh" } else { "age" }, "{age}" }
            span { class: "row-actions",
                if busy {
                    span { class: "working", "En cours…" }
                } else {
                    if show_merge {
                        button { class: "btn-merge", onclick: move |_| on_merge.call(merge_pr.clone()), "Merger" }
                    }
                    button {
                        class: "icon-btn small",
                        title: "Actions",
                        "aria-label": "Actions sur {pr.repo}#{pr.number}",
                        onclick: move |e: MouseEvent| {
                            let c = e.client_coordinates();
                            on_menu.call((menu_pr.clone(), c.x, c.y));
                        },
                        svg { width: "16", height: "16", view_box: "0 0 24 24", fill: "currentColor", "aria-hidden": "true",
                            circle { cx: "5", cy: "12", r: "1.6" }
                            circle { cx: "12", cy: "12", r: "1.6" }
                            circle { cx: "19", cy: "12", r: "1.6" }
                        }
                    }
                }
            }
        }
    }
}

fn ci_cell(ci: Ci) -> Element {
    match ci {
        Ci::Ok => rsx! {
            span { class: "ci",
                svg { width: "16", height: "16", view_box: "0 0 24 24", fill: "none", stroke: "#25a74c", stroke_width: "2", stroke_linecap: "round", "aria-hidden": "true",
                    circle { cx: "12", cy: "12", r: "9" }
                    path { d: "M8 12.5l2.5 2.5L16 9.5" }
                }
                "CI OK"
            }
        },
        Ci::Fail => rsx! {
            span { class: "ci fail",
                svg { width: "16", height: "16", view_box: "0 0 24 24", fill: "none", stroke: "#da2828", stroke_width: "2", stroke_linecap: "round", "aria-hidden": "true",
                    circle { cx: "12", cy: "12", r: "9" }
                    path { d: "M9 9l6 6M15 9l-6 6" }
                }
                "Échec"
            }
        },
        Ci::Running => rsx! {
            span { class: "ci",
                svg { width: "16", height: "16", view_box: "0 0 24 24", fill: "none", stroke: "#ef9511", stroke_width: "2", stroke_linecap: "round", "aria-hidden": "true",
                    circle { cx: "12", cy: "12", r: "9", stroke_dasharray: "4 3" }
                    circle { cx: "12", cy: "12", r: "2", fill: "#ef9511" }
                }
                "En cours"
            }
        },
        Ci::None => rsx! { span { class: "ci", "—" } },
    }
}

// ---------------------------------------------------------------------------
// Actions : menu, dialogues, toasts
// ---------------------------------------------------------------------------

#[derive(Clone, PartialEq)]
pub struct MenuAt {
    pr: Pr,
    x: f64,
    y: f64,
    /// Ouvrir vers le haut (clic en bas de fenêtre).
    up: bool,
    height: f64,
}

#[derive(Clone, PartialEq)]
pub enum Dialog {
    Merge(Pr),
    Approve(Pr),
    Close(Pr),
}

impl Dialog {
    fn pr(&self) -> &Pr {
        match self {
            Dialog::Merge(p) | Dialog::Approve(p) | Dialog::Close(p) => p,
        }
    }
}

#[derive(Clone)]
pub enum MenuChoice {
    Run(Action),
    Ask(fn(Pr) -> Dialog),
    /// Texte à copier, et ce que c'est (pour le toast).
    Copy(String, &'static str),
}

#[derive(Clone, PartialEq)]
enum MenuItem {
    Link(&'static str, String),
    Pick(&'static str, MenuChoiceKey, bool),
    Sep,
}

/// `MenuChoice` contient un pointeur de fonction : on passe par une clé comparable pour les props.
#[derive(Clone, Copy, PartialEq)]
enum MenuChoiceKey {
    CopyBranch,
    CopyCheckout,
    Approve,
    Merge,
    AutoMergeOn,
    AutoMergeOff,
    UpdateBranch,
    Ready,
    ToDraft,
    Close,
}

fn choice(key: MenuChoiceKey, pr: &Pr) -> MenuChoice {
    use MenuChoiceKey::*;
    match key {
        CopyBranch => MenuChoice::Copy(pr.branch.clone(), "Nom de branche"),
        CopyCheckout => MenuChoice::Copy(format!("gh pr checkout {} -R {}/{}", pr.number, pr.owner, pr.repo), "Commande"),
        Approve => MenuChoice::Ask(Dialog::Approve),
        Merge => MenuChoice::Ask(Dialog::Merge),
        AutoMergeOn => MenuChoice::Run(Action::EnableAutoMerge { method: pr.caps.default_method }),
        AutoMergeOff => MenuChoice::Run(Action::DisableAutoMerge),
        UpdateBranch => MenuChoice::Run(Action::UpdateBranch),
        Ready => MenuChoice::Run(Action::ReadyForReview),
        ToDraft => MenuChoice::Run(Action::ConvertToDraft),
        Close => MenuChoice::Ask(Dialog::Close),
    }
}

/// Entrées du menu selon l'état de la PR et les droits sur le repo.
fn menu_items(pr: &Pr) -> Vec<MenuItem> {
    use MenuChoiceKey::*;
    let c = &pr.caps;
    let mut items = vec![
        MenuItem::Link("Ouvrir sur GitHub", pr.url.clone()),
        MenuItem::Link("Voir les fichiers modifiés", format!("{}/files", pr.url)),
        MenuItem::Pick("Copier le nom de branche", CopyBranch, false),
        MenuItem::Pick("Copier « gh pr checkout »", CopyCheckout, false),
        MenuItem::Sep,
    ];
    let before = items.len();
    if !pr.mine && !pr.draft {
        items.push(MenuItem::Pick("Approuver…", Approve, false));
    }
    if c.can_merge && !pr.draft {
        items.push(MenuItem::Pick("Merger…", Merge, false));
    }
    // GitHub refuse l'auto-merge sur une PR déjà mergeable : on ne le propose que si elle est bloquée.
    if c.can_enable_auto_merge && !c.auto_merge && !pr.draft && c.merge_state != MergeState::Clean {
        items.push(MenuItem::Pick("Auto-merge quand c’est prêt", AutoMergeOn, false));
    }
    if c.auto_merge && c.can_disable_auto_merge {
        items.push(MenuItem::Pick("Désactiver l’auto-merge", AutoMergeOff, false));
    }
    if c.can_update_branch && c.merge_state == MergeState::Behind {
        items.push(MenuItem::Pick("Mettre à jour la branche", UpdateBranch, false));
    }
    if pr.draft && c.can_update {
        items.push(MenuItem::Pick("Marquer prête pour review", Ready, false));
    }
    if !pr.draft && pr.mine && c.can_update {
        items.push(MenuItem::Pick("Repasser en brouillon", ToDraft, false));
    }
    if c.can_close {
        if items.len() > before {
            items.push(MenuItem::Sep);
        }
        items.push(MenuItem::Pick("Fermer la PR…", Close, true));
    }
    if matches!(items.last(), Some(MenuItem::Sep)) {
        items.pop();
    }
    items
}

#[component]
fn ActionMenu(at: MenuAt, on_close: EventHandler<()>, on_pick: EventHandler<(Pr, MenuChoice)>) -> Element {
    let items = menu_items(&at.pr);
    let vertical = if at.up {
        format!("bottom: {}px;", (at.height - at.y + 8.0).max(8.0))
    } else {
        format!("top: {}px;", at.y + 8.0)
    };
    let style = format!("left: {}px; {vertical}", at.x + 8.0);
    rsx! {
        div { class: "backdrop clear", onclick: move |_| on_close.call(()) }
        div {
            class: "menu",
            role: "menu",
            style: "{style}",
            tabindex: "-1",
            onmounted: move |e| async move { let _ = e.set_focus(true).await; },
            onkeydown: move |e: KeyboardEvent| if e.key() == Key::Escape { on_close.call(()) },
            div { class: "menu-head mono", "{at.pr.repo}#{at.pr.number}" }
            for (i, item) in items.into_iter().enumerate() {
                match item {
                    MenuItem::Sep => rsx! { div { key: "{i}", class: "menu-sep" } },
                    MenuItem::Link(label, href) => rsx! {
                        a { key: "{i}", class: "menu-item", role: "menuitem", href: "{href}", onclick: move |_| on_close.call(()), "{label} ↗" }
                    },
                    MenuItem::Pick(label, key, danger) => {
                        let pr = at.pr.clone();
                        rsx! {
                            button {
                                key: "{i}",
                                class: if danger { "menu-item danger" } else { "menu-item" },
                                role: "menuitem",
                                onclick: move |_| on_pick.call((pr.clone(), choice(key, &pr))),
                                "{label}"
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn ActionDialog(dialog: Dialog, busy: bool, on_cancel: EventHandler<()>, on_confirm: EventHandler<(Pr, Action)>) -> Element {
    let pr = dialog.pr().clone();
    let caps = pr.caps.clone();
    let mut method = use_signal(|| caps.default_method);
    let mut delete_branch = use_signal(|| true);
    let mut comment = use_signal(String::new);
    let can_delete = !caps.delete_branch_on_merge && caps.head_ref_id.is_some();
    let warning = caps.merge_state.warning();
    let offer_auto = caps.can_enable_auto_merge
        && !caps.auto_merge
        && matches!(caps.merge_state, MergeState::Blocked | MergeState::Behind | MergeState::Unknown | MergeState::Unstable);
    let methods: Vec<MergeMethod> = if caps.merge_methods.is_empty() { vec![caps.default_method] } else { caps.merge_methods.clone() };

    let (title, confirm_label, confirm_class) = match &dialog {
        Dialog::Merge(_) => ("Merger", "Merger", "btn primary"),
        Dialog::Approve(_) => ("Approuver", "Approuver", "btn primary"),
        Dialog::Close(_) => ("Fermer", "Fermer la PR", "btn danger"),
    };
    let kind = match &dialog {
        Dialog::Merge(_) => 0,
        Dialog::Approve(_) => 1,
        Dialog::Close(_) => 2,
    };
    let (pr_confirm, pr_auto) = (pr.clone(), pr.clone());

    rsx! {
        div { class: "backdrop", onclick: move |_| if !busy { on_cancel.call(()) } }
        div {
            class: "dialog",
            role: "dialog",
            "aria-modal": "true",
            "aria-labelledby": "dialog-title",
            tabindex: "-1",
            onmounted: move |e| async move { let _ = e.set_focus(true).await; },
            onkeydown: move |e: KeyboardEvent| if e.key() == Key::Escape && !busy { on_cancel.call(()) },
            h2 { id: "dialog-title", "{title} " span { class: "mono", "{pr.repo}#{pr.number}" } }
            p { class: "dialog-pr", "{pr.title}" }

            if kind == 0 {
                if let Some(w) = warning { div { class: "banner", "{w}" } }
                fieldset { class: "methods",
                    legend { "Méthode" }
                    for m in methods {
                        label { key: "{m.api()}", class: "radio",
                            input { r#type: "radio", name: "method", checked: method() == m, onchange: move |_| method.set(m) }
                            "{m.label()}"
                        }
                    }
                }
                if can_delete {
                    label { class: "radio",
                        input { r#type: "checkbox", checked: delete_branch(), onchange: move |e| delete_branch.set(e.checked()) }
                        "Supprimer la branche "
                        span { class: "mono", "{pr.branch}" }
                    }
                } else if caps.delete_branch_on_merge {
                    p { class: "note", "Le repo supprime la branche automatiquement après le merge." }
                }
            }
            if kind == 1 {
                label { class: "field",
                    "Commentaire (facultatif)"
                    textarea { rows: "3", value: "{comment}", oninput: move |e| comment.set(e.value()) }
                }
            }
            if kind == 2 {
                p { class: "note", "La PR sera fermée sans être mergée. Elle pourra être rouverte sur GitHub." }
            }

            div { class: "dialog-actions",
                button { class: "btn", disabled: busy, onclick: move |_| on_cancel.call(()), "Annuler" }
                if kind == 0 && offer_auto {
                    button {
                        class: "btn",
                        disabled: busy,
                        title: "Active l’auto-merge : GitHub mergera dès que les conditions seront remplies",
                        onclick: move |_| on_confirm.call((pr_auto.clone(), Action::EnableAutoMerge { method: method() })),
                        "Merger quand c’est prêt"
                    }
                }
                button {
                    class: confirm_class,
                    disabled: busy,
                    onclick: move |_| {
                        let action = match kind {
                            0 => Action::Merge { method: method(), delete_branch: can_delete && delete_branch() },
                            1 => Action::Approve { comment: comment() },
                            _ => Action::Close,
                        };
                        on_confirm.call((pr_confirm.clone(), action));
                    },
                    if busy { "En cours…" } else { "{confirm_label}" }
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum ToastKind {
    Ok,
    Error,
}

#[derive(Clone, PartialEq)]
pub struct Toast {
    id: u64,
    kind: ToastKind,
    text: String,
}

/// Affiche un toast, retiré au bout de quelques secondes.
fn push_toast(mut toasts: Signal<Vec<Toast>>, kind: ToastKind, text: String) {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    toasts.write().push(Toast { id, kind, text });
    let secs = if kind == ToastKind::Error { 8 } else { 4 };
    spawn(async move {
        tokio::time::sleep(Duration::from_secs(secs)).await;
        toasts.write().retain(|t| t.id != id);
    });
}

fn copy(text: &str) -> Result<(), String> {
    arboard::Clipboard::new().and_then(|mut c| c.set_text(text.to_string())).map_err(|e| e.to_string())
}
