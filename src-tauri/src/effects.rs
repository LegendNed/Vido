//! Applies settings to the running app: once at startup (`old` is `None`, so
//! everything applies) and after every change. A setting with a side effect
//! outside the settings file gets it here, in one place for both paths.

use tauri::{AppHandle, Manager};
use tauri_plugin_autostart::ManagerExt;

use crate::events;
use crate::events::Severity;
use crate::hotkeys::HotkeyManager;
use crate::settings::{LogLevel, Settings};
use crate::state::AppState;

pub fn apply(app: &AppHandle, old: Option<&Settings>, new: &Settings) {
    let state = app.state::<AppState>();
    macro_rules! changed {
        ($($field:tt)+) => {
            old.is_none_or(|o| o.$($field)+ != new.$($field)+)
        };
    }

    if changed!(advanced.log_level) {
        crate::logging::set_level(new.advanced.log_level);
        crate::av::init_logging(matches!(
            new.advanced.log_level,
            LogLevel::Debug | LogLevel::Trace
        ));
    }

    if changed!(hotkeys) {
        let statuses = app.state::<HotkeyManager>().apply(app, &new.hotkeys);
        for s in statuses.iter().filter(|s| s.error.is_some()) {
            tracing::warn!("hotkey {:?} ({:?}): {:?}", s.action, s.accelerator, s.error);
        }
    }

    if changed!(general.start_with_windows) {
        let al = app.autolaunch();
        let want = new.general.start_with_windows;
        if al.is_enabled().unwrap_or(!want) != want {
            let r = if want { al.enable() } else { al.disable() };
            if let Err(e) = r {
                problem(
                    app,
                    "Start with Windows could not be changed",
                    e.to_string(),
                    "Check Settings › Apps › Startup in Windows.",
                );
            }
        }
    }

    if changed!(general.hud) {
        crate::hud::configure(&new.general.hud);
    }

    if changed!(saving.output_dir) {
        let dir = state.paths.output_dir(new);
        if let Err(e) = std::fs::create_dir_all(&dir) {
            problem(
                app,
                "The clips folder could not be created",
                format!("{}: {e}", dir.display()),
                "Choose another output folder in Settings › Saving.",
            );
        }
        // The webview may only load clips (players, thumbnails) from allowed folders.
        if let Err(e) = app.asset_protocol_scope().allow_directory(&dir, true) {
            problem(
                app,
                "Clips in this folder can't be played in Vido",
                e.to_string(),
                "Choose another output folder in Settings › Saving.",
            );
        }
        if old.is_some() {
            crate::clips::watch::folder_changed();
            events::emit(app, events::CLIPS_CHANGED, ());
        }
    }

    if old.is_some_and(|o| !o.general.check_updates) && new.general.check_updates {
        crate::update::check_now(app);
    }

    if old.is_some() {
        state.engine.apply_settings(new);
    }
}

/// A setting that could not take effect: logged, and shown in the main window.
fn problem(app: &AppHandle, what: &str, detail: String, hint: &str) {
    events::issue(
        app,
        events::CaptureIssue::new(Severity::Warning, "settings", format!("{what} ({detail})"))
            .hint(hint),
    );
}
