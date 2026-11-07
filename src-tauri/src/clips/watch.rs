//! Refreshes the clip lists when files in the clips folder are added, removed or
//! renamed outside Vido (Explorer, another app), including in game folders.

#![allow(unsafe_code)]

use std::sync::OnceLock;
use std::time::Duration;

use tauri::{AppHandle, Manager};
use windows::core::HSTRING;
use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::{
    FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification,
    FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME,
};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForMultipleObjects, INFINITE};

use crate::events;
use crate::state::AppState;

/// Auto-reset event signalled when the clips folder setting changes.
struct Wake(HANDLE);
// SAFETY: an event handle may be signalled and waited on from any thread.
unsafe impl Send for Wake {}
unsafe impl Sync for Wake {}

static WAKE: OnceLock<Wake> = OnceLock::new();

/// The watcher's wake-up event (made by [`start`]).
fn wake_event() -> Option<HANDLE> {
    WAKE.get().map(|w| w.0)
}

/// Tells the watcher to follow a new clips folder.
pub fn folder_changed() {
    // SAFETY: the event lives for the whole process.
    if let Some(e) = wake_event() {
        let _ = unsafe { SetEvent(e) };
    }
}

/// Starts the watcher thread (it restarts itself after a panic).
pub fn start(app: &AppHandle) -> std::io::Result<()> {
    if WAKE.get().is_none() {
        // SAFETY: an unnamed auto-reset event, kept for the process lifetime.
        let e = unsafe { CreateEventW(None, false, false, None) }.map_err(std::io::Error::other)?;
        let _ = WAKE.set(Wake(e));
    }
    let app = app.clone();
    std::thread::Builder::new()
        .name("vido-clip-watch".into())
        .spawn(move || loop {
            crate::util::catch_panic("clips folder watch", || watch(&app));
            std::thread::sleep(Duration::from_secs(5));
        })?;
    Ok(())
}

fn watch(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let wake = wake_event().expect("start made the wake-up event");
    loop {
        let dir = state.output_dir();
        // SAFETY: plain Win32 call with an owned string.
        let handle = unsafe {
            FindFirstChangeNotificationW(
                &HSTRING::from(dir.as_os_str()),
                true,
                FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME,
            )
        };
        let Ok(handle) = handle else {
            // Missing folder: it is created on the next save (or a folder change wakes us).
            // SAFETY: waits on our own event with a timeout.
            unsafe { WaitForMultipleObjects(&[wake], false, 5000) };
            continue;
        };
        loop {
            // SAFETY: both handles are valid until closed below.
            let r = unsafe { WaitForMultipleObjects(&[handle, wake], false, INFINITE) };
            if r != WAIT_OBJECT_0 {
                // The folder setting changed (or the wait failed): watch the new folder.
                break;
            }
            // Let a burst of changes (a save, a multi-file delete) settle, then drop
            // the ones recorded meanwhile: one refresh covers them all.
            std::thread::sleep(Duration::from_millis(400));
            let mut ok = true;
            loop {
                // SAFETY: valid notification handle.
                if unsafe { FindNextChangeNotification(handle) }.is_err() {
                    ok = false;
                    break;
                }
                // SAFETY: as above.
                if unsafe { WaitForMultipleObjects(&[handle], false, 0) } != WAIT_OBJECT_0 {
                    break;
                }
            }
            events::emit(app, events::CLIPS_CHANGED, ());
            if !ok {
                break;
            }
        }
        // SAFETY: closes the notification handle opened above.
        unsafe {
            let _ = FindCloseChangeNotification(handle);
        }
    }
}
