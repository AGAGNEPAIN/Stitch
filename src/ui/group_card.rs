//! Carte d'un groupe de PR (feature, repo ou liste) avec son en-tête et ses lignes.

use super::icons::link_icon;
use super::pr_row::PrRow;
use crate::model::{self, Group, GroupBy, GroupKind, Pr, Review, NO_TICKET};
use chrono::{DateTime, Utc};
use dioxus::prelude::*;

#[component]
pub(super) fn GroupCard(
    group: Group,
    by: GroupBy,
    closed: bool,
    now: DateTime<Utc>,
    ticket_url: Option<String>,
    busy: Option<String>,
    show_author: bool,
    on_menu: EventHandler<(Pr, f64, f64)>,
    on_open: EventHandler<String>,
    on_merge: EventHandler<Pr>,
    on_merge_feature: EventHandler<(String, Vec<Pr>)>,
    on_checkout: EventHandler<(String, Vec<Pr>)>,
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
    // Dans une feature, le ticket et le préfixe « feat: » sont déjà dits par l'en-tête : on les retire des lignes.
    let clean_titles = is_feature && matches!(group.kind, GroupKind::Ticket | GroupKind::Linked);
    let group_key = group.key.clone();
    let row_title = move |p: &Pr| if clean_titles { model::clean_title(&p.title, group_key.as_deref()) } else { p.title.clone() };
    let title = group.title.clone();
    // Merge de la feature : proposé si toutes ses PR sont hors brouillon et que j'ai le droit de les merger.
    let feature_label = group.key.clone().unwrap_or_else(|| group.title.clone());
    let offer_feature_merge = is_feature
        && !no_ticket
        && group.members.len() >= 2
        && group.members.iter().all(|p| p.caps.can_merge && !p.draft);
    let feature_plan = if offer_feature_merge { Some(model::feature_merge_plan(&group.members)) } else { None };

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
                        span { class: "group-title", if no_ticket { "{NO_TICKET}" } else { "{title}" } }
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
                        if is_feature && !no_ticket {
                            button {
                                class: "btn-merge quiet",
                                title: "Basculer tes clones locaux sur les branches de cette feature",
                                onclick: {
                                    let (label, prs) = (feature_label.clone(), group.prs.clone());
                                    move |e: MouseEvent| {
                                        e.stop_propagation();
                                        on_checkout.call((label.clone(), prs.clone()));
                                    }
                                },
                                "Checkout"
                            }
                        }
                        match feature_plan {
                            Some(Ok(plan)) => {
                                let label = feature_label.clone();
                                let count = plan.len();
                                rsx! {
                                    button {
                                        class: "btn-merge",
                                        title: "Merger les {count} PR de la feature, dans l’ordre des dépendances",
                                        onclick: move |e: MouseEvent| {
                                            e.stop_propagation();
                                            on_merge_feature.call((label.clone(), plan.clone()));
                                        },
                                        "Merger la feature"
                                    }
                                }
                            }
                            Some(Err(why)) => rsx! {
                                button {
                                    class: "btn-merge",
                                    disabled: true,
                                    title: "Pas encore mergeable — {why}",
                                    onclick: move |e: MouseEvent| e.stop_propagation(),
                                    "Merger la feature"
                                }
                            },
                            None => rsx! {},
                        }
                    }
                }
            }
            if !closed || !show_head {
                div { class: if show_author { "rows" } else { "rows no-author" },
                    for p in group.prs.iter().cloned() {
                        PrRow {
                            key: "{p.id}",
                            busy: busy.as_deref() == Some(p.id.as_str()),
                            title: row_title(&p),
                            show_author,
                            pr: p,
                            now,
                            on_menu,
                            on_open,
                            on_merge,
                        }
                    }
                }
            }
        }
    }
}

pub(super) fn bar_class(p: &Pr) -> &'static str {
    match p.review {
        Review::Approved(_) => "ok",
        Review::ChangesRequested => "chg",
        Review::RequestedFromMe => "me",
        Review::Draft => "draft",
        Review::Pending(_) => "",
    }
}
