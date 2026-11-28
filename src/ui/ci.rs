//! Affichage de l'état de la CI : résumé d'une PR et détail d'un check.

use crate::model::{CheckState, Ci};
use dioxus::prelude::*;

pub(super) fn ci_cell(ci: Ci) -> Element {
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

pub(super) fn check_icon(state: CheckState) -> Element {
    let (color, shape) = match state {
        CheckState::Success => ("#25a74c", rsx! { circle { cx: "12", cy: "12", r: "9" } path { d: "M8 12.5l2.5 2.5L16 9.5" } }),
        CheckState::Failure => ("#da2828", rsx! { circle { cx: "12", cy: "12", r: "9" } path { d: "M9 9l6 6M15 9l-6 6" } }),
        CheckState::Running => ("#ef9511", rsx! { circle { cx: "12", cy: "12", r: "9", stroke_dasharray: "4 3" } circle { cx: "12", cy: "12", r: "2", fill: "#ef9511" } }),
        CheckState::Cancelled => ("#8f8f8f", rsx! { circle { cx: "12", cy: "12", r: "9" } path { d: "M8 12h8" } }),
        CheckState::Skipped => ("#8f8f8f", rsx! { circle { cx: "12", cy: "12", r: "9", stroke_dasharray: "2 3" } }),
    };
    rsx! {
        svg { width: "16", height: "16", view_box: "0 0 24 24", fill: "none", stroke: "{color}", stroke_width: "2", stroke_linecap: "round", "aria-hidden": "true",
            {shape}
        }
    }
}

pub(super) fn check_label(state: CheckState) -> &'static str {
    match state {
        CheckState::Success => "Réussi",
        CheckState::Failure => "Échec",
        CheckState::Running => "En cours",
        CheckState::Cancelled => "Annulé",
        CheckState::Skipped => "Ignoré",
    }
}

/// « 41 s », « 3 min 07 s », « 1 h 05 min ».
pub(super) fn fmt_secs(s: i64) -> String {
    match s {
        0..=59 => format!("{s} s"),
        60..=3599 => format!("{} min {:02} s", s / 60, s % 60),
        _ => format!("{} h {:02} min", s / 3600, (s % 3600) / 60),
    }
}
