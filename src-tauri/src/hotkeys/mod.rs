//! Global hotkeys. Accelerators are parsed/validated here (never trusted from the
//! frontend) and registered through `tauri-plugin-global-shortcut` from Rust only.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState};
use ts_rs::TS;

use crate::settings::HotkeySettings;

pub mod accelerator;
pub use accelerator::{Accelerator, HotkeyAction};

#[derive(Serialize, TS, Clone, Debug)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HotkeyStatus {
    pub action: HotkeyAction,
    pub accelerator: Option<String>,
    pub registered: bool,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Default)]
pub struct HotkeyManager {
    by_id: Mutex<HashMap<u32, HotkeyAction>>,
    status: Mutex<Vec<HotkeyStatus>>,
    suspended: AtomicBool,
}

impl HotkeyManager {
    /// (Re)registers all hotkeys. Individual failures (e.g. a combination already
    /// taken by another app) are reported per action instead of failing everything.
    pub fn apply(&self, app: &AppHandle, cfg: &HotkeySettings) -> Vec<HotkeyStatus> {
        let gs = app.global_shortcut();
        if let Err(e) = gs.unregister_all() {
            tracing::warn!("unregister hotkeys: {e}");
        }
        let mut by_id = HashMap::new();
        let mut status = Vec::new();
        for (action, accel) in cfg.bindings() {
            let mut st = HotkeyStatus {
                action,
                accelerator: accel.map(str::to_string),
                registered: false,
                error: None,
            };
            if let Some(accel) = accel {
                match Accelerator::parse(accel).and_then(|a| to_shortcut(&a)) {
                    Ok(sc) => match gs.register(sc) {
                        Ok(()) => {
                            by_id.insert(sc.id(), action);
                            st.registered = true;
                        }
                        Err(e) => {
                            tracing::warn!("hotkey {accel} for {action:?} not registered: {e}");
                            st.error = Some(
                                "could not register; another application may already use this shortcut"
                                    .into(),
                            );
                        }
                    },
                    Err(e) => st.error = Some(e),
                }
            }
            status.push(st);
        }
        *self.by_id.lock() = by_id;
        *self.status.lock() = status.clone();
        status
    }

    pub fn status(&self) -> Vec<HotkeyStatus> {
        self.status.lock().clone()
    }

    /// While the user records a new shortcut in settings, hotkeys must not fire.
    pub fn set_suspended(&self, suspended: bool) {
        self.suspended.store(suspended, Ordering::SeqCst);
    }

    fn action_for(&self, id: u32) -> Option<HotkeyAction> {
        if self.suspended.load(Ordering::SeqCst) {
            return None;
        }
        self.by_id.lock().get(&id).copied()
    }
}

/// Handler installed on the global-shortcut plugin.
pub fn on_shortcut(app: &AppHandle, shortcut: &Shortcut, event: ShortcutEvent) {
    if event.state != ShortcutState::Pressed {
        return;
    }
    let Some(mgr) = app.try_state::<HotkeyManager>() else {
        return;
    };
    if let Some(action) = mgr.action_for(shortcut.id()) {
        tracing::info!("hotkey: {action:?}");
        crate::actions::on_hotkey(app, action);
    }
}

fn to_shortcut(a: &Accelerator) -> Result<Shortcut, String> {
    a.plugin_form()
        .parse::<Shortcut>()
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_bindings_convert_to_plugin_shortcuts() {
        for (_, accel) in HotkeySettings::default().bindings() {
            let a = Accelerator::parse(accel.unwrap()).unwrap();
            to_shortcut(&a).unwrap();
        }
    }
}
