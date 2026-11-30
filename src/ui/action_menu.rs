//! Menu « ⋯ » d'une PR : liens, copie, et actions selon l'état et les droits.

use super::action_dialog::Dialog;
use crate::model::{Action, MergeState, Pr};
use dioxus::prelude::*;

#[derive(Clone, PartialEq)]
pub(super) struct MenuAt {
    pub(super) pr: Pr,
    pub(super) x: f64,
    pub(super) y: f64,
    /// Ouvrir vers le haut (clic en bas de fenêtre).
    pub(super) up: bool,
    pub(super) height: f64,
}

#[derive(Clone)]
pub(super) enum MenuChoice {
    /// Ouvre le panneau de détails.
    Open,
    Run(Action),
    Ask(fn(Pr) -> Dialog),
    /// Bascule le clone local sur la branche de la PR.
    Checkout,
    /// Texte à copier, et ce que c'est (pour le toast).
    Copy(String, &'static str),
}

#[derive(Clone, PartialEq)]
pub(super) enum MenuItem {
    Link(&'static str, String),
    Pick(&'static str, MenuChoiceKey, bool),
    Sep,
}

/// `MenuChoice` contient un pointeur de fonction : on passe par une clé comparable pour les props.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum MenuChoiceKey {
    Details,
    Checkout,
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

pub(super) fn choice(key: MenuChoiceKey, pr: &Pr) -> MenuChoice {
    use MenuChoiceKey::*;
    match key {
        Details => MenuChoice::Open,
        Checkout => MenuChoice::Checkout,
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
pub(super) fn menu_items(pr: &Pr) -> Vec<MenuItem> {
    use MenuChoiceKey::*;
    let c = &pr.caps;
    let mut items = vec![
        MenuItem::Pick("Description et CI", Details, false),
        MenuItem::Pick("Checkout en local", Checkout, false),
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
pub(super) fn ActionMenu(at: MenuAt, on_close: EventHandler<()>, on_pick: EventHandler<(Pr, MenuChoice)>) -> Element {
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
