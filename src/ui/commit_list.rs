//! Liste des commits d'une PR (du plus ancien au plus récent, comme sur GitHub).

use crate::model::{self, PrCommit};
use chrono::{DateTime, Utc};
use dioxus::prelude::*;

#[component]
pub(super) fn CommitList(commits: Vec<PrCommit>, total: usize, now: DateTime<Utc>) -> Element {
    if commits.is_empty() {
        return rsx! { p { class: "note", "Aucun commit." } };
    }
    let shown = commits.len();
    rsx! {
        ul { class: "commits",
            for (i, c) in commits.iter().enumerate() {
                li { key: "{i}", class: "commit",
                    if let Some(url) = &c.url {
                        a { class: "commit-sha mono", href: "{url}", title: "Voir le commit sur GitHub", "{c.sha}" }
                    } else {
                        span { class: "commit-sha mono", "{c.sha}" }
                    }
                    span { class: "commit-title", title: "{c.headline}", "{c.headline}" }
                    span { class: "commit-meta", "{c.author}" }
                    span { class: "commit-meta", if let Some(d) = c.date { "{model::age(d, now)}" } }
                }
            }
        }
        if total > shown {
            p { class: "note", "Seuls les {shown} premiers commits sur {total} sont affichés." }
        }
    }
}
