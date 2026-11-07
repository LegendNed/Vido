//! Windows light/dark app mode, for the parts Vido draws itself (the HUD and the
//! window background before the page paints). Webview windows have no fixed
//! theme: their title bar and `prefers-color-scheme` follow Windows on their own.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

use windows::Foundation::TypedEventHandler;
use windows::UI::ViewManagement::{UIColorType, UISettings};

/// Windows app mode at the last read (dark is the safer default for a capture tool).
static DARK: AtomicBool = AtomicBool::new(true);
/// The settings object whose `ColorValuesChanged` subscription lives for the whole process.
static WATCHER: OnceLock<(UISettings, i64)> = OnceLock::new();
/// Called when the app mode changes.
static ON_CHANGE: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// Whether Windows apps are in dark mode (as of the last read).
pub fn is_dark() -> bool {
    DARK.load(Ordering::Relaxed)
}

/// Reads the app mode and follows changes for the app lifetime. WinRT runs on its
/// own MTA thread (the UI thread is STA); this waits briefly for the first read so
/// windows created right afterwards already get the right background.
pub fn start_watcher(on_change: impl Fn() + Send + Sync + 'static) {
    let _ = ON_CHANGE.set(Box::new(on_change));
    let (tx, rx) = crossbeam_channel::bounded::<()>(1);
    let spawned = std::thread::Builder::new()
        .name("vido-theme".into())
        .spawn(move || {
            crate::win::enter_mta();
            if let Err(e) = watch() {
                tracing::warn!("Windows app mode unavailable: {e}");
            }
            let _ = tx.send(());
        });
    match spawned {
        Ok(_) => {
            let _ = rx.recv_timeout(Duration::from_millis(500));
        }
        Err(e) => tracing::warn!("could not start the app mode watcher: {e}"),
    }
}

fn watch() -> windows::core::Result<()> {
    let ui = UISettings::new()?;
    update(&ui);
    // Fires on a background thread, possibly several times per change.
    let token = ui.ColorValuesChanged(&TypedEventHandler::new(
        move |sender: windows::core::Ref<UISettings>, _| {
            if let Some(ui) = sender.as_ref() {
                update(ui);
            }
            Ok(())
        },
    ))?;
    // The subscription only lives as long as the object: keep both forever.
    let _ = WATCHER.set((ui, token));
    Ok(())
}

/// The app background is black in dark mode and white in light mode.
fn update(ui: &UISettings) {
    if let Ok(bg) = ui.GetColorValue(UIColorType::Background) {
        let sum = u16::from(bg.R) + u16::from(bg.G) + u16::from(bg.B);
        let dark = sum < 384;
        if DARK.swap(dark, Ordering::Relaxed) != dark {
            if let Some(f) = ON_CHANGE.get() {
                f();
            }
        }
    }
}
