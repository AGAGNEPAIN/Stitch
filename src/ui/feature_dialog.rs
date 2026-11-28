//! Dialogue de confirmation du merge d'une feature entière.

use super::action_dialog::can_delete_branch;
use crate::model::{MergeState, Pr};
use dioxus::prelude::*;

#[component]
pub(super) fn FeatureDialog(
    label: String,
    plan: Vec<Pr>,
    busy: bool,
    on_cancel: EventHandler<()>,
    on_confirm: EventHandler<(String, Vec<Pr>, bool)>,
) -> Element {
    let mut delete = use_signal(|| true);
    let deletable = plan.iter().filter(|p| can_delete_branch(p)).count();
    let unstable = plan.iter().any(|p| p.caps.merge_state == MergeState::Unstable);
    let n = plan.len();
    let (label2, plan2) = (label.clone(), plan.clone());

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
            h2 { id: "dialog-title", "Merger la feature " span { class: if label.contains(' ') { "sub" } else { "mono" }, "{label}" } }
            p { class: "note", "Les {n} PR sont mergées une par une, dans cet ordre. L’opération s’arrête à la première erreur." }
            ol { class: "plan",
                for p in plan.iter() {
                    li { key: "{p.id}",
                        span { class: "mono", "{p.repo}#{p.number}" }
                        span { class: "plan-title", "{p.title}" }
                        span { class: "plan-method", "{p.caps.default_method.label()}" }
                    }
                }
            }
            if unstable { div { class: "banner", "Des checks non obligatoires échouent sur au moins une PR." } }
            if deletable > 0 {
                label { class: "radio",
                    input { r#type: "checkbox", checked: delete(), onchange: move |e| delete.set(e.checked()) }
                    "Supprimer les branches après merge"
                }
            }
            div { class: "dialog-actions",
                button { class: "btn", disabled: busy, onclick: move |_| on_cancel.call(()), "Annuler" }
                button {
                    class: "btn primary",
                    disabled: busy,
                    onclick: move |_| on_confirm.call((label2.clone(), plan2.clone(), delete())),
                    if busy { "En cours…" } else { "Merger les {n} PR" }
                }
            }
        }
    }
}
