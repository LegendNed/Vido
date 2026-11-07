//! Filesystem locations. Resolved before Tauri starts (logging and FFmpeg need them early).
//!
//! Installed mode: settings in `%APPDATA%\Vido`, cache/logs in `%LOCALAPPDATA%\Vido`.
//! Portable mode (a file named `portable` next to the exe): everything under `<exe dir>\data`.

use std::path::{Path, PathBuf};

use crate::error::{AppError, AppResult};
use crate::settings::Settings;

pub const APP_DIR_NAME: &str = "Vido";
pub const PORTABLE_MARKER: &str = "portable";

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub portable: bool,
    pub exe_dir: PathBuf,
    /// Settings and other small persistent state.
    pub data_dir: PathBuf,
    /// Default cache root (buffer segments, thumbnails). Can be overridden in settings.
    pub default_cache_dir: PathBuf,
    pub log_dir: PathBuf,
    /// WebView2 user data folder (only overridden in portable mode).
    pub webview_dir: Option<PathBuf>,
    pub default_output_dir: PathBuf,
}

impl AppPaths {
    pub fn resolve() -> AppResult<Self> {
        let exe = std::env::current_exe()?;
        let exe_dir = exe
            .parent()
            .ok_or_else(|| AppError::internal("executable has no parent directory"))?
            .to_path_buf();
        let portable = exe_dir.join(PORTABLE_MARKER).is_file();

        let (data_dir, local_dir) = if portable {
            let d = exe_dir.join("data");
            (d.clone(), d)
        } else {
            let roaming_root = env_dir("APPDATA")?;
            let local_root = env_dir("LOCALAPPDATA")?;
            (
                roaming_root.join(APP_DIR_NAME),
                local_root.join(APP_DIR_NAME),
            )
        };
        let videos = videos_dir();

        let paths = Self {
            portable,
            webview_dir: portable.then(|| local_dir.join("webview")),
            default_cache_dir: local_dir.join("cache"),
            log_dir: local_dir.join("logs"),
            data_dir,
            default_output_dir: videos.join(APP_DIR_NAME),
            exe_dir,
        };
        for dir in [&paths.data_dir, &paths.default_cache_dir, &paths.log_dir] {
            std::fs::create_dir_all(dir)?;
        }
        Ok(paths)
    }

    pub fn settings_file(&self) -> PathBuf {
        self.data_dir.join("settings.json")
    }

    /// Favorite clips.
    pub fn library_file(&self) -> PathBuf {
        self.data_dir.join("library.json")
    }

    /// The last encoder probe and the PC it was made on.
    pub fn encoders_file(&self) -> PathBuf {
        self.data_dir.join("encoders.json")
    }

    /// Names of games seen so far.
    pub fn games_file(&self) -> PathBuf {
        self.data_dir.join("games.json")
    }

    /// The main window's last position and size.
    pub fn window_file(&self) -> PathBuf {
        self.data_dir.join("window.json")
    }

    /// The clips folder: `saving.outputDir`, else `Videos\Vido`.
    pub fn output_dir(&self, s: &Settings) -> PathBuf {
        s.saving
            .output_dir
            .as_ref()
            .map(PathBuf::from)
            .unwrap_or_else(|| self.default_output_dir.clone())
    }

    /// The cache root: `advanced.cacheDir`, else the default cache.
    pub fn cache_dir(&self, s: &Settings) -> PathBuf {
        s.advanced
            .cache_dir
            .as_ref()
            .map(PathBuf::from)
            .unwrap_or_else(|| self.default_cache_dir.clone())
    }

    /// Disk buffer sessions (one folder per epoch).
    pub fn buffer_dir(&self, s: &Settings) -> PathBuf {
        self.cache_dir(s).join("buffer")
    }

    /// Where re-encode-on-save keeps the instant save until the re-encoded clip is
    /// in the clips folder (so only that one shows up there).
    pub fn staging_dir(&self, s: &Settings) -> PathBuf {
        self.cache_dir(s).join("pending")
    }

    /// A downloaded update waiting to be installed.
    pub fn update_dir(&self, s: &Settings) -> PathBuf {
        self.cache_dir(s).join("update")
    }

    /// Clip thumbnails. Always in the default cache: the webview may load files only
    /// from folders allowed at startup, and these are.
    pub fn thumbs_dir(&self) -> PathBuf {
        self.default_cache_dir.join("thumbs")
    }

    /// Per-track audio copies for the editor's live preview (`export::preview`);
    /// in the default cache for the same reason as [`Self::thumbs_dir`].
    pub fn preview_dir(&self) -> PathBuf {
        self.default_cache_dir.join("preview")
    }
}

fn env_dir(var: &str) -> AppResult<PathBuf> {
    std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| AppError::internal(format!("environment variable {var} is not set")))
}

fn videos_dir() -> PathBuf {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Videos, SHGetKnownFolderPath, KF_FLAG_DEFAULT};

    // SAFETY: SHGetKnownFolderPath returns a CoTaskMem-allocated wide string that we free.
    unsafe {
        if let Ok(p) = SHGetKnownFolderPath(&FOLDERID_Videos, KF_FLAG_DEFAULT, None) {
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as *const _));
            if let Some(s) = s {
                return PathBuf::from(s);
            }
        }
    }
    std::env::var_os("USERPROFILE")
        .map(|h| Path::new(&h).join("Videos"))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// True if `child` is inside `parent` (after canonicalization). Used to validate frontend paths.
pub fn is_within(child: &Path, parent: &Path) -> bool {
    match (dunce_canonical(child), dunce_canonical(parent)) {
        (Some(c), Some(p)) => c.starts_with(p),
        _ => false,
    }
}

/// Canonicalizes and strips the `\\?\` verbatim prefix so paths compare and display normally.
pub fn dunce_canonical(p: &Path) -> Option<PathBuf> {
    let c = std::fs::canonicalize(p).ok()?;
    let s = c.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        Some(PathBuf::from(format!(r"\\{rest}")))
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        Some(PathBuf::from(rest))
    } else {
        Some(c)
    }
}
