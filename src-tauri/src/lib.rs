//! Vido backend: capture engine, replay buffer, encoders, export and OS
//! integration. The webview frontend only talks to this crate through the
//! commands in [`commands`] and the events in [`events`].

pub mod actions;
pub mod audio;
pub mod av;
pub mod buffer;
pub mod capture;
pub mod clips;
pub mod commands;
pub mod effects;
pub mod encode;
pub mod engine;
pub mod error;
pub mod events;
pub mod export;
pub mod games;
pub mod hotkeys;
pub mod hud;
pub mod library;
pub mod limits;
pub mod logging;
pub mod paths;
pub mod settings;
pub mod sound;
pub mod state;
pub mod theme;
pub mod tray;
pub mod ui;
pub mod update;
pub mod util;
pub mod win;
pub mod work_files;

use std::sync::Arc;

use parking_lot::Mutex;
use tauri::{Manager, RunEvent};
use tauri_plugin_autostart::MacosLauncher;

use crate::audio::wasapi::{DeviceEvent, DeviceWatcher};
use crate::clips::ClipLibrary;
use crate::encode::CapabilityCache;
use crate::engine::Engine;
use crate::export::manager::ExportManager;
use crate::hotkeys::HotkeyManager;
use crate::paths::AppPaths;
use crate::settings::store::SettingsStore;
use crate::state::AppState;

fn fatal(msg: &str) {
    use windows::core::HSTRING;
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
    // SAFETY: simple modal message box.
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(msg),
            &HSTRING::from("Vido"),
            MB_OK | MB_ICONERROR,
        );
    }
}

fn setup(
    app: &mut tauri::App,
    paths: AppPaths,
    store: SettingsStore,
    start_hidden: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let handle = app.handle().clone();
    let settings = store.get();
    let caps = Arc::new(CapabilityCache::new(paths.encoders_file()));

    let engine = Engine::new(
        handle.clone(),
        caps.clone(),
        paths.clone(),
        settings.clone(),
    );
    let clips = ClipLibrary::new(paths.thumbs_dir());
    let exports = ExportManager::new(caps.clone(), actions::export_events(handle.clone()));
    // Thumbnails and audio previews always live here (see `AppPaths::thumbs_dir`).
    let scope = app.asset_protocol_scope();
    for dir in [paths.thumbs_dir(), paths.preview_dir()] {
        if let Err(e) = scope.allow_directory(&dir, true) {
            tracing::warn!("cannot allow {} in the webview: {e}", dir.display());
        }
    }

    let favorites_file = paths.library_file();
    app.manage(AppState {
        paths,
        settings: store,
        engine: engine.clone(),
        clips,
        exports,
        caps: caps.clone(),
        device_watcher: Mutex::new(None),
        favorites: library::Favorites::load(favorites_file),
    });

    // Updates: leftovers of a portable update, an update downloaded last time
    // (installs now, before anything starts), then regular checks.
    {
        let paths = &handle.state::<AppState>().paths;
        if paths.portable {
            update::clean_old_files(&paths.exe_dir);
        }
    }
    update::install_staged(&handle);
    // First start after an update: open the window (not just the tray) and say so.
    let just_updated = update::take_updated_marker(&handle.state::<AppState>().paths.data_dir);
    update::start_checks(&handle);

    // Clips staged for re-encoding when Vido last closed.
    actions::recover_staged(&handle.state::<AppState>());

    tray::create(&handle)?;
    {
        let h2 = handle.clone();
        engine.on_status(move |s| tray::update(&h2, s));
        engine.on_status(hud::set_status);
        engine.on_alert(|title, detail| {
            hud::toast(hud::ToastKind::Error, title, Some(detail.to_owned()));
        });
        let h3 = handle.clone();
        engine.on_recording_finished(move |out| actions::recording_finished(&h3, out));
    }
    effects::apply(&handle, None, &settings);

    // Audio device hot-plug / default changes. The watcher lives on its own MTA
    // thread: the main thread must stay STA (the window library needs OLE there).
    let h2 = handle.clone();
    std::thread::Builder::new()
        .name("vido-devices".into())
        .spawn(move || {
            crate::win::enter_mta();
            let h3 = h2.clone();
            let watcher = DeviceWatcher::start(move |ev: DeviceEvent| {
                // Callbacks arrive on a COM thread that must not block: hand off.
                let h4 = h3.clone();
                std::thread::spawn(move || {
                    if let Some(s) = h4.try_state::<AppState>() {
                        s.engine.on_device_event(&ev);
                    }
                    crate::win::enter_mta();
                    if let Ok(list) = crate::audio::wasapi::list_devices() {
                        events::emit(&h4, events::AUDIO_DEVICES_CHANGED, list);
                    }
                });
            });
            match watcher {
                Ok(w) => {
                    if let Some(s) = h2.try_state::<AppState>() {
                        *s.device_watcher.lock() = Some(w);
                    }
                }
                Err(e) => tracing::warn!("audio device notifications unavailable: {}", e.message),
            }
        })?;

    // Remembers the game in the foreground (clips go into per-game folders) while
    // the buffer runs, and tells the window which game a clip would be filed under.
    {
        let h2 = handle.clone();
        let h3 = handle.clone();
        let shown: Mutex<Option<String>> = Mutex::new(None);
        games::start_sampler(
            &handle.state::<AppState>().paths.games_file(),
            move || {
                h3.try_state::<AppState>()
                    .is_some_and(|s| s.engine.status().state != engine::BufferState::Stopped)
            },
            move || {
                let Some(state) = h2.try_state::<AppState>() else {
                    return;
                };
                let game = actions::game_playing(&state);
                let mut last = shown.lock();
                if *last != game {
                    tracing::info!("game: {}", game.as_deref().unwrap_or("none"));
                    last.clone_from(&game);
                    events::emit(&h2, events::GAME_CHANGED, game);
                }
            },
        );
    }

    clips::watch::start(&handle)?;

    // Light/dark mode, read before the first window so it starts with the right
    // background.
    theme::start_watcher(hud::redraw);

    // Only a start with Windows (`--minimized`, from the autostart entry) stays in
    // the tray, and only with "Start minimized" on: opening Vido yourself (also
    // the installer's "Run Vido" and restarts after updates) shows the window.
    let show_window = just_updated
        || !settings.first_run_completed
        || !(settings.general.start_minimized && start_hidden);
    if show_window {
        ui::show_main(&handle, None);
    }

    std::thread::Builder::new()
        .name("vido-startup".into())
        .spawn(move || {
            let c = caps.get_or_probe(false);
            tracing::info!(
                "encoders: h264={:?} hevc={:?} av1={:?}; GPUs: {:?}",
                c.best_h264,
                c.best_hevc,
                c.best_av1,
                c.gpus
            );
            if settings.starts_buffer_on_launch() {
                if let Err(e) = engine.start() {
                    tracing::warn!("buffer did not start: {}", e.message);
                }
            } else {
                engine.emit_status();
            }
        })?;
    Ok(())
}

