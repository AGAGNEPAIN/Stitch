//! Dialogue de confirmation d'une action sur une PR (merge, approbation, fermeture).

use crate::model::{Action, MergeMethod, MergeState, Pr};
use dioxus::prelude::*;

#[derive(Clone, PartialEq)]
pub(super) enum Dialog {
    Merge(Pr),
    Approve(Pr),
    Close(Pr),
    /// Merge d'une feature : libellé (clé de ticket ou titre) et PR dans l'ordre de merge.
    Feature(String, Vec<Pr>),
}

impl Dialog {
    fn pr(&self) -> &Pr {
        match self {
            Dialog::Merge(p) | Dialog::Approve(p) | Dialog::Close(p) => p,
            Dialog::Feature(_, prs) => &prs[0],
        }
    }
}

/// La branche peut être supprimée par l'app (le repo ne le fait pas déjà, et elle n'est pas sur un fork).
pub(super) fn can_delete_branch(pr: &Pr) -> bool {
    !pr.caps.delete_branch_on_merge && pr.caps.head_ref_id.is_some()
}

#[component]
pub(super) fn ActionDialog(dialog: Dialog, busy: bool, on_cancel: EventHandler<()>, on_confirm: EventHandler<(Pr, Action)>) -> Element {
    let pr = dialog.pr().clone();
    let caps = pr.caps.clone();
    let mut method = use_signal(|| caps.default_method);
    let mut delete_branch = use_signal(|| true);
    let mut comment = use_signal(String::new);
    let can_delete = can_delete_branch(&pr);
    let warning = caps.merge_state.warning();
    let offer_auto = caps.can_enable_auto_merge
        && !caps.auto_merge
        && matches!(caps.merge_state, MergeState::Blocked | MergeState::Behind | MergeState::Unknown | MergeState::Unstable);
    let methods: Vec<MergeMethod> = if caps.merge_methods.is_empty() { vec![caps.default_method] } else { caps.merge_methods.clone() };

    let (title, confirm_label, confirm_class) = match &dialog {
        Dialog::Merge(_) => ("Merger", "Merger", "btn primary"),
        Dialog::Approve(_) => ("Approuver", "Approuver", "btn primary"),
        Dialog::Close(_) | Dialog::Feature(..) => ("Fermer", "Fermer la PR", "btn danger"),
    };
    let kind = match &dialog {
        Dialog::Merge(_) => 0,
        Dialog::Approve(_) => 1,
        Dialog::Close(_) | Dialog::Feature(..) => 2,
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
