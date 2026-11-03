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
pub mod encode;
pub mod engine;
pub mod error;
pub mod events;
pub mod export;
pub mod games;
pub mod hotkeys;
#[cfg(windows)]
pub mod hud;
pub mod library;
pub mod logging;
pub mod paths;
pub mod settings;
pub mod sound;
pub mod state;
#[cfg(windows)]
pub mod theme;
pub mod tray;
pub mod ui;
pub mod update;
pub mod util;
#[cfg(windows)]
pub mod win;

use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use tauri::{Manager, RunEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};

use crate::audio::wasapi::{DeviceEvent, DeviceWatcher};
use crate::clips::ClipLibrary;
use crate::encode::CapabilityCache;
use crate::engine::Engine;
use crate::events::ToastKind;
use crate::export::manager::{ExportEvent, ExportManager};
use crate::hotkeys::HotkeyManager;
use crate::paths::AppPaths;
use crate::settings::store::SettingsStore;
use crate::settings::LogLevel;
use crate::state::AppState;

#[cfg(windows)]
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

#[cfg(not(windows))]
fn fatal(msg: &str) {
    eprintln!("{msg}");
}

fn export_events(app: tauri::AppHandle) -> crate::export::manager::EventSink {
    Arc::new(move |ev| match ev {
        ExportEvent::Progress(p) => events::emit(&app, events::EXPORT_PROGRESS, p),
        ExportEvent::Completed { result: r, toast } => {
            if toast {
                events::toast(&app, ToastKind::Saved, "Export finished");
            }
            if let Some(state) = app.try_state::<AppState>() {
                state.clips.invalidate(std::path::Path::new(&r.output_path));
            }
            events::emit(&app, events::EXPORT_COMPLETED, r);
            events::emit(&app, events::CLIPS_CHANGED, ());
        }
        ExportEvent::Failed(f) => {
            events::emit(&app, events::EXPORT_FAILED, f);
            // A failed "Save & override" may already have recycled the original.
            events::emit(&app, events::CLIPS_CHANGED, ());
        }
    })
}

/// Refreshes the clip lists when files in the clips folder are added, removed or
/// renamed (Explorer, another app). Rechecks the folder setting every few seconds
/// so a new folder is picked up.
#[cfg(windows)]
fn watch_output_dir(app: &tauri::AppHandle) {
    use std::time::Duration;
    use windows::core::HSTRING;
    use windows::Win32::Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows::Win32::Storage::FileSystem::{
        FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification,
        FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME,
    };
    use windows::Win32::System::Threading::WaitForSingleObject;

    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    loop {
        let dir = state.output_dir();
        let handle = unsafe {
            FindFirstChangeNotificationW(
                &HSTRING::from(dir.as_os_str()),
                // Game folders too.
                true,
                FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME,
            )
        };
        let Ok(handle) = handle else {
            // Missing folder: it is created on the next save.
            std::thread::sleep(Duration::from_secs(5));
            continue;
        };
        while state.output_dir() == dir {
            let r = unsafe { WaitForSingleObject(handle, 3000) };
            if r == WAIT_TIMEOUT {
                continue;
            }
            if r != WAIT_OBJECT_0 {
                break;
            }
            // Let a burst of changes (a save, a multi-file delete) settle, then
            // drop the ones recorded meanwhile: one refresh covers them all.
            std::thread::sleep(Duration::from_millis(400));
            let mut ok = true;
            loop {
                if unsafe { FindNextChangeNotification(handle) }.is_err() {
                    ok = false;
                    break;
                }
                if unsafe { WaitForSingleObject(handle, 0) } != WAIT_OBJECT_0 {
                    break;
                }
            }
            events::emit(app, events::CLIPS_CHANGED, ());
            if !ok {
                break;
            }
        }
        unsafe {
            let _ = FindCloseChangeNotification(handle);
        }
    }
}

/// "Only buffer while a game runs": starts the buffer when a game runs and stops
/// it a minute after the game closes, whoever started it. Stopping it by hand
/// while a game runs keeps it stopped until that game closes.
#[derive(Default)]
struct GameBuffer {
    /// When the game was last seen running.
    last_seen: Option<Instant>,
    /// When the option was found on (a buffer already running then gets a minute too).
    since: Option<Instant>,
    /// The buffer was running at the last tick.
    was_running: bool,
    /// Stopped by hand during this game: not restarted until it closes.
    held: bool,
}

#[derive(Debug, PartialEq)]
enum BufferAction {
    Start,
    Stop,
}

impl GameBuffer {
    /// How long the buffer keeps running after the game closes (to save the end).
    const LINGER: Duration = Duration::from_secs(60);