pub fn run() {
    // After a portable update: let the previous copy exit first.
    update::wait_for_previous();

    // Tauri's async runtime only routes IPC (slow commands run on the blocking pool),
    // so a couple of workers suffice instead of one per CPU thread.
    if let Ok(rt) = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("vido-async")
        .enable_all()
        .build()
    {
        tauri::async_runtime::set(rt.handle().clone());
        // Lives for the whole process.
        std::mem::forget(rt);
    }
    let paths = match AppPaths::resolve() {
        Ok(p) => p,
        Err(e) => {
            fatal(&format!(
                "Vido could not create its data folders:\n{}",
                e.message
            ));
            return;
        }
    };
    let (store, notes) = SettingsStore::load(paths.settings_file());
    let settings = store.get();
    let _log = logging::init(&paths.log_dir, settings.advanced.log_level);
    tracing::info!(
        "Vido {} starting (portable: {}, FFmpeg {})",
        env!("CARGO_PKG_VERSION"),
        paths.portable,
        av::version()
    );
    for n in &notes {
        tracing::warn!("{n}");
    }
    let start_hidden = std::env::args().any(|a| a == "--minimized");

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            ui::show_main(app, None);
        }))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(hotkeys::on_shortcut)
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .manage(HotkeyManager::default())
        .invoke_handler(commands::handler())
        .setup(move |app| setup(app, paths, store, start_hidden))
        .build(tauri::generate_context!());

    let app = match app {
        Ok(a) => a,
        Err(e) => {
            tracing::error!("failed to start: {e}");
            fatal(&format!("Vido failed to start:\n{e}"));
            return;
        }
    };
    app.run(|app, event| match event {
        // Keep running in the tray when the last window closes.
        RunEvent::ExitRequested { api, code, .. } if code.is_none() => api.prevent_exit(),
        RunEvent::Exit => {
            actions::shutdown(app);
            tracing::info!("Vido exited");
        }
        _ => {}
    });
}
