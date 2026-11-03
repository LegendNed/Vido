//! Webview windows: main window (with the editor as a modal) and region picker (the HUD is native, see `hud`).
//! All windows load the same frontend bundle and pick their view by label.

use std::path::Path;

use serde_json::json;
use tauri::window::Color;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};

use crate::capture::DisplayInfo;
use crate::events::{self, EditorOpen, Navigate};
use crate::settings::Settings;
use crate::state::AppState;

pub const MAIN: &str = "main";
pub const REGION: &str = "region";

/// Window backgrounds matching the shadcn theme's `--background` (dark / light), so
/// there is no flash before the page paints.
const BG_DARK: Color = Color(0x0a, 0x0a, 0x0a, 0xff);
const BG_LIGHT: Color = Color(0xff, 0xff, 0xff, 0xff);

/// Every window gets `window.__VIDO_INIT__ = { ...init }`.
///
/// No window has a fixed theme: the title bar and the webview's
/// `prefers-color-scheme` follow the Windows app mode, live. (The webview color
/// scheme is per profile, so a fixed theme on one window would leak into all.)
fn builder<'a>(
    app: &'a AppHandle,
    label: &'a str,
    init: serde_json::Value,
) -> WebviewWindowBuilder<'a, tauri::Wry, AppHandle> {
    let script = format!("window.__VIDO_INIT__ = {init};");
    let mut b = WebviewWindowBuilder::new(app, label, WebviewUrl::App("index.html".into()))
        .initialization_script(&script);
    if label == MAIN {
        b = b.background_color(if crate::theme::is_dark() {
            BG_DARK
        } else {
            BG_LIGHT
        });
    }
    if let Some(state) = app.try_state::<AppState>() {
        if let Some(dir) = &state.paths.webview_dir {
            b = b.data_directory(dir.clone());
        }
    }
    b
}

fn focus(w: &WebviewWindow) {
    let _ = w.show();
    let _ = w.unminimize();
    let _ = w.set_focus();
}

pub fn show_main(app: &AppHandle, page: Option<&str>) {
    if let Some(w) = app.get_webview_window(MAIN) {
        focus(&w);
    } else {
        build_main(app, json!({ "page": page }));
        return;
    }
    if let Some(p) = page {
        let _ = app.emit_to(
            MAIN,
            events::NAVIGATE,
            Navigate {
                page: p.to_string(),
            },
        );
    }
}

/// Creates the main window; `init` reaches the page as `window.__VIDO_INIT__`.
/// It opens where it was last closed (see [`WindowPlacement`]).
fn build_main(app: &AppHandle, init: serde_json::Value) {
    let saved = WindowPlacement::load(app).filter(|p| p.on_a_monitor(app));
    let mut b = builder(app, MAIN, init)
        .title("Vido")
        // The page draws its own title bar (drag area and caption buttons).
        .decorations(false)
        .inner_size(1040.0, 700.0)
        .min_inner_size(860.0, 560.0)
        .visible(false);
    if saved.is_none() {
        b = b.center();
    }
    let w = match b.build() {
        Ok(w) => w,
        Err(e) => {
            tracing::error!("could not open main window: {e}");
            return;
        }
    };
    if let Some(p) = &saved {
        // The saved size is the outer one; `set_size` takes the inner size.
        let frame = match (w.outer_size(), w.inner_size()) {
            (Ok(o), Ok(i)) => (
                o.width.saturating_sub(i.width),
                o.height.saturating_sub(i.height),
            ),
            _ => (0, 0),
        };
        let _ = w.set_size(PhysicalSize::new(
            p.width.saturating_sub(frame.0),
            p.height.saturating_sub(frame.1),
        ));
        let _ = w.set_position(PhysicalPosition::new(p.x, p.y));
        if p.maximized {
            let _ = w.maximize();
        }
    }
    let _ = w.show();
    let _ = w.set_focus();

    let app2 = app.clone();
    let w2 = w.clone();
    w.on_window_event(move |e| match e {
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => WindowPlacement::remember(&w2),
        WindowEvent::CloseRequested { api, .. } => {
            WindowPlacement::remember(&w2);
            WindowPlacement::save(&app2);
            let to_tray = app2
                .try_state::<AppState>()
                .is_none_or(|s| s.settings.get().general.close_to_tray);
            api.prevent_close();
            if to_tray {
                let _ = w2.hide();
                unload_later(&w2);
            } else {
                crate::actions::quit(&app2);
            }
        }
        _ => {}
    });
}

/// The main window's last normal (not minimized or fullscreen) outer bounds, in
/// physical pixels, kept in `window.json` next to the settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct WindowPlacement {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    maximized: bool,
}

/// The latest placement, written to disk when the window closes or Vido quits.
static PLACEMENT: parking_lot::Mutex<Option<WindowPlacement>> = parking_lot::Mutex::new(None);

