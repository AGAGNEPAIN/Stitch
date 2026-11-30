//! Dialogue de checkout d'une feature : une branche par repo, au choix quand plusieurs PR sont dans le même repo.

use crate::checkout::{self, LocalClone, RepoIndex};
use crate::model::Pr;
use dioxus::prelude::*;
use std::collections::{BTreeMap, HashMap};

#[component]
pub(super) fn CheckoutDialog(
    label: String,
    prs: Vec<Pr>,
    index: RepoIndex,
    busy: bool,
    on_cancel: EventHandler<()>,
    on_confirm: EventHandler<Vec<(Pr, LocalClone)>>,
) -> Element {
    // PR choisie pour chaque repo (la première par défaut).
    let mut picked = use_signal(HashMap::<String, String>::new);
    let mut by_repo: BTreeMap<String, Vec<Pr>> = BTreeMap::new();
    for p in &prs {
        by_repo.entry(checkout::repo_key(&p.owner, &p.repo)).or_default().push(p.clone());
    }
    let rows: Vec<(String, Vec<Pr>, Option<LocalClone>, String)> = by_repo
        .into_iter()
        .map(|(key, group)| {
            let chosen = picked.read().get(&key).cloned().unwrap_or_else(|| group[0].id.clone());
            let clone = checkout::find(&index, &group[0]);
            (key, group, clone, chosen)
        })
        .collect();
    let ready = rows.iter().filter(|r| r.2.is_some()).count();
    let jobs: Vec<(Pr, LocalClone)> = rows
        .iter()
        .filter_map(|(_, group, clone, chosen)| {
            let pr = group.iter().find(|p| &p.id == chosen)?;
            Some((pr.clone(), clone.clone()?))
        })
        .collect();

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
            h2 { id: "dialog-title", "Checkout de la feature " span { class: if label.contains(' ') { "sub" } else { "mono" }, "{label}" } }
            p { class: "note", "Chaque clone bascule sur la branche de sa PR. Un clone avec des modifications non commitées est ignoré : rien n’est jamais écrasé." }
            div { class: "co-list",
                for (key, group, clone, chosen) in rows {
                    div { key: "{key}", class: "co-repo",
                        div { class: "co-head",
                            span { class: "mono", "{group[0].owner}/{group[0].repo}" }
                            match &clone {
                                Some(c) => rsx! { span { class: "help co-path", title: "{c.path.display()}", "{c.path.display()}" } },
                                None => rsx! { span { class: "co-missing", "Clone introuvable" } },
                            }
                        }
                        if group.len() == 1 {
                            span { class: "co-branch mono", "{group[0].branch}" }
                        } else {
                            for p in group.iter() {
                                label { key: "{p.id}", class: "radio",
                                    input {
                                        r#type: "radio",
                                        name: "{key}",
                                        checked: p.id == chosen,
                                        disabled: clone.is_none(),
                                        onchange: {
                                            let (k, id) = (key.clone(), p.id.clone());
                                            move |_| { picked.write().insert(k.clone(), id.clone()); }
                                        },
                                    }
                                    span { class: "mono", "#{p.number}" }
                                    span { class: "co-branch mono", "{p.branch}" }
                                }
                            }
                        }
                    }
                }
            }
            if ready == 0 {
                div { class: "banner", "Aucun clone trouvé. Vérifie les dossiers de code dans Réglages." }
            }
            div { class: "dialog-actions",
                button { class: "btn", disabled: busy, onclick: move |_| on_cancel.call(()), "Annuler" }
                button {
                    class: "btn primary",
                    disabled: busy || ready == 0,
                    onclick: move |_| on_confirm.call(jobs.clone()),
                    if busy { "En cours…" } else if ready > 1 { "Checkout dans {ready} repos" } else { "Checkout" }
                }
            }
        }
    }
}
