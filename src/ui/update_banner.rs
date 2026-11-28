//! Bandeau « nouvelle version disponible ».

use crate::update::{CURRENT, RELEASES_URL, Release};
use dioxus::prelude::*;

#[component]
pub(super) fn UpdateBanner(release: Release) -> Element {
    // « Plus tard » masque le bandeau jusqu'au prochain lancement.
    let mut dismissed = use_signal(|| false);
    if dismissed() {
        return rsx! {};
    }
    rsx! {
        div { class: "banner update", role: "status",
            span { "La version {release.version} est disponible (tu utilises la {CURRENT})." }
            a { href: "{RELEASES_URL}", "Télécharger ↗" }
            button { class: "link-btn inline", onclick: move |_| dismissed.set(true), "Plus tard" }
        }
    }
}
