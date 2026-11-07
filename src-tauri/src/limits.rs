//! Limits shared by the backend and the UI, read from `config/limits.json` (the
//! frontend imports the same file), so a range is written down once.

use std::fmt::Display;
use std::sync::LazyLock;

use serde::Deserialize;

use crate::error::{AppError, AppResult};

/// An inclusive range.
#[derive(Deserialize, Clone, Copy, Debug)]
pub struct Range<T> {
    pub min: T,
    pub max: T,
}

impl<T: PartialOrd + Display + Copy> Range<T> {
    pub fn contains(&self, v: T) -> bool {
        v >= self.min && v <= self.max
    }

    /// An `invalid` error on `field` when `v` is outside the range.
    pub fn check(&self, v: T, field: &str) -> AppResult<()> {
        if self.contains(v) {
            Ok(())
        } else {
            Err(AppError::invalid(
                field,
                format!("must be between {} and {} (got {v})", self.min, self.max),
            ))
        }
    }
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Limits {
    pub capture: Capture,
    pub audio: Audio,
    pub saving: Saving,
    pub export: Export,
    pub advanced: Advanced,
    pub app: App,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Capture {
    pub buffer_seconds: Range<u32>,
    pub buffer_max_mb: Range<u32>,
    /// Allowed frame rates; `0` = the display's refresh rate.
    pub fps: Vec<u32>,
    pub custom_bitrate_kbps: Range<u32>,
    pub keyframe_interval_sec: Range<u32>,
    /// Width and height of a capture region (and the smallest window worth capturing).
    pub region_px: Range<u32>,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Audio {
    /// Recorded devices per session; clips get these plus the mix track.
    pub max_tracks: usize,
    pub track_name_chars: usize,
    pub bitrate_kbps: Range<u32>,
    pub volume: Range<f32>,
    pub gain_db: Range<f32>,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Saving {
    /// How long after a save a second save extends it.
    pub extend_window_secs: u32,
    pub filename_tokens: Vec<String>,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Export {
    pub quality: Range<u32>,
    pub bitrate_kbps: Range<u32>,
    pub max_bitrate_kbps: u32,
    pub target_size_mb: Range<f64>,
    pub audio_bitrate_kbps: Range<u32>,
    pub speed: Range<f64>,
    pub min_selection_secs: f64,
    pub crop_min_px: u32,
    pub blur_min_px: u32,
    pub max_blur_areas: usize,
    pub gif: Gif,
    /// The codecs Vido encodes into each container (by `Container` id).
    pub container_codecs: std::collections::HashMap<String, ContainerCodecs>,
}

#[derive(Deserialize, Debug)]
pub struct ContainerCodecs {
    pub video: Vec<String>,
    pub audio: Vec<String>,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Gif {
    pub fps: i32,
    pub max_side: u32,
    pub max_seconds: f64,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Advanced {
    pub cpu_encoder_threads: Range<u32>,
    pub hw_queue_depth: Range<u32>,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct App {
    pub update_check_hours: u64,
    pub log_file_mb: usize,
    pub log_files: usize,
}

static LIMITS: LazyLock<Limits> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../config/limits.json"))
        .expect("config/limits.json is valid")
});

pub fn limits() -> &'static Limits {
    &LIMITS
}

#[cfg(test)]
mod tests {
    #[test]
    fn limits_file_parses() {
        let l = super::limits();
        assert!(l.capture.fps.contains(&0));
        assert!(l.capture.buffer_seconds.min < l.capture.buffer_seconds.max);
    }
}
