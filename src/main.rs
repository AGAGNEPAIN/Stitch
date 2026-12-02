// Sur macOS/Windows en release : pas de console attachée.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod checkout;
mod config;
mod github;
mod model;
mod notify;
mod ui;
mod update;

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
        .with_title("Stitch")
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
    // La config est un signal : les réglages modifiés dans l'app s'appliquent sans redémarrer.
    let loaded = use_hook(Config::load);
    let config = use_signal(|| loaded.clone().unwrap_or_default());
    let config_error = use_signal(|| loaded.clone().err());

    let prs = use_signal(Vec::<Pr>::new);
    let login = use_signal(String::new);
    let api = use_signal(|| None::<Api>);
    let sync = use_signal(SyncState::default);
    let notify = use_hook(|| Arc::new(Notify::new()));
    let update = use_signal(|| None::<update::Release>);

    // Vérification des mises à jour : au lancement, puis au plus une fois par jour.
    use_future(move || update_loop(config, update));

    // Boucle de synchro : poll des notifications + rechargement complet périodique.
    use_future({
        let notify = notify.clone();
        move || sync_loop(config, Shared { prs, login, api, sync }, notify.clone())
    });

    // Icône dans la barre de menus, avec le nombre de PR à traiter à côté.
    let tray = use_hook(|| {
        let menu = Menu::new();
        let open = MenuItem::with_id("open", "Ouvrir le dashboard", true, None);
        let refresh = MenuItem::with_id("refresh", "Rafraîchir", true, None);
        let _ = menu.append_items(&[&open, &refresh, &PredefinedMenuItem::separator(), &PredefinedMenuItem::quit(Some("Quitter"))]);
        let mut builder = TrayIconBuilder::new().with_menu(Box::new(menu)).with_menu_on_left_click(false).with_tooltip("Stitch");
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
        ui::Dashboard { prs, login, api, sync, config, config_error, update, on_refresh }
    }
}

/// Signaux alimentés par la boucle de synchro.
#[derive(Clone, Copy)]
struct Shared {
    prs: Signal<Vec<Pr>>,
    login: Signal<String>,
    api: Signal<Option<Api>>,
    sync: Signal<SyncState>,
}

async fn update_loop(config: Signal<Config>, mut update: Signal<Option<update::Release>>) {
    // Le mode démo ne fait aucune requête réseau.
    if std::env::var_os("STITCH_DEMO").is_some() {
        return;
    }
    const EVERY: Duration = Duration::from_secs(24 * 3600);
    let mut last_check: Option<Instant> = None;
    loop {
        if !config.peek().check_updates {
            if update.peek().is_some() {
                update.set(None);
            }
            // Réglage désactivé : la prochaine vérification aura lieu dès sa réactivation.
            last_check = None;
        } else if last_check.is_none_or(|t| t.elapsed() >= EVERY) {
            // Un échec (hors ligne, quota…) n'est pas affiché : on réessaiera au prochain tour.
            // Même jeton que la synchro (config, variables d'env, `gh auth token`), résolu hors du thread async.
            let cfg = config.peek().clone();
            let token = tokio::task::spawn_blocking(move || github::resolve_token(&cfg).ok()).await.ok().flatten();
            if let Ok(found) = update::check(token.as_deref()).await {
                if *update.peek() != found {
                    update.set(found);
                }
                last_check = Some(Instant::now());
            }
        }
        tokio::time::sleep(Duration::from_secs(600)).await;
    }
}

async fn sync_loop(config: Signal<Config>, shared: Shared, notify: Arc<Notify>) {
    let Shared { mut prs, mut login, mut api, mut sync } = shared;

    if std::env::var_os("STITCH_DEMO").is_some() {
        api.set(Some(Api::demo()));
        let snap = github::demo_snapshot();
        login.set(snap.login);
        prs.set(snap.prs);
        return sync.set(SyncState { last_ok: Some(chrono::Utc::now()), ..Default::default() });
    }

    // Client GitHub, avec le réglage de jeton qui a servi à le créer (recréé si ce réglage change).
    let mut client: Option<(Option<String>, GitHub)> = None;
    let mut poll_every = Duration::from_secs(60);
    let mut last_full: Option<Instant> = None;
    let mut last_poll = Instant::now();
    let mut force = true;

    loop {
        let cfg = config.peek().clone();
        let full_every = Duration::from_secs(cfg.full_refresh_secs.max(10));

        if client.as_ref().is_none_or(|(token, _)| *token != cfg.token) {
            match github::resolve_token(&cfg).and_then(GitHub::new) {
                Ok(gh) => {
                    api.set(Some(gh.api.clone()));
                    client = Some((cfg.token.clone(), gh));
                    last_full = None;
                    force = true;
                }
                Err(e) => {
                    client = None;
                    sync.set(SyncState { error: Some(e.to_string()), ..Default::default() });
                    // Nouvel essai après un enregistrement des réglages, ou dans une minute.
                    tokio::select! {
                        _ = tokio::time::sleep(Duration::from_secs(60)) => {}
                        _ = notify.notified() => {}
                    }
                    continue;
                }
            }
        }
        let Some((_, gh)) = client.as_mut() else { continue };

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
                    if !first && cfg.notifications {
                        let notices = notify::diff(&prs.peek(), &snap.prs);
                        if notices.len() > 4 {
                            // Après une longue veille, un résumé plutôt qu'une rafale.
                            notify::send(notify::Notice {
                                title: "Stitch",
                                subtitle: format!("{} changements sur tes PR", notices.len()),
                                body: notices.iter().map(|n| n.title).collect::<Vec<_>>().join(", "),
                                url: "https://github.com/pulls".into(),
                            });
                        } else {
                            notices.into_iter().for_each(notify::send);
                        }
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