impl WindowPlacement {
    fn file(app: &AppHandle) -> Option<std::path::PathBuf> {
        Some(
            app.try_state::<AppState>()?
                .paths
                .data_dir
                .join("window.json"),
        )
    }

    fn load(app: &AppHandle) -> Option<Self> {
        let p: Self = serde_json::from_slice(&std::fs::read(Self::file(app)?).ok()?).ok()?;
        (p.width >= 200 && p.height >= 200).then_some(p)
    }

    /// Notes the window's bounds; minimized and fullscreen ones are skipped, and a
    /// maximized window keeps its restored size so un-maximizing still works.
    fn remember(w: &WebviewWindow) {
        if w.is_minimized().unwrap_or(true) || w.is_fullscreen().unwrap_or(true) {
            return;
        }
        let maximized = w.is_maximized().unwrap_or(false);
        let mut last = PLACEMENT.lock();
        if maximized {
            if let Some(p) = last.as_mut() {
                p.maximized = true;
                return;
            }
        }
        let (Ok(pos), Ok(size)) = (w.outer_position(), w.outer_size()) else {
            return;
        };
        *last = Some(Self {
            x: pos.x,
            y: pos.y,
            width: size.width,
            height: size.height,
            maximized,
        });
    }

    /// Writes the last placement (on close and on quit).
    pub(crate) fn save(app: &AppHandle) {
        let (Some(p), Some(file)) = (*PLACEMENT.lock(), Self::file(app)) else {
            return;
        };
        if let Ok(json) = serde_json::to_vec(&p) {
            let _ = std::fs::write(file, json);
        }
    }

    /// Whether at least a grabbable part of the window (its top 100×40 px)
    /// lands on a connected monitor; otherwise it opens centred.
    fn on_a_monitor(&self, app: &AppHandle) -> bool {
        let Ok(monitors) = app.available_monitors() else {
            return false;
        };
        monitors.iter().any(|m| {
            let (mp, ms) = (m.position(), m.size());
            let right = mp.x + ms.width as i32;
            let bottom = mp.y + ms.height as i32;
            self.x + 100 > mp.x
                && self.x < right - 100
                && self.y >= mp.y - 10
                && self.y + 40 < bottom
        })
    }
}

/// Saves the main window's placement before Vido exits.
pub fn save_window_placement(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(MAIN) {
        WindowPlacement::remember(&w);
    }
    WindowPlacement::save(app);
}

/// Closing to the tray frees the window's webview (~240 MB of WebView2 processes,
/// which exit once no window uses them); `show_main` rebuilds it on demand. The
/// delay lets the page finish a pending settings save, and a window shown again
/// in the meantime is kept.
fn unload_later(w: &WebviewWindow) {
    let w = w.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(1500));
        if !w.is_visible().unwrap_or(true) {
            let _ = w.destroy();
        }
    });
}

/// The editor is a modal in the main window (over Clips): shows the window and
/// opens the clip there.
pub fn open_editor(app: &AppHandle, path: &Path) {
    let p = path.to_string_lossy().into_owned();
    if let Some(w) = app.get_webview_window(MAIN) {
        focus(&w);
        let _ = app.emit_to(MAIN, events::EDITOR_OPEN, EditorOpen { path: p });
    } else {
        build_main(app, json!({ "page": "clips", "clip": p }));
    }
}

#[cfg(windows)]
fn exclude_from_capture(w: &WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE,
    };
    if let Ok(h) = w.hwnd() {
        // SAFETY: valid top-level window handle owned by this process.
        unsafe {
            let _ = SetWindowDisplayAffinity(HWND(h.0 as *mut _), WDA_EXCLUDEFROMCAPTURE);
        }
    }
}

/// Shows/hides/repositions the HUD according to settings (drawn natively, see `hud`).
pub fn sync_hud(_app: &AppHandle, s: &Settings) {
    let h = &s.general.hud;
    #[cfg(windows)]
    crate::hud::configure(h.overlay, h.clip_popup, h.position, h.size);
    #[cfg(not(windows))]
    let _ = h;
}

/// Full-screen transparent overlay on one display for dragging a capture region.
pub fn open_region_picker(app: &AppHandle, display: &DisplayInfo) {
    if let Some(w) = app.get_webview_window(REGION) {
        let _ = w.close();
    }
    let built = builder(app, REGION, json!({ "display": display }))
        .title("Select capture region")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .visible(false)
        .build();
    match built {
        Ok(w) => {
            let _ = w.set_position(PhysicalPosition::new(display.x, display.y));
            let _ = w.set_size(PhysicalSize::new(display.width, display.height));
            #[cfg(windows)]
            exclude_from_capture(&w);
            focus(&w);
        }
        Err(e) => tracing::error!("could not open region picker: {e}"),
    }
}

pub fn close_region_picker(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(REGION) {
        let _ = w.close();
    }
}
