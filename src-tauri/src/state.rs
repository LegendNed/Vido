use std::path::PathBuf;
use std::sync::Arc;

use parking_lot::Mutex;

use crate::audio::wasapi::DeviceWatcher;
use crate::clips::ClipLibrary;
use crate::encode::CapabilityCache;
use crate::engine::Engine;
use crate::export::manager::ExportManager;
use crate::paths::AppPaths;
use crate::settings::store::SettingsStore;

pub struct AppState {
    pub paths: AppPaths,
    pub settings: SettingsStore,
    pub engine: Engine,
    pub clips: ClipLibrary,
    pub exports: ExportManager,
    pub caps: Arc<CapabilityCache>,
    pub device_watcher: Mutex<Option<DeviceWatcher>>,
    pub favorites: crate::library::Favorites,
}

impl AppState {
    pub fn output_dir(&self) -> PathBuf {
        self.paths.output_dir(&self.settings.get())
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.paths.cache_dir(&self.settings.get())
    }
}
