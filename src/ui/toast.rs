//! Notifications éphémères affichées en bas à droite.

use dioxus::prelude::*;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum ToastKind {
    Ok,
    Error,
}

#[derive(Clone, PartialEq)]
pub(super) struct Toast {
    pub(super) id: u64,
    pub(super) kind: ToastKind,
    pub(super) text: String,
}

/// Affiche un toast, retiré au bout de quelques secondes.
pub(super) fn push_toast(mut toasts: Signal<Vec<Toast>>, kind: ToastKind, text: String) {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    toasts.write().push(Toast { id, kind, text });
    let secs = if kind == ToastKind::Error { 8 } else { 4 };
    spawn(async move {
        tokio::time::sleep(Duration::from_secs(secs)).await;
        toasts.write().retain(|t| t.id != id);
    });
}
