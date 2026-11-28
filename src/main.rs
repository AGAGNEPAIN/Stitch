// Sur macOS/Windows en release : pas de console attachée.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod config;
mod github;
mod model;
mod ui;

use config::Config;
use dioxus::desktop::trayicon::menu::{Menu, MenuItem, PredefinedMenuItem};
use dioxus::desktop::trayicon::{DioxusTrayIcon, TrayIconBuilder};
use dioxus::desktop::{
    Config as DesktopConfig, LogicalSize, WindowBuilder, WindowCloseBehaviour, icon_from_memory, use_tray_menu_event_handler,
    use_window,
};
use dioxus::prelude::*;
use github::{Api, GitHub};
use model::{Pr, View};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Notify;

const CSS: &str = include_str!("../assets/style.css");
const TRAY_PNG: &[u8] = include_bytes!("../assets/tray.png");
const ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");

fn main() {
    let window = WindowBuilder::new()
        .with_title("PR viewer")
        .with_inner_size(LogicalSize::new(1280.0, 820.0))
        .with_min_inner_size(LogicalSize::new(760.0, 480.0));
    let mut cfg = DesktopConfig::new()
        .with_window(window)
        .with_background_color((29, 29, 29, 255))
        .with_disable_context_menu(!cfg!(debug_assertions))
        // Fermer la fenêtre la masque : l'app reste dans la barre de menus.
        .with_close_behaviour(WindowCloseBehaviour::WindowHides)
        .with_tray_icon_show_window_on_click(true);
    if let Ok(icon) = icon_from_memory(ICON_PNG) {
        cfg = cfg.with_icon(icon);
    }
    dioxus::LaunchBuilder::desktop().with_cfg(cfg).launch(App);
}

/// État de la synchronisation, affiché dans l'en-tête.
#[derive(Clone, Default, PartialEq)]
pub struct SyncState {
    pub syncing: bool,
    pub last_ok: Option<chrono::DateTime<chrono::Utc>>,
    pub error: Option<String>,
}

#[component]
fn App() -> Element {
    let config = use_hook(Config::load);
    let cfg = config.clone().unwrap_or_default();
    let config_error = config.err();

    let prs = use_signal(Vec::<Pr>::new);
    let login = use_signal(String::new);
    let api = use_signal(|| None::<Api>);
    let sync = use_signal(SyncState::default);
    let notify = use_hook(|| Arc::new(Notify::new()));

    // Boucle de synchro : poll des notifications + rechargement complet périodique.
    use_future({
        let cfg = cfg.clone();
        let notify = notify.clone();
        move || sync_loop(cfg.clone(), config_error.clone(), prs, login, api, sync, notify.clone())
    });

    // Icône dans la barre de menus, avec le nombre de PR à traiter à côté.
    let tray = use_hook(|| {
        let menu = Menu::new();
        let open = MenuItem::with_id("open", "Ouvrir le dashboard", true, None);
        let refresh = MenuItem::with_id("refresh", "Rafraîchir", true, None);
        let _ = menu.append_items(&[&open, &refresh, &PredefinedMenuItem::separator(), &PredefinedMenuItem::quit(Some("Quitter"))]);
        let mut builder = TrayIconBuilder::new().with_menu(Box::new(menu)).with_menu_on_left_click(false).with_tooltip("PR viewer");
        if let Ok(icon) = icon_from_memory::<DioxusTrayIcon>(TRAY_PNG) {
            builder = builder.with_icon(icon).with_icon_as_template(true);
        }
        builder.build().ok()
    });

    let window = use_window();
    use_tray_menu_event_handler({
        let notify = notify.clone();
        move |event| match event.id().as_ref() {
            "open" => {
                window.set_visible(true);
                window.set_focus();
            }
            "refresh" => notify.notify_one(),
            _ => {}
        }
    });

    let todo = use_memo(move || prs.read().iter().filter(|p| View::Todo.matches(p)).count());
    use_effect(move || {
        let n = todo();
        if let Some(t) = &tray {
            t.set_title(if n > 0 { Some(format!(" {n}")) } else { None });
        }
    });

    let on_refresh = {
        let notify = notify.clone();
        move |_: ()| notify.notify_one()
    };

    rsx! {
        style { {CSS} }
        ui::Dashboard { prs, login, api, sync, cfg, on_refresh }
    }
}

async fn sync_loop(
    cfg: Config,
    config_error: Option<String>,
    mut prs: Signal<Vec<Pr>>,
    mut login: Signal<String>,
    mut api: Signal<Option<Api>>,
    mut sync: Signal<SyncState>,
    notify: Arc<Notify>,
) {
    if let Some(e) = config_error {
        return sync.set(SyncState { error: Some(e), ..Default::default() });
    }
    if std::env::var_os("PR_VIEWER_DEMO").is_some() {
        api.set(Some(Api::demo()));
        let snap = github::demo_snapshot();
        login.set(snap.login);
        prs.set(snap.prs);
        return sync.set(SyncState { last_ok: Some(chrono::Utc::now()), ..Default::default() });
    }
    let token = match github::resolve_token(&cfg) {
        Ok(t) => t,
        Err(e) => return sync.set(SyncState { error: Some(e.to_string()), ..Default::default() }),
    };
    let mut gh = match GitHub::new(token) {
        Ok(gh) => gh,
        Err(e) => return sync.set(SyncState { error: Some(e.to_string()), ..Default::default() }),
    };
    api.set(Some(gh.api.clone()));

    let full_every = Duration::from_secs(cfg.full_refresh_secs.max(10));
    let mut poll_every = Duration::from_secs(60);
    let mut last_full: Option<Instant> = None;
    let mut last_poll = Instant::now();
    let mut force = true;

    loop {
        let due = last_full.is_none_or(|t| t.elapsed() >= full_every);
        // Entre deux rechargements complets, le poll des notifications peut déclencher une synchro anticipée.
        if !force && !due && last_poll.elapsed() >= poll_every {
            last_poll = Instant::now();
            if let Ok((changed, interval)) = gh.notifications_changed().await {
                poll_every = Duration::from_secs(interval.max(30));
                force = changed;
            }
        }
        if force || due {
            // L'indicateur « Synchro… » ne s'affiche que pour une synchro demandée ou déclenchée,
            // pas pour le rechargement périodique (sinon il clignote toutes les 30 s).
            let first = last_full.is_none();
            if force || first {
                sync.with_mut(|s| s.syncing = true);
            }
            match gh.fetch(&cfg).await {
                Ok(snap) => {
                    if *login.peek() != snap.login {
                        login.set(snap.login);
                    }
                    if *prs.peek() != snap.prs {
                        prs.set(snap.prs);
                    }
                    sync.set(SyncState { syncing: false, last_ok: Some(chrono::Utc::now()), error: None });
                }
                Err(e) => sync.with_mut(|s| {
                    s.syncing = false;
                    s.error = Some(format!("{e:#}"));
                }),
            }
            if first {
                // Première référence pour /notifications.
                let _ = gh.notifications_changed().await;
                last_poll = Instant::now();
            }
            last_full = Some(Instant::now());
            force = false;
        }
        let until_full = full_every.saturating_sub(last_full.map_or(Duration::ZERO, |t| t.elapsed()));
        let until_poll = poll_every.saturating_sub(last_poll.elapsed());
        let wait = until_full.min(until_poll).max(Duration::from_secs(1));
        tokio::select! {
            _ = tokio::time::sleep(wait) => {}
            _ = notify.notified() => force = true,
        }
    }
}