    fn tick(&mut self, state: &AppState) {
        use crate::engine::BufferState;
        let s = state.settings.get();
        if !s.capture.buffer_only_in_games || !s.first_run_completed {
            *self = Self::default();
            return;
        }
        let stopped = state.engine.status().state == BufferState::Stopped;
        let action = self.decide(
            Instant::now(),
            games::game_running(),
            stopped,
            state.engine.is_recording(),
        );
        match action {
            // Low on space: the engine shows why; try again on the next tick.
            Some(BufferAction::Start) if state.engine.low_disk().is_some() => {
                self.was_running = false;
            }
            Some(BufferAction::Start) => match state.engine.start() {
                Ok(_) => tracing::info!("game running: buffer started"),
                Err(e) => {
                    tracing::warn!("buffer did not start: {}", e.message);
                    // Not a stop by hand.
                    self.was_running = false;
                }
            },
            Some(BufferAction::Stop) => {
                tracing::info!("no game for a minute: buffer stopped");
                state.engine.stop();
            }
            None => {}
        }
    }

    fn decide(
        &mut self,
        now: Instant,
        game: bool,
        stopped: bool,
        recording: bool,
    ) -> Option<BufferAction> {
        let since = *self.since.get_or_insert(now);
        let stopped_by_hand = self.was_running && stopped;
        self.was_running = !stopped;
        if game {
            self.last_seen = Some(now);
            if stopped_by_hand {
                self.held = true;
            }
            if stopped && !self.held {
                self.was_running = true;
                return Some(BufferAction::Start);
            }
            return None;
        }
        self.held = false;
        let idle_from = self.last_seen.map_or(since, |t| t.max(since));
        if !stopped && !recording && now.duration_since(idle_from) >= Self::LINGER {
            self.was_running = false;
            return Some(BufferAction::Stop);
        }
        None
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
    let caps = Arc::new(CapabilityCache::new(paths.data_dir.join("encoders.json")));

    let engine = Engine::new(
        handle.clone(),
        caps.clone(),
        paths.clone(),
        settings.clone(),
    );
    let clips = ClipLibrary::new(state::thumbs_dir(&paths));
    let exports = ExportManager::new(caps.clone(), export_events(handle.clone()));
    let output_dir = Engine::output_dir(&settings, &paths);
    let _ = std::fs::create_dir_all(&output_dir);
    let scope = app.asset_protocol_scope();
    let _ = scope.allow_directory(&output_dir, true);
    let _ = scope.allow_directory(state::thumbs_dir(&paths), true);
    let _ = scope.allow_directory(state::preview_dir(&paths), true);

    let favorites_file = paths.data_dir.join("library.json");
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

    for s in handle
        .state::<HotkeyManager>()
        .apply(&handle, &settings.hotkeys)
    {
        if let Some(e) = s.error {
            tracing::warn!("hotkey {:?} ({:?}): {e}", s.action, s.accelerator);
        }
    }

    // Keep the autostart entry in sync with the setting.
    let al = handle.autolaunch();
    if al.is_enabled().unwrap_or(false) != settings.general.start_with_windows {
        let _ = if settings.general.start_with_windows {
            al.enable()
        } else {
            al.disable()
        };
    }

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

    // Remembers the game in the foreground (clips go into per-game folders).
    {
        let h2 = handle.clone();
        let h3 = handle.clone();
        let shown: Mutex<Option<String>> = Mutex::new(None);
        let active = move || {
            h3.try_state::<AppState>().is_some_and(|s| {
                s.settings.get().capture.buffer_only_in_games
                    || s.engine.status().state != crate::engine::BufferState::Stopped
            })
        };
        let auto = Mutex::new(GameBuffer::default());
        games::start_sampler(
            &handle.state::<AppState>().paths.data_dir,
            active,
            move || {
                let Some(state) = h2.try_state::<AppState>() else {
                    return;
                };
                if let Some(why) = state.engine.check_disk() {
                    events::toast(&h2, ToastKind::Error, format!("Buffer stopped: {why}"));
                }
                auto.lock().tick(&state);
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

    // Files added, deleted or renamed in the clips folder outside Vido.
    #[cfg(windows)]
    {
        let h2 = handle.clone();
        std::thread::Builder::new()
            .name("vido-clip-watch".into())
            .spawn(move || loop {
                crate::util::catch_panic("clips folder watch", || watch_output_dir(&h2));
                std::thread::sleep(std::time::Duration::from_secs(5));
            })?;
    }

    // Accent color + light/dark mode, read before the first window so it starts
    // with the right colors.
    theme::start_watcher(&handle);

    // Only a start with Windows (`--minimized`, from the autostart entry) stays in
    // the tray, and only with "Start minimized" on: opening Vido yourself (also
    // the installer's "Run Vido" and restarts after updates) shows the window.
    let show_window = just_updated
        || !settings.first_run_completed
        || !(settings.general.start_minimized && start_hidden);
    if show_window {
        ui::show_main(&handle, None);
    }
    ui::sync_hud(&handle, &settings);

    // Probe encoders off the UI thread, then start buffering.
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
            // With "only while a game runs", the game watcher starts it instead.
            let at_launch =
                settings.general.start_buffer_on_launch && !settings.capture.buffer_only_in_games;
            if settings.first_run_completed && at_launch {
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
    av::init_logging(matches!(
        settings.advanced.log_level,
        LogLevel::Debug | LogLevel::Trace
    ));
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
        .invoke_handler(tauri::generate_handler![
            commands::get_app_info,
            update::take_update_notice,
            commands::get_accent_colors,
            commands::get_settings,
            commands::get_default_settings,
            commands::update_settings,
            commands::reset_settings,
            commands::complete_first_run,
            commands::list_displays,
            commands::list_windows,
            commands::list_audio_devices,
            commands::get_encoder_capabilities,
            commands::start_buffer,
            commands::stop_buffer,
            commands::pause_buffer,
            commands::resume_buffer,
            commands::get_buffer_status,
            commands::save_clip,
            commands::toggle_recording,
            commands::set_meters_enabled,
            commands::list_clips,
            commands::get_clip_details,
            commands::delete_clip,
            commands::reveal_clip,
            commands::open_clip_external,
            commands::copy_clip,
            commands::get_waveform,
            commands::recommend_quality,
            commands::prepare_audio_preview,
            commands::take_screenshot,
            commands::estimate_export,
            commands::export_clip,
            commands::cancel_export,
            commands::save_edit,
            commands::open_editor,
            commands::show_main_window,
            commands::pick_folder,
            commands::get_current_game,
            commands::set_favorite,
            commands::rename_clip,
            commands::export_audio_tracks,
            commands::get_disk_space,
            commands::drag_clip,
            commands::check_for_updates,
            commands::get_pending_update,
            commands::install_update,
            commands::open_release_page,
            commands::pick_sound_file,
            commands::preview_save_sound,
            commands::pick_export_path,
            commands::open_folder,
            commands::get_hotkey_status,
            commands::set_hotkeys_suspended,
            commands::preview_hud,
            commands::open_region_picker,
            commands::close_region_picker,
            commands::set_capture_region,
        ])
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
            if let Some(s) = app.try_state::<AppState>() {
                s.exports.cancel_all();
                s.engine.shutdown();
            }
            tracing::info!("Vido exited");
        }
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const TICK: Duration = Duration::from_secs(3);

    #[test]
    fn game_buffer_stops_a_buffer_it_did_not_start() {
        let mut g = GameBuffer::default();
        let t0 = Instant::now();
        // Option turned on while buffering on the desktop: a minute's grace, then stop.
        assert_eq!(g.decide(t0, false, false, false), None);
        assert_eq!(g.decide(t0 + TICK, false, false, false), None);
        assert_eq!(
            g.decide(t0 + GameBuffer::LINGER, false, false, false),
            Some(BufferAction::Stop)
        );
        // A game starts: buffer on; it closes: off a minute later, not while recording.
        let t1 = t0 + Duration::from_secs(120);
        assert_eq!(g.decide(t1, true, true, false), Some(BufferAction::Start));
        assert_eq!(g.decide(t1 + TICK, true, false, false), None);
        let closed = t1 + 2 * TICK;
        assert_eq!(g.decide(closed, false, false, false), None);
        assert_eq!(
            g.decide(closed + GameBuffer::LINGER, false, false, true),
            None
        );
        assert_eq!(
            g.decide(closed + GameBuffer::LINGER + TICK, false, false, false),
            Some(BufferAction::Stop)
        );
    }

    #[test]
    fn game_buffer_respects_a_manual_stop_until_the_game_closes() {
        let mut g = GameBuffer::default();
        let t0 = Instant::now();
        assert_eq!(g.decide(t0, true, true, false), Some(BufferAction::Start));
        assert_eq!(g.decide(t0 + TICK, true, false, false), None);
        // Stopped by hand while playing: stays stopped.
        assert_eq!(g.decide(t0 + 2 * TICK, true, true, false), None);
        assert_eq!(g.decide(t0 + 3 * TICK, true, true, false), None);
        // The game closes, the next one starts the buffer again.
        assert_eq!(g.decide(t0 + 4 * TICK, false, true, false), None);
        assert_eq!(
            g.decide(t0 + 5 * TICK, true, true, false),
            Some(BufferAction::Start)
        );
    }
}
