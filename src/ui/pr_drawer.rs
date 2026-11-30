//! Panneau latéral d'une PR : description et détail des checks CI.

use super::ci::{check_icon, check_label, ci_cell, fmt_secs};
use super::commit_list::CommitList;
use super::pr_row::review_pill;
use crate::SyncState;
use crate::github::Api;
use crate::model::{self, CheckState, Pr};
use chrono::{DateTime, Utc};
use dioxus::prelude::*;

/// Panneau latéral : description de la PR (rendue par GitHub) et détail des checks CI.
/// Les données sont rechargées à chaque synchro tant que le panneau est ouvert.
#[component]
pub(super) fn PrDrawer(pr: Pr, api: Signal<Option<Api>>, sync: Signal<SyncState>, now: DateTime<Utc>, on_close: EventHandler<()>) -> Element {
    let fetch_pr = pr.clone();
    let details = use_resource(move || {
        // Lire la synchro abonne la ressource : elle se relance après chaque synchro.
        let _ = sync.read().last_ok;
        let client = api.read().clone();
        let pr = fetch_pr.clone();
        async move {
            let Some(client) = client else { return Err("Pas encore connecté à GitHub.".to_string()) };
            client.details(&pr).await.map_err(|e| format!("{e:#}"))
        }
    });
    let state = (*details.value().read()).clone();

    let (pill_class, pill_label) = review_pill(&pr.review);
    let author = if pr.mine { "Moi".to_string() } else { pr.author.clone() };
    let age = model::age(pr.updated_at, now);
    let files = format!("{}/files", pr.url);

    rsx! {
        div { class: "backdrop drawer-bd", onclick: move |_| on_close.call(()) }
        aside {
            class: "drawer",
            role: "dialog",
            "aria-modal": "true",
            "aria-labelledby": "drawer-title",
            tabindex: "-1",
            onmounted: move |e| async move { let _ = e.set_focus(true).await; },
            onkeydown: move |e: KeyboardEvent| if e.key() == Key::Escape { on_close.call(()) },
            header { class: "drawer-head",
                div { class: "drawer-top",
                    span { class: "mono drawer-ref", "{pr.repo}#{pr.number}" }
                    a { href: "{pr.url}", "Ouvrir sur GitHub ↗" }
                    a { href: "{files}", "Fichiers ↗" }
                    button { class: "icon-btn small", title: "Fermer", "aria-label": "Fermer", onclick: move |_| on_close.call(()),
                        svg { width: "16", height: "16", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.8", stroke_linecap: "round", "aria-hidden": "true",
                            path { d: "M6 6l12 12M18 6L6 18" }
                        }
                    }
                }
                h2 { id: "drawer-title", "{pr.title}" }
                div { class: "drawer-meta",
                    span { class: "{pill_class}", "{pill_label}" }
                    span { "{author}" }
                    span { class: "mono branch", "{pr.branch}" }
                    span { class: "diff", span { class: "add", "+{pr.additions}" } " " span { class: "del", "−{pr.deletions}" } }
                    span { "{age}" }
                }
            }
            div { class: "drawer-body",
                section { class: "drawer-sec",
                    h3 { "CI" {ci_cell(pr.ci, false)} }
                    match state.clone() {
                        None => rsx! { p { class: "note", "Chargement…" } },
                        Some(Err(e)) => rsx! { div { class: "banner", "{e}" } },
                        Some(Ok(d)) if d.checks.is_empty() => rsx! { p { class: "note", "Aucun check sur le dernier commit." } },
                        Some(Ok(d)) => {
                            let summary = [
                                (CheckState::Failure, "en échec"),
                                (CheckState::Running, "en cours"),
                                (CheckState::Cancelled, "annulés"),
                                (CheckState::Success, "réussis"),
                                (CheckState::Skipped, "ignorés"),
                            ]
                            .iter()
                            .filter_map(|(s, label)| match d.count(*s) {
                                0 => None,
                                n => Some(format!("{n} {label}")),
                            })
                            .collect::<Vec<_>>()
                            .join(" · ");
                            let truncated = d.total_checks > d.checks.len();
                            rsx! {
                                p { class: "note", "{summary}" }
                                ul { class: "checks",
                                    for (i, c) in d.checks.iter().enumerate() {
                                        li { key: "{i}", class: if c.state == CheckState::Failure { "check fail" } else { "check" },
                                            {check_icon(c.state)}
                                            span { class: "check-name",
                                                if let Some(g) = &c.group { span { class: "check-group", "{g} / " } }
                                                "{c.name}"
                                            }
                                            span { class: "check-state", "{check_label(c.state)}" }
                                            span { class: "check-time", if let Some(s) = c.duration_secs { "{fmt_secs(s)}" } }
                                            if let Some(u) = &c.url { a { href: "{u}", "Détails ↗" } } else { span {} }
                                        }
                                    }
                                }
                                if truncated {
                                    p { class: "note", "Seuls les {d.checks.len()} premiers checks sur {d.total_checks} sont affichés." }
                                }
                            }
                        }
                    }
                }
                section { class: "drawer-sec",
                    h3 { "Description" }
                    match state.clone() {
                        None => rsx! { p { class: "note", "Chargement…" } },
                        Some(Err(_)) => rsx! {},
                        Some(Ok(d)) if d.body_html.trim().is_empty() => rsx! { p { class: "note", "Pas de description." } },
                        Some(Ok(d)) => rsx! { div { class: "md", dangerous_inner_html: "{d.body_html}" } },
                    }
                }
                section { class: "drawer-sec",
                    h3 {
                        "Commits"
                        if let Some(Ok(d)) = &state {
                            span { class: "h3-count", "{d.total_commits}" }
                        }
                    }
                    match state {
                        None => rsx! { p { class: "note", "Chargement…" } },
                        Some(Err(_)) => rsx! {},
                        Some(Ok(d)) => rsx! { CommitList { commits: d.commits.clone(), total: d.total_commits, now } },
                    }
                }
            }
        }
    }
}
