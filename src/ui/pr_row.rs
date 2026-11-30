//! Ligne d'une PR : titre, statut de review, CI, diff, âge et actions rapides.

use super::ci::ci_cell;
use super::icons::link_icon;
use crate::model::{self, MergeState, Pr, Review};
use chrono::{DateTime, Utc};
use dioxus::prelude::*;

// `title` : titre affiché, nettoyé dans les groupes qui portent déjà le ticket.
// `show_author` : faux dans la vue « Mes PR », où la colonne ne dirait que « Moi ».
#[component]
pub(super) fn PrRow(
    pr: Pr,
    title: String,
    now: DateTime<Utc>,
    busy: bool,
    show_author: bool,
    on_menu: EventHandler<(Pr, f64, f64)>,
    on_open: EventHandler<String>,
    on_merge: EventHandler<Pr>,
) -> Element {
    let (pill_class, pill_label) = review_pill(&pr.review);
    let initials: String = pr.author.chars().take(2).collect();
    let age = model::age(pr.updated_at, now);
    let fresh = pr.is_fresh(now);
    let linked = pr.linked.join(", ");
    let show_merge = pr.merge_offered();
    let approved = matches!(pr.review, Review::Approved(_));
    // Approuvée : bouton vert. Sinon (repo sans review obligatoire) : bouton discret.
    let merge_class = if approved { "btn-merge" } else { "btn-merge quiet" };
    let merge_tip = if approved { "Merger la PR" } else { "Aucune review en attente : GitHub autorise le merge" };
    let merge_pr = pr.clone();
    let menu_pr = pr.clone();
    let open_id = pr.id.clone();
    let key_id = pr.id.clone();

    rsx! {
        div {
            class: "row",
            tabindex: "0",
            onclick: move |_| on_open.call(open_id.clone()),
            // Entrée ou Espace ouvre le panneau de détails.
            onkeydown: move |e: KeyboardEvent| match e.key() {
                Key::Enter => on_open.call(key_id.clone()),
                Key::Character(c) if c == " " => {
                    e.prevent_default();
                    on_open.call(key_id.clone());
                }
                _ => {}
            },
            span { class: if pr.needs_me() { "flag on" } else { "flag" } }
            span { class: "cell-main",
                span { class: "cell-title",
                    a {
                        href: "{pr.url}",
                        title: "{pr.title}",
                        onclick: move |e: MouseEvent| e.stop_propagation(),
                        onkeydown: move |e: KeyboardEvent| e.stop_propagation(),
                        "{title}"
                    }
                    span { class: "num", "#{pr.number}" }
                    for (cls, label, tip) in badges(&pr) {
                        span { key: "{label}", class: "badge {cls}", title: "{tip}", "{label}" }
                    }
                }
                span { class: "cell-repo", title: "{pr.branch}",
                    "{pr.repo}"
                    if !pr.linked.is_empty() {
                        span { class: "linked", title: "Liée par la description", {link_icon()} "{linked}" }
                    }
                    span { class: "branch", " · {pr.branch}" }
                }
            }
            if show_author {
                span { class: "author",
                    if !pr.mine {
                        span { class: "avatar",
                            "{initials}"
                            if !pr.avatar_url.is_empty() {
                                img { src: "{pr.avatar_url}", alt: "" }
                            }
                        }
                        "{pr.author}"
                    }
                }
            }
            span { span { class: pill_class, title: "{pill_label}", "{pill_label}" } }
            {ci_cell(pr.ci, true)}
            span { class: "diff", span { class: "add", "+{pr.additions}" } " " span { class: "del", "−{pr.deletions}" } }
            span { class: if fresh { "age fresh" } else { "age" }, "{age}" }
            span {
                class: "row-actions",
                onclick: move |e: MouseEvent| e.stop_propagation(),
                onkeydown: move |e: KeyboardEvent| e.stop_propagation(),
                if busy {
                    span { class: "working", "En cours…" }
                } else {
                    if show_merge {
                        button { class: "{merge_class}", title: "{merge_tip}", onclick: move |_| on_merge.call(merge_pr.clone()), "Merger" }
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

/// Pastille de review : (classe, libellé).
pub(super) fn review_pill(review: &Review) -> (&'static str, String) {
    match review {
        Review::Draft => ("pill draft", "Brouillon".to_string()),
        Review::RequestedFromMe => ("pill me", "Review demandée".to_string()),
        Review::Approved(n) => ("pill ok", format!("Approuvée · {n}")),
        Review::ChangesRequested => ("pill chg", "Changements demandés".to_string()),
        Review::Pending(r) if r.is_empty() => ("pill", "En attente".to_string()),
        Review::Pending(r) => ("pill", format!("En attente · {}", r.join(", "))),
    }
}

/// Pastilles d'état de merge : (classe, libellé, info-bulle).
pub(super) fn badges(pr: &Pr) -> Vec<(&'static str, &'static str, &'static str)> {
    let mut out = Vec::new();
    if pr.draft {
        return out;
    }
    match pr.caps.merge_state {
        MergeState::Dirty => out.push(("fail", "Conflits", "Conflits avec la branche de base à résoudre")),
        MergeState::Behind => out.push(("warn", "En retard", "Branche en retard sur la base : à mettre à jour avant le merge")),
        _ => {}
    }
    if pr.caps.auto_merge {
        out.push(("info", "Auto-merge", "GitHub mergera la PR dès que les conditions seront remplies"));
    }
    out
}
