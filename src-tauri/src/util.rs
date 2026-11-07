//! Filename templates and path helpers.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Local};

const RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Makes a string safe as a single Windows path component. Characters that are
/// invalid in file names *or* awkward in shell commands are replaced with `_`.
pub fn sanitize_component(s: &str, max_chars: usize) -> String {
    let mut out: String = s
        .chars()
        .map(|c| {
            if c.is_control()
                || matches!(
                    c,
                    '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '%' | '&' | '^' | '!'
                )
            {
                '_'
            } else {
                c
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    out = out.chars().take(max_chars).collect();
    let trimmed = out.trim_matches(|c: char| c == '.' || c == ' ').to_string();
    let upper = trimmed.to_ascii_uppercase();
    let stem = upper.split('.').next().unwrap_or("");
    if trimmed.is_empty() {
        "clip".into()
    } else if RESERVED.contains(&stem) {
        format!("_{trimmed}")
    } else {
        trimmed
    }
}

/// Renders a validated filename template (without extension).
/// `{game}` is the detected game, or "Clip" when there is none.
pub fn render_filename(
    template: &str,
    now: DateTime<Local>,
    source: &str,
    game: Option<&str>,
    duration_s: u32,
) -> String {
    let name = template
        .replace("{date}", &now.format("%Y-%m-%d").to_string())
        .replace("{game}", &sanitize_component(game.unwrap_or("Clip"), 60))
        .replace("{time}", &now.format("%H-%M-%S").to_string())
        .replace("{source}", &sanitize_component(source, 40))
        .replace("{duration}", &format!("{duration_s}s"));
    sanitize_component(&name, 150)
}

/// Runs `f`, logging a panic instead of passing it on. For long-lived background
/// loops (overlay, game detection, update checks, folder watching): one bad
/// iteration must not end the feature for the rest of the session, and a panic
/// must never unwind out of a Windows callback (that aborts the process).
pub fn catch_panic<R>(what: &str, f: impl FnOnce() -> R) -> Option<R> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(r) => Some(r),
        Err(e) => {
            let msg = e
                .downcast_ref::<&str>()
                .map(|s| (*s).to_owned())
                .or_else(|| e.downcast_ref::<String>().cloned())
                .unwrap_or_default();
            tracing::error!("{what} panicked: {msg}");
            None
        }
    }
}

/// Reads the JSON file at `path`: `Ok(None)` when there is none. A file that
/// does not parse is first copied to `<name>.corrupt-<time>`, so starting over
/// never loses it; the error says where it went.
pub fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<Option<T>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("could not read {} ({e})", path.display())),
    };
    serde_json::from_str(&text).map(Some).map_err(|e| {
        let mut backup = path.as_os_str().to_owned();
        backup.push(format!(".corrupt-{}", Local::now().format("%Y%m%d-%H%M%S")));
        let backup = PathBuf::from(backup);
        let _ = std::fs::copy(path, &backup);
        format!(
            "{} was invalid ({e}); kept as {}",
            path.display(),
            backup.display()
        )
    })
}

/// Writes `value` as JSON to `path` through a temp file and a rename, so a
/// crash never leaves a truncated file.
pub fn write_json<T: serde::Serialize + ?Sized>(path: &Path, value: &T) -> std::io::Result<()> {
    use std::io::Write;
    let bytes = serde_json::to_vec_pretty(value).map_err(std::io::Error::other)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(&bytes)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path)
}

/// The file name of `p` without its extension (`clip` when it has none).
pub fn file_stem(p: &Path) -> String {
    p.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "clip".into())
}

/// `p` as a key that Windows' case-insensitive, either-slash paths agree on.
pub fn path_key(p: &Path) -> String {
    p.to_string_lossy().replace('/', "\\").to_lowercase()
}

/// `dir/stem.ext`, or `dir/stem (2).ext`, `(3)`, ... if taken.
pub fn unique_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    for i in 2..10_000 {
        let p = dir.join(format!("{stem} ({i}).{ext}"));
        if !p.exists() {
            return p;
        }
    }
    dir.join(format!("{stem}-{}.{ext}", uuid::Uuid::new_v4().simple()))
}

pub const MEDIA_EXTENSIONS: [&str; 4] = ["mp4", "mkv", "webm", "mov"];

/// Whether `path` itself is a link (an NTFS junction, symbolic link or mount
/// point) rather than a real file or folder. Vido doesn't follow these inside its
/// own folders: in a folder another Windows account can write, one could point
/// Vido's deletes, moves or writes somewhere else.
pub fn is_link(path: &Path) -> bool {
    let Ok(m) = std::fs::symlink_metadata(path) else {
        return false;
    };
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

pub fn is_media_file(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| MEDIA_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// Seconds → `m:ss` / `h:mm:ss` (for messages).
pub fn fmt_duration(secs: f64) -> String {
    let s = secs.max(0.0).round() as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn junctions_count_as_links() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real");
        let junction = dir.path().join("junction");
        std::fs::create_dir(&real).unwrap();
        // Junctions need no privilege (unlike symbolic links).
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&junction)
            .arg(&real)
            .output()
            .unwrap();
        assert!(
            made.status.success(),
            "{}",
            String::from_utf8_lossy(&made.stderr)
        );
        assert!(!is_link(&real));
        assert!(is_link(&junction));
        // Followed by is_dir, which is why Vido checks explicitly.
        assert!(junction.is_dir());
        assert!(!is_link(&dir.path().join("missing")));
    }

    #[test]
    fn renders_every_configured_token() {
        // Settings accept every token in limits.json; each must become text.
        let now = Local.with_ymd_and_hms(2026, 10, 18, 14, 32, 5).unwrap();
        for t in &crate::limits::limits().saving.filename_tokens {
            let name = render_filename(&format!("a{{{t}}}b"), now, "Display 1", Some("Game"), 30);
            assert!(!name.contains('{'), "{{{t}}} is not rendered: {name}");
        }
    }

    #[test]
    fn renders_default_template() {
        let now = Local.with_ymd_and_hms(2026, 10, 18, 14, 32, 5).unwrap();
        assert_eq!(
            render_filename("Vido_{date}_{time}", now, "x", None, 30),
            "Vido_2026-10-18_14-32-05"
        );
        assert_eq!(
            render_filename("{game}_{date}_{time}", now, "x", Some("Apex: Legends"), 30),
            "Apex_ Legends_2026-10-18_14-32-05"
        );
        assert_eq!(
            render_filename("{game}_{date}_{time}", now, "x", None, 30),
            "Clip_2026-10-18_14-32-05"
        );
        assert_eq!(
            render_filename(
                "{source} - {duration}",
                now,
                "Game: \"Best\" <Ed.>",
                None,
                15
            ),
            "Game_ _Best_ _Ed._ - 15s"
        );
    }

    #[test]
    fn sanitizes_reserved_and_empty_names() {
        assert_eq!(sanitize_component("CON", 50), "_CON");
        assert_eq!(sanitize_component("  ...  ", 50), "clip");
        assert_eq!(sanitize_component("a & b", 50), "a _ b");
        assert_eq!(sanitize_component(&"x".repeat(100), 10).len(), 10);
    }

    #[test]
    fn unique_paths_do_not_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let a = unique_path(dir.path(), "clip", "mp4");
        std::fs::write(&a, b"x").unwrap();
        let b = unique_path(dir.path(), "clip", "mp4");
        assert_eq!(b.file_name().unwrap(), "clip (2).mp4");
    }

    #[test]
    fn durations() {
        assert_eq!(fmt_duration(65.4), "1:05");
        assert_eq!(fmt_duration(3725.0), "1:02:05");
    }
}
