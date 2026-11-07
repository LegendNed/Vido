//! Names of files Vido is still writing next to finished ones. Nothing that
//! lists clips may show them.

use std::path::{Path, PathBuf};

use crate::util::{file_stem, unique_path};

const PARTIAL: &str = ".partial";
const RECORDING: &str = ".recording.";
const OVERRIDE: &str = ".vido-tmp";

/// `<name>.partial`: an export or saved clip until it is complete.
pub fn partial(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "clip".into());
    path.with_file_name(format!("{name}{PARTIAL}"))
}

/// `<stem>.recording.mkv`: a recording while it runs.
pub fn recording(final_path: &Path) -> PathBuf {
    final_path.with_extension("recording.mkv")
}

/// `<stem>.vido-tmp.<ext>` next to `input`: the output of a "Save & override"
/// until it replaces `input`. A leftover from an earlier failed swap is never
/// reused (it may be the only copy of that edit).
pub fn override_temp(input: &Path) -> PathBuf {
    let ext = input
        .extension()
        .map(|e| e.to_string_lossy().into_owned())
        .unwrap_or_else(|| "mp4".into());
    let dir = input.parent().unwrap_or(Path::new("."));
    unique_path(dir, &format!("{}{OVERRIDE}", file_stem(input)), &ext)
}

/// Whether `file_name` is one of the names above.
pub fn is_work_file(file_name: &str) -> bool {
    let n = file_name.to_lowercase();
    n.ends_with(PARTIAL) || n.contains(RECORDING) || n.contains(OVERRIDE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_work_file_name_is_recognised() {
        let clip = Path::new(r"C:\clips\Vido_2026.mp4");
        for p in [partial(clip), recording(clip)] {
            let name = p.file_name().unwrap().to_string_lossy();
            assert!(is_work_file(&name), "{name}");
        }
        assert!(!is_work_file("Vido_2026.mp4"));
        assert!(!is_work_file("partial recording.mp4"));
    }

    #[test]
    fn override_temp_never_reuses_a_stranded_file() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("clip.mkv");
        let tmp = override_temp(&input);
        assert_eq!(tmp.file_name().unwrap(), "clip.vido-tmp.mkv");
        std::fs::write(&tmp, b"x").unwrap();
        let next = override_temp(&input);
        assert_eq!(next.file_name().unwrap(), "clip.vido-tmp (2).mkv");
        assert!(is_work_file(&next.file_name().unwrap().to_string_lossy()));
    }
}
