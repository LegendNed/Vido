//! Settings model, defaults and validation.
//!
//! The same structs are serialized to `settings.json` and sent to the frontend
//! (TypeScript types are generated with ts-rs). Everything coming from the
//! frontend goes through [`Settings::validate`] before it is applied.

pub mod store;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::{AppError, AppResult};
use crate::limits::limits;

pub const SETTINGS_VERSION: u32 = 1;

// ---------------------------------------------------------------------------
// Enums
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum CaptureMode {
    #[default]
    Monitor,
    Window,
    Region,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[ts(export)]
pub enum ScalePreset {
    #[default]
    #[serde(rename = "native")]
    Native,
    #[serde(rename = "1440p")]
    P1440,
    #[serde(rename = "1080p")]
    P1080,
    #[serde(rename = "720p")]
    P720,
}

impl ScalePreset {
    /// Target output height, or `None` to keep the source resolution.
    pub fn target_height(self) -> Option<u32> {
        match self {
            Self::Native => None,
            Self::P1440 => Some(1440),
            Self::P1080 => Some(1080),
            Self::P720 => Some(720),
        }
    }
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum VideoCodec {
    #[default]
    H264,
    Hevc,
    Av1,
}

impl VideoCodec {
    /// FFmpeg's codec name (as in probe results).
    pub fn ffmpeg_name(self) -> &'static str {
        match self {
            Self::H264 => "h264",
            Self::Hevc => "hevc",
            Self::Av1 => "av1",
        }
    }
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum EncoderPreference {
    /// Best available: NVENC → AMF → QSV → CPU.
    #[default]
    Auto,
    Nvenc,
    Amf,
    Qsv,
    Cpu,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum BufferStorage {
    /// RAM for small buffers, disk segments for large ones.
    #[default]
    Auto,
    Memory,
    Disk,
}

/// How much work the GPU encoder spends per frame while buffering.
#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum EncoderSpeed {
    /// Fastest preset: lightest on the GPU, slightly larger files for the same quality.
    #[default]
    Performance,
    Balanced,
    /// Slowest preset: best quality per bit, most encoder load.
    Quality,
}

impl EncoderSpeed {
    pub fn preset(self) -> QualityPreset {
        match self {
            Self::Performance => QualityPreset::Speed,
            Self::Balanced => QualityPreset::Balanced,
            Self::Quality => QualityPreset::Quality,
        }
    }
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum BufferQuality {
    Low,
    Medium,
    #[default]
    High,
    Ultra,
    Custom,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum AudioCodec {
    #[default]
    Aac,
    Opus,
}

impl AudioCodec {
    /// FFmpeg's codec name (as in probe results).
    pub fn ffmpeg_name(self) -> &'static str {
        match self {
            Self::Aac => "aac",
            Self::Opus => "opus",
        }
    }
}

/// Which side of the audio system a device is on.
#[derive(Serialize, TS, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum DeviceKind {
    /// Render endpoint (speakers/headphones), captured via loopback.
    Output,
    /// Capture endpoint (microphone, line-in, ...).
    Input,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum TrackKind {
    /// Loopback capture of an output (render) device.
    Desktop,
    /// Capture of an input device (microphone, line-in, ...).
    Microphone,
    /// Legacy: extra input device from older settings; behaves like `Microphone`.
    Input,
}

impl TrackKind {
    /// Which endpoints the track records: outputs (loopback) or inputs.
    pub fn device_kind(self) -> DeviceKind {
        match self {
            Self::Desktop => DeviceKind::Output,
            Self::Microphone | Self::Input => DeviceKind::Input,
        }
    }
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Container {
    #[default]
    Mp4,
    Mkv,
    Webm,
}

impl Container {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::Mkv => "mkv",
            Self::Webm => "webm",
        }
    }

    pub fn ffmpeg_format(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::Mkv => "matroska",
            Self::Webm => "webm",
        }
    }

    /// Whether Vido can encode `video` + `audio` into this container
    /// (`limits.json` `export.containerCodecs`, which the UI follows too).
    pub fn supports(self, video: VideoCodec, audio: AudioCodec) -> bool {
        limits()
            .export
            .container_codecs
            .get(self.extension())
            .is_some_and(|c| {
                c.video.iter().any(|v| v == video.ffmpeg_name())
                    && c.audio.iter().any(|a| a == audio.ffmpeg_name())
            })
    }

    /// Whether a stream of codec `name` (FFmpeg's name) can be copied into this
    /// container as it is (wider than what Vido encodes: VP9, Vorbis, ...).
    pub fn holds_video(self, name: &str) -> bool {
        match self {
            Self::Mp4 => matches!(name, "h264" | "hevc" | "av1"),
            Self::Mkv => true,
            Self::Webm => matches!(name, "av1" | "vp9" | "vp8"),
        }
    }

    /// Like [`Self::holds_video`] for audio.
    pub fn holds_audio(self, name: &str) -> bool {
        match self {
            Self::Mp4 => matches!(name, "aac" | "opus" | "mp3" | "ac3" | "eac3" | "flac"),
            Self::Mkv => true,
            Self::Webm => matches!(name, "opus" | "vorbis"),
        }
    }

    /// The container for a file extension (`mp4`, `mkv`, `webm`; any case).
    pub fn from_extension(ext: &str) -> Option<Self> {
        [Self::Mp4, Self::Mkv, Self::Webm]
            .into_iter()
            .find(|c| c.extension().eq_ignore_ascii_case(ext))
    }

    /// Codecs this container can hold, keeping `video` and `audio` when it can.
    pub fn fit_codecs(self, video: VideoCodec, audio: AudioCodec) -> (VideoCodec, AudioCodec) {
        let v = [video, VideoCodec::H264, VideoCodec::Hevc, VideoCodec::Av1]
            .into_iter()
            .find(|v| self.supports(*v, AudioCodec::Aac) || self.supports(*v, AudioCodec::Opus))
            .unwrap_or(video);
        let a = [audio, AudioCodec::Aac, AudioCodec::Opus]
            .into_iter()
            .find(|a| self.supports(v, *a))
            .unwrap_or(audio);
        (v, a)
    }
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SaveMode {
    /// Copy buffered packets into the file (instant, no quality loss).
    #[default]
    Remux,
    /// Re-encode with `saving.reencode` after saving (smaller, slower).
    Reencode,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum QualityPreset {
    Speed,
    #[default]
    Balanced,
    Quality,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum RateMode {
    /// Constant quality (CRF / CQ / QP).
    #[default]
    Quality,
    /// Target average bitrate with optional peak.
    Bitrate,
    /// Bitrate derived from a target file size.
    TargetSize,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum LogLevel {
    Error,
    Warn,
    #[default]
    Info,
    Debug,
    Trace,
}

/// Overlay size (scales the popup and the dot; display scaling applies on top).
#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum HudSize {
    Small,
    #[default]
    Medium,
    Large,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum HudPosition {
    TopLeft,
    /// Horizontally centred in the primary display's work area.
    TopCenter,
    #[default]
    TopRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

/// The sound played when a clip is saved.
#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SaveSound {
    Tap,
    #[default]
    TwoTone,
    Bloop,
    Pluck,
    /// `GeneralSettings::save_sound_path`.
    Custom,
}

/// Main-window navigation style.
#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SidebarMode {
    /// Rail with each page's icon above its name.
    #[default]
    Full,
    /// Narrow rail with icons only.
    Small,
    /// No rail; pages are tabs above the content.
    None,
}

// ---------------------------------------------------------------------------
// Sections
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct Settings {
    pub version: u32,
    pub first_run_completed: bool,
    pub general: GeneralSettings,
    pub capture: CaptureSettings,
    pub audio: AudioSettings,
    pub hotkeys: HotkeySettings,
    pub saving: SavingSettings,
    pub export: ExportDefaults,
    pub advanced: AdvancedSettings,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct GeneralSettings {
    /// When Vido starts with Windows, stay hidden in the tray (after the first run).
    /// Opening Vido yourself always shows the window.
    pub start_minimized: bool,
    /// Closing the main window hides it to the tray instead of quitting.
    pub close_to_tray: bool,
    pub start_with_windows: bool,
    pub start_buffer_on_launch: bool,
    /// Play a short sound when a clip is saved.
    pub sound_on_save: bool,
    pub save_sound: SaveSound,
    /// WAV file played for `SaveSound::Custom`.
    pub save_sound_path: Option<String>,
    /// 0–100 % of the sound's own level (Windows' volume still applies).
    pub save_sound_volume: u32,
    pub hud: HudSettings,
    pub sidebar: SidebarMode,
    /// Ask GitHub for a newer version at start and every few hours.
    pub check_updates: bool,
    /// Download updates in the background and install them on the next start.
    pub auto_update: bool,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct HudSettings {
    /// The always-visible pill (buffer state).
    pub overlay: bool,
    pub position: HudPosition,
    /// Size of the popup and the overlay dot.
    pub size: HudSize,
    /// Briefly show "Clip saved", recording and error messages in the overlay's
    /// position, even while the permanent overlay is off.
    pub clip_popup: bool,
    // `overlay` was called `enabled` in older settings files. Only read, never written;
    // `Settings::repaired` moves it to `overlay`.
    #[serde(skip_serializing)]
    #[ts(skip)]
    enabled: Option<bool>,
}

impl HudSettings {
    fn migrate_legacy_enabled(&mut self) -> Option<String> {
        let enabled = self.enabled.take()?;
        self.overlay = enabled;
        Some(format!(
            "general.hud.enabled renamed to overlay ({enabled})"
        ))
    }
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WindowRef {
    /// Executable file name, e.g. `game.exe`. Used to re-find the window after restarts.
    pub exe: String,
    pub title: String,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RegionRect {
    /// Display the region belongs to (see `DisplayInfo.id`).
    pub monitor_id: String,
    /// Offset from the display's top-left corner, in physical pixels.
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct CaptureSettings {
    pub mode: CaptureMode,
    /// Display id; `null` = primary display.
    pub monitor_id: Option<String>,
    pub window: Option<WindowRef>,
    pub region: Option<RegionRect>,
    /// Frames per second; `0` = match the display refresh rate (capped at 144).
    pub fps: u32,
    pub scale: ScalePreset,
    /// Off by default on Windows 10 (see [`Settings::for_this_pc`]).
    pub capture_cursor: bool,
    pub buffer_seconds: u32,
    pub buffer_storage: BufferStorage,
    /// Upper bound for buffer storage in MB; `null` = limited only by duration.
    pub buffer_max_mb: Option<u32>,
    /// Run the buffer only while a game is running (detected like for game
    /// folders): it starts with the game and stops a minute after it closes.
    pub buffer_only_in_games: bool,
    pub video_codec: VideoCodec,
    pub encoder: EncoderPreference,
    pub quality: BufferQuality,
    /// Used when `quality` is `custom`.
    pub custom_bitrate_kbps: u32,
    /// Keyframe spacing; also the granularity of instant saves.
    pub keyframe_interval_sec: u32,
    pub encoder_speed: EncoderSpeed,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AudioTrackSettings {
    pub id: String,
    pub kind: TrackKind,
    pub name: String,
    /// Endpoint id; `null` = follow the Windows default device.
    pub device_id: Option<String>,
    /// That device's name when it was chosen. If the id isn't connected (e.g. the
    /// device was plugged into another port), a connected device with this name is
    /// recorded instead, else the Windows default.
    #[serde(default)]
    pub device_name: Option<String>,
    pub enabled: bool,
    pub muted: bool,
    /// Linear volume 0.0–2.0 (1.0 = unchanged).
    pub volume: f32,
    /// Additional gain in dB (-20 to +30), mainly for quiet microphones.
    pub gain_db: f32,
    /// Downmix to mono and play on both channels.
    pub mono: bool,
    /// RNNoise-based noise suppression (inputs only, 48 kHz).
    pub noise_suppression: bool,
}

/// Title of the first audio track when a clip has several: all the others mixed.
pub const MIX_TRACK_TITLE: &str = "Mix";

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct AudioSettings {
    #[ts(type = "44100 | 48000")]
    pub sample_rate: u32,
    pub codec: AudioCodec,
    pub bitrate_kbps: u32,
    pub tracks: Vec<AudioTrackSettings>,
    /// Write track 1 as a mix of all enabled sources (what most players play).
    pub mixed_track: bool,
    /// Also write one track per source (for per-track editing).
    pub separate_tracks: bool,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct HotkeySettings {
    /// Saves everything in the buffer (`capture.bufferSeconds` long).
    pub save_clip: Option<String>,
    pub toggle_recording: Option<String>,
    pub toggle_pause: Option<String>,
    pub open_last_clip: Option<String>,
    pub open_editor: Option<String>,
    // Fixed-length save hotkeys of settings files written before "Save clip". Only read,
    // never written; `Settings::repaired` folds them into `save_clip`.
    #[serde(skip_serializing)]
    #[ts(skip)]
    save15: LegacyHotkey,
    #[serde(skip_serializing)]
    #[ts(skip)]
    save30: LegacyHotkey,
    #[serde(skip_serializing)]
    #[ts(skip)]
    save60: LegacyHotkey,
    #[serde(skip_serializing)]
    #[ts(skip)]
    save_custom: LegacyHotkey,
}

/// A hotkey from an older settings file: `None` = not in the file, `Some(None)` =
/// explicitly unbound (`null`).
#[derive(Clone, Debug, PartialEq, Default)]
struct LegacyHotkey(Option<Option<String>>);

impl<'de> Deserialize<'de> for LegacyHotkey {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Option::<String>::deserialize(d).map(|v| Self(Some(v)))
    }
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct PostSaveActions {
    pub open_editor: bool,
    pub open_folder: bool,
    /// Copy the clip's path as text. Ignored while `copy_video` is on (one clipboard).
    pub copy_path: bool,
    /// Put the saved file itself on the clipboard, so Ctrl+V pastes the video
    /// (Discord, Explorer, ...).
    pub copy_video: bool,
    /// Command run after saving; `{path}` is replaced with the quoted clip path.
    pub run_command: Option<String>,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct SavingSettings {
    /// `null` = `Videos\Vido`.
    pub output_dir: Option<String>,
    /// Tokens: `{date}`, `{time}`, `{game}`, `{source}`, `{duration}`
    /// (`limits().saving.filename_tokens`).
    pub filename_template: String,
    /// Container of instant saves (the re-encoded file uses `reencode.container`).
    pub container: Container,
    pub save_mode: SaveMode,
    /// What re-encode-on-save produces; independent of the editor's export defaults.
    pub reencode: ExportDefaults,
    /// Re-encode-on-save: a second popup (with the save sound) once the
    /// re-encoded clip is ready.
    pub reencode_done_popup: bool,
    /// Clips of a detected game go into `<clips folder>\<game>`; others stay in
    /// the clips folder itself.
    pub game_folders: bool,
    /// "Make it longer": saving again within `saving.extendWindowSecs` (limits.json) of a save
    /// replaces that clip with one from its start to now.
    pub extend_on_resave: bool,
    pub post_save: PostSaveActions,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct ExportDefaults {
    pub container: Container,
    pub video_codec: VideoCodec,
    pub encoder: EncoderPreference,
    pub preset: QualityPreset,
    pub rate_mode: RateMode,
    /// CRF/CQ value for quality mode (lower = better).
    pub quality: u32,
    pub bitrate_kbps: u32,
    /// Peak bitrate; `0` = 1.5x average.
    pub max_bitrate_kbps: u32,
    pub target_size_mb: f64,
    pub audio_codec: AudioCodec,
    pub audio_bitrate_kbps: u32,
    pub scale: ScalePreset,
    /// `0` = keep source frame rate.
    pub fps: u32,
    /// Mix kept audio tracks into one (best compatibility) instead of keeping them separate.
    pub mix_audio: bool,
    /// Editor exports copy the video when the edit allows it ("Original" preset);
    /// off = re-encode with the settings above. Not used by re-encode-on-save.
    pub stream_copy: bool,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct AdvancedSettings {
    pub log_level: LogLevel,
    /// Cache/temp folder for buffer segments and thumbnails; `null` = default.
    pub cache_dir: Option<String>,
    /// Threads for CPU encoders; `0` = automatic.
    pub cpu_encoder_threads: u32,
    /// Frames the hardware encoder may queue (latency vs. throughput).
    pub hw_queue_depth: u32,
    /// Extra encoder options for the buffer encoder, `key=value` pairs separated by `;`.
    pub encoder_options: String,
    /// Use DXGI Desktop Duplication instead of Windows.Graphics.Capture for displays.
    pub prefer_desktop_duplication: bool,
    /// Warn when the captured image stays black (typical for exclusive fullscreen).
    pub detect_black_frames: bool,
}

// ---------------------------------------------------------------------------
// Defaults
// ---------------------------------------------------------------------------

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: SETTINGS_VERSION,
            first_run_completed: false,
            general: GeneralSettings::default(),
            capture: CaptureSettings::default(),
            audio: AudioSettings::default(),
            hotkeys: HotkeySettings::default(),
            saving: SavingSettings::default(),
            export: ExportDefaults::default(),
            advanced: AdvancedSettings::default(),
        }
    }
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            start_minimized: true,
            close_to_tray: true,
            start_with_windows: true,
            start_buffer_on_launch: true,
            sound_on_save: true,
            save_sound: SaveSound::TwoTone,
            save_sound_path: None,
            save_sound_volume: default_save_volume(),
            hud: HudSettings::default(),
            sidebar: SidebarMode::Full,
            check_updates: true,
            auto_update: false,
        }
    }
}

impl Default for HudSettings {
    fn default() -> Self {
        Self {
            overlay: false,
            position: HudPosition::TopRight,
            size: HudSize::Medium,
            clip_popup: true,
            enabled: None,
        }
    }
}

impl Default for CaptureSettings {
    fn default() -> Self {
        Self {
            mode: CaptureMode::Monitor,
            monitor_id: None,
            window: None,
            region: None,
            // "Standard": 1080p 60 fps at 15 Mbps (first run may suggest another tier).
            fps: 60,
            scale: ScalePreset::P1080,
            // Windows 10 draws the cursor into each frame itself (Desktop Duplication
            // leaves it out), which costs extra work per frame: off there by default.
            capture_cursor: true,
            buffer_seconds: 30,
            buffer_storage: BufferStorage::Auto,
            buffer_max_mb: None,
            buffer_only_in_games: false,
            video_codec: VideoCodec::H264,
            encoder: EncoderPreference::Auto,
            quality: BufferQuality::Custom,
            custom_bitrate_kbps: 15_000,
            keyframe_interval_sec: 1,
            encoder_speed: EncoderSpeed::Performance,
        }
    }
}

impl AudioTrackSettings {
    pub fn new(id: &str, kind: TrackKind, name: &str, enabled: bool) -> Self {
        Self {
            id: id.into(),
            kind,
            name: name.into(),
            device_id: None,
            device_name: None,
            enabled,
            muted: false,
            volume: 1.0,
            gain_db: 0.0,
            mono: false,
            noise_suppression: false,
        }
    }

    /// What the track records: (direction, endpoint id or `None` for the Windows
    /// default). At most one track per key.
    pub fn device_key(&self) -> (DeviceKind, Option<&str>) {
        (self.kind.device_kind(), self.device_id.as_deref())
    }
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            sample_rate: 48_000,
            codec: AudioCodec::Aac,
            bitrate_kbps: 192,
            tracks: vec![
                AudioTrackSettings::new("desktop", TrackKind::Desktop, "Desktop audio", true),
                // Off until the user opts in (first-run asks).
                AudioTrackSettings::new("mic", TrackKind::Microphone, "Microphone", false),
            ],
            mixed_track: true,
            separate_tracks: true,
        }
    }
}

impl Default for HotkeySettings {
    fn default() -> Self {
        Self {
            save_clip: Some("Ctrl+Shift+F6".into()),
            toggle_recording: Some("Ctrl+Shift+F9".into()),
            toggle_pause: Some("Ctrl+Shift+F10".into()),
            open_last_clip: Some("Ctrl+Shift+F11".into()),
            open_editor: Some("Ctrl+Shift+F12".into()),
            save15: LegacyHotkey::default(),
            save30: LegacyHotkey::default(),
            save60: LegacyHotkey::default(),
            save_custom: LegacyHotkey::default(),
        }
    }
}

impl Default for PostSaveActions {
    fn default() -> Self {
        Self {
            open_editor: false,
            open_folder: false,
            copy_path: false,
            copy_video: true,
            run_command: None,
        }
    }
}

impl Default for SavingSettings {
    fn default() -> Self {
        Self {
            output_dir: None,
            filename_template: "{game}_{date}_{time}".into(),
            container: Container::Mp4,
            save_mode: SaveMode::Remux,
            reencode: ExportDefaults::high_quality(),
            reencode_done_popup: true,
            game_folders: true,
            extend_on_resave: true,
            post_save: PostSaveActions::default(),
        }
    }
}

impl Default for ExportDefaults {
    /// The "Original" preset (`src/features/export/presets.ts`): copy the video when only
    /// trimming, else H.264 CRF 18 in MP4 at the source resolution and frame rate;
    /// audio mixed into one track.
    fn default() -> Self {
        Self {
            container: Container::Mp4,
            video_codec: VideoCodec::H264,
            encoder: EncoderPreference::Auto,
            preset: QualityPreset::Balanced,
            rate_mode: RateMode::Quality,
            quality: 18,
            bitrate_kbps: 8_000,
            max_bitrate_kbps: 0,
            target_size_mb: 25.0,
            audio_codec: AudioCodec::Aac,
            audio_bitrate_kbps: 192,
            scale: ScalePreset::Native,
            fps: 0,
            mix_audio: true,
            stream_copy: true,
        }
    }
}

impl ExportDefaults {
    /// Re-encode-on-save default: "High quality", but keeping every audio track (the
    /// clip it replaces may be edited later).
    pub fn high_quality() -> Self {
        Self {
            mix_audio: false,
            stream_copy: false,
            ..Self::default()
        }
    }
}

impl Default for AdvancedSettings {
    fn default() -> Self {
        Self {
            log_level: LogLevel::Info,
            cache_dir: None,
            cpu_encoder_threads: 0,
            hw_queue_depth: 3,
            encoder_options: String::new(),
            prefer_desktop_duplication: false,
            detect_black_frames: true,
        }
    }
}

// ---------------------------------------------------------------------------
// Validation
// ---------------------------------------------------------------------------

fn check(cond: bool, field: &str, msg: impl Into<String>) -> AppResult<()> {
    if cond {
        Ok(())
    } else {
        Err(AppError::invalid(field, msg))
    }
}

/// The numbers every export is encoded with: export defaults, re-encode on
/// save and editor exports alike.
pub struct EncodeNumbers {
    pub quality: u32,
    pub bitrate_kbps: u32,
    pub max_bitrate_kbps: u32,
    pub target_size_mb: f64,
    pub audio_bitrate_kbps: u32,
    pub fps: u32,
}

/// Checks [`EncodeNumbers`] against `limits.json`; `field` names each field
/// for the error (e.g. `export.quality`).
pub fn check_encode(n: &EncodeNumbers, field: impl Fn(&str) -> String) -> AppResult<()> {
    let l = &limits().export;
    l.quality.check(n.quality, &field("quality"))?;
    l.bitrate_kbps
        .check(n.bitrate_kbps, &field("bitrateKbps"))?;
    if n.max_bitrate_kbps != 0 {
        check(
            n.max_bitrate_kbps >= n.bitrate_kbps && n.max_bitrate_kbps <= l.max_bitrate_kbps,
            &field("maxBitrateKbps"),
            format!(
                "must be 0 (auto) or between the average bitrate and {} kbps",
                l.max_bitrate_kbps
            ),
        )?;
    }
    check_finite(n.target_size_mb, &field("targetSizeMb"))?;
    l.target_size_mb
        .check(n.target_size_mb, &field("targetSizeMb"))?;
    l.audio_bitrate_kbps
        .check(n.audio_bitrate_kbps, &field("audioBitrateKbps"))?;
    check(
        limits().capture.fps.contains(&n.fps),
        &field("fps"),
        format!("must be one of {} (0 = source)", fps_list()),
    )
}

fn check_finite(v: f64, field: &str) -> AppResult<()> {
    check(v.is_finite(), field, "must be a finite number")
}

fn check_abs_path(p: &Option<String>, field: &str) -> AppResult<()> {
    if let Some(p) = p {
        check(!p.trim().is_empty(), field, "must not be empty")?;
        check(p.len() <= 260 * 4, field, "path is too long")?;
        check(
            std::path::Path::new(p).is_absolute(),
            field,
            "must be an absolute path",
        )?;
        check(!p.contains('\0'), field, "contains invalid characters")?;
    }
    Ok(())
}

/// The clips and cache folders: Vido reads, lists and cleans up inside them (and
/// the webview may load files from the clips folder), so a drive root, the
/// Windows or Program Files folders, or the user folder itself are refused.
fn check_folder(p: &Option<String>, field: &str) -> AppResult<()> {
    check_abs_path(p, field)?;
    let Some(p) = p else {
        return Ok(());
    };
    let path = std::path::Path::new(p.trim_end_matches(['\\', '/']));
    check(
        path.parent().is_some(),
        field,
        "choose a folder, not a whole drive",
    )?;
    let norm = |s: &str| s.trim_end_matches(['\\', '/']).to_lowercase();
    let target = norm(&path.to_string_lossy());
    let env = |k: &str| {
        std::env::var(k)
            .ok()
            .filter(|v| !v.is_empty())
            .map(|v| norm(&v))
    };
    if let Some(home) = env("USERPROFILE") {
        check(
            target != home,
            field,
            "choose a folder inside your user folder, not the user folder itself",
        )?;
    }
    for k in [
        "SystemRoot",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramData",
    ] {
        if let Some(sys) = env(k) {
            let inside = target == sys || target.starts_with(&format!("{sys}\\"));
            check(
                !inside,
                field,
                "choose a folder outside Windows' system and program folders",
            )?;
        }
    }
    Ok(())
}

/// The save sound's default volume (percent), from `config/save-sounds.json`
/// (the `sound` module reads the sounds themselves from the same file).
fn default_save_volume() -> u32 {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct SoundDefaults {
        default_volume: u32,
    }
    static VOLUME: std::sync::LazyLock<u32> = std::sync::LazyLock::new(|| {
        serde_json::from_str::<SoundDefaults>(include_str!("../../../config/save-sounds.json"))
            .expect("config/save-sounds.json is valid")
            .default_volume
    });
    *VOLUME
}

impl Settings {
    /// The defaults for a new settings file on this PC: on Windows 10 the cursor
    /// starts off, since Vido has to draw it into every frame there.
    pub fn for_this_pc() -> Self {
        let mut s = Self::default();
        s.capture.capture_cursor = crate::win::capture_border_removable();
        s
    }

    /// Whether the buffer starts when Vido does. With "Only buffer while a game
    /// runs" the engine starts it when a game does instead.
    pub fn starts_buffer_on_launch(&self) -> bool {
        self.first_run_completed
            && self.general.start_buffer_on_launch
            && !self.capture.buffer_only_in_games
    }

    /// Validates everything; returns the first problem with its field path.
    pub fn validate(&self) -> AppResult<()> {
        self.capture.validate()?;
        self.audio.validate()?;
        self.hotkeys.validate()?;
        self.saving.validate()?;
        self.export.validate()?;
        self.advanced.validate()?;
        Ok(())
    }

    /// Repairs a settings file read from disk: any section that fails validation
    /// is reset to defaults (and logged) instead of refusing to start.
    pub fn repaired(mut self) -> (Self, Vec<String>) {
        let mut notes = Vec::from_iter(self.hotkeys.migrate_legacy_saves());
        notes.extend(self.general.hud.migrate_legacy_enabled());
        notes.extend(self.audio.drop_duplicate_devices());
        notes.extend(self.saving.post_save.one_clipboard_action());
        // The re-encode options are reset on their own so the rest of the
        // saving section (folder, template, ...) survives.
        if let Err(e) = self.saving.reencode.validate_at("saving.reencode") {
            notes.push(format!(
                "saving.reencode reset to defaults: {} ({})",
                e.message,
                e.field.clone().unwrap_or_default()
            ));
            self.saving.reencode = ExportDefaults::high_quality();
        }
        macro_rules! repair {
            ($section:ident) => {
                if let Err(e) = self.$section.validate() {
                    notes.push(format!(
                        "{} reset to defaults: {} ({})",
                        stringify!($section),
                        e.message,
                        e.field.clone().unwrap_or_default()
                    ));
                    self.$section = Default::default();
                }
            };
        }
        repair!(capture);
        repair!(audio);
        repair!(hotkeys);
        repair!(saving);
        repair!(export);
        repair!(advanced);
        self.version = SETTINGS_VERSION;
        (self, notes)
    }
}

impl CaptureSettings {
    pub fn validate(&self) -> AppResult<()> {
        let l = &limits().capture;
        check(
            l.fps.contains(&self.fps),
            "capture.fps",
            format!("must be one of {} (0 = native)", fps_list()),
        )?;
        l.buffer_seconds
            .check(self.buffer_seconds, "capture.bufferSeconds")?;
        if let Some(mb) = self.buffer_max_mb {
            l.buffer_max_mb.check(mb, "capture.bufferMaxMb")?;
        }
        l.custom_bitrate_kbps
            .check(self.custom_bitrate_kbps, "capture.customBitrateKbps")?;
        l.keyframe_interval_sec
            .check(self.keyframe_interval_sec, "capture.keyframeIntervalSec")?;
        if let Some(id) = &self.monitor_id {
            check(
                !id.is_empty() && id.len() <= 256,
                "capture.monitorId",
                "invalid display id",
            )?;
        }
        match self.mode {
            CaptureMode::Monitor => {}
            CaptureMode::Window => {
                let w = self.window.as_ref().ok_or_else(|| {
                    AppError::invalid("capture.window", "select a window to capture")
                })?;
                check(
                    !w.exe.trim().is_empty() && w.exe.len() <= 260,
                    "capture.window",
                    "invalid window reference",
                )?;
                check(
                    w.title.len() <= 1024,
                    "capture.window",
                    "window title too long",
                )?;
            }
            CaptureMode::Region => {
                let r = self.region.as_ref().ok_or_else(|| {
                    AppError::invalid("capture.region", "select a region to capture")
                })?;
                check(
                    !r.monitor_id.is_empty(),
                    "capture.region",
                    "region has no display",
                )?;
                l.region_px.check(r.width, "capture.region.width")?;
                l.region_px.check(r.height, "capture.region.height")?;
                check(
                    r.x >= 0 && r.y >= 0,
                    "capture.region",
                    "region must start inside the display",
                )?;
            }
        }
        Ok(())
    }

    /// Estimated encoder bitrate (kbps) for a given output size, used for buffer
    /// sizing and the encoder's rate control.
    pub fn video_bitrate_kbps(&self, width: u32, height: u32, fps: f64) -> u32 {
        if self.quality == BufferQuality::Custom {
            return self.custom_bitrate_kbps;
        }
        // Bits per pixel per frame for H.264; HEVC/AV1 get ~30% less for similar quality.
        let bpp = match self.quality {
            BufferQuality::Low => 0.07,
            BufferQuality::Medium => 0.12,
            BufferQuality::High => 0.18,
            BufferQuality::Ultra => 0.27,
            BufferQuality::Custom => unreachable!(),
        };
        let codec_factor = match self.video_codec {
            VideoCodec::H264 => 1.0,
            VideoCodec::Hevc | VideoCodec::Av1 => 0.7,
        };
        // Bitrate grows sub-linearly with fps (consecutive frames are more similar).
        let fps_eff = 30.0 * (fps.max(1.0) / 30.0).powf(0.75);
        let kbps = f64::from(width) * f64::from(height) * fps_eff * bpp * codec_factor / 1000.0;
        (kbps.round() as u32).clamp(2_000, 150_000)
    }
}

impl AudioSettings {
    pub fn validate(&self) -> AppResult<()> {
        check(
            self.sample_rate == 44_100 || self.sample_rate == 48_000,
            "audio.sampleRate",
            "must be 44100 or 48000",
        )?;
        let l = &limits().audio;
        l.bitrate_kbps
            .check(self.bitrate_kbps, "audio.bitrateKbps")?;
        if self.codec == AudioCodec::Opus {
            check(
                self.sample_rate == 48_000,
                "audio.sampleRate",
                "Opus requires 48 kHz",
            )?;
        }
        check(
            self.tracks.len() <= l.max_tracks,
            "audio.tracks",
            format!("at most {} audio sources are supported", l.max_tracks),
        )?;
        check(
            self.mixed_track || self.separate_tracks,
            "audio.mixedTrack",
            "enable the mixed track, separate tracks, or both",
        )?;
        let mut ids = std::collections::HashSet::new();
        let mut devices = std::collections::HashMap::new();
        for (i, t) in self.tracks.iter().enumerate() {
            let f = |name: &str| format!("audio.tracks.{i}.{name}");
            check(
                !t.id.is_empty()
                    && t.id.len() <= 64
                    && t.id
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'),
                &f("id"),
                "invalid track id",
            )?;
            check(ids.insert(t.id.as_str()), &f("id"), "duplicate track id")?;
            check(
                !t.name.trim().is_empty() && t.name.chars().count() <= l.track_name_chars,
                &f("name"),
                format!("name must be 1–{} characters", l.track_name_chars),
            )?;
            if let Some(d) = &t.device_id {
                check(
                    !d.is_empty() && d.len() <= 512,
                    &f("deviceId"),
                    "invalid device id",
                )?;
            }
            if let Some(other) = devices.insert(t.device_key(), t.name.as_str()) {
                return Err(AppError::invalid(
                    f("deviceId"),
                    format!("this device is already recorded on the track \"{other}\""),
                ));
            }
            check_finite(f64::from(t.volume), &f("volume"))?;
            l.volume.check(t.volume, &f("volume"))?;
            check_finite(f64::from(t.gain_db), &f("gainDb"))?;
            l.gain_db.check(t.gain_db, &f("gainDb"))?;
            if t.noise_suppression {
                check(
                    t.kind != TrackKind::Desktop,
                    &f("noiseSuppression"),
                    "noise suppression is only available for input devices",
                )?;
                check(
                    self.sample_rate == 48_000,
                    &f("noiseSuppression"),
                    "noise suppression requires 48 kHz",
                )?;
            }
        }
        Ok(())
    }

    /// Older versions allowed several tracks on the same device; keeps one track per
    /// device (the first enabled one, else the first) so such files still load.
    pub fn drop_duplicate_devices(&mut self) -> Vec<String> {
        let mut keep: Vec<AudioTrackSettings> = Vec::with_capacity(self.tracks.len());
        let mut notes = Vec::new();
        for t in std::mem::take(&mut self.tracks) {
            match keep.iter_mut().find(|k| k.device_key() == t.device_key()) {
                None => keep.push(t),
                Some(k) => {
                    let dropped = if t.enabled && !k.enabled {
                        std::mem::replace(k, t)
                    } else {
                        t
                    };
                    notes.push(format!(
                        "audio track \"{}\" removed: it recorded the same device as \"{}\"",
                        dropped.name, k.name
                    ));
                }
            }
        }
        self.tracks = keep;
        notes
    }
}

impl HotkeySettings {
    pub fn bindings(&self) -> [(crate::hotkeys::accelerator::HotkeyAction, Option<&str>); 5] {
        use crate::hotkeys::accelerator::HotkeyAction as A;
        [
            (A::SaveClip, self.save_clip.as_deref()),
            (A::ToggleRecording, self.toggle_recording.as_deref()),
            (A::TogglePause, self.toggle_pause.as_deref()),
            (A::OpenLastClip, self.open_last_clip.as_deref()),
            (A::OpenEditor, self.open_editor.as_deref()),
        ]
    }

    /// Older versions had "save last 15/30/60 s" and "save custom length" hotkeys. If the
    /// file has any of them, `save_clip` takes the first bound one of 30 s, 60 s, 15 s and
    /// custom (the 30 s key is the one most users press); all unbound means no hotkey.
    fn migrate_legacy_saves(&mut self) -> Option<String> {
        let legacy = [
            &mut self.save30,
            &mut self.save60,
            &mut self.save15,
            &mut self.save_custom,
        ]
        .map(|k| std::mem::take(&mut k.0));
        if legacy.iter().all(Option::is_none) {
            return None;
        }
        self.save_clip = legacy.into_iter().flatten().flatten().next();
        Some(format!(
            "save hotkeys (15/30/60 s, custom length) replaced by Save clip: {}",
            self.save_clip.as_deref().unwrap_or("no hotkey")
        ))
    }

    pub fn validate(&self) -> AppResult<()> {
        let mut seen = std::collections::HashMap::new();
        for (action, accel) in self.bindings() {
            let Some(accel) = accel else { continue };
            let field = format!("hotkeys.{}", action.field_name());
            let parsed = crate::hotkeys::accelerator::Accelerator::parse(accel)
                .map_err(|m| AppError::invalid(&field, m))?;
            if let Some(other) = seen.insert(parsed.canonical(), action) {
                return Err(AppError::invalid(
                    field,
                    format!("{accel} is already used for \"{}\"", other.label()),
                ));
            }
        }
        Ok(())
    }
}

/// The allowed frame rates, for messages ("0, 24, 30, ...").
fn fps_list() -> String {
    let l = &limits().capture.fps;
    l.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")
}

/// Validates a filename template: non-empty, known tokens only, no path characters.
pub fn validate_filename_template(t: &str) -> AppResult<()> {
    let field = "saving.filenameTemplate";
    check(
        !t.trim().is_empty() && t.chars().count() <= 120,
        field,
        "must be 1–120 characters",
    )?;
    check(
        !t.chars().any(|c| {
            matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control()
        }),
        field,
        "must not contain / \\ : * ? \" < > |",
    )?;
    let mut rest = t;
    while let Some(start) = rest.find('{') {
        let after = &rest[start + 1..];
        let end = after
            .find('}')
            .ok_or_else(|| AppError::invalid(field, "unclosed '{'"))?;
        let token = &after[..end];
        check(
            limits().saving.filename_tokens.iter().any(|t| t == token),
            field,
            format!(
                "unknown token {{{token}}}; use {}",
                limits()
                    .saving
                    .filename_tokens
                    .iter()
                    .map(|t| format!("{{{t}}}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        )?;
        rest = &after[end + 1..];
    }
    check(!rest.contains('}'), field, "unmatched '}'")?;
    Ok(())
}

impl SavingSettings {
    pub fn validate(&self) -> AppResult<()> {
        check_folder(&self.output_dir, "saving.outputDir")?;
        validate_filename_template(&self.filename_template)?;
        check(
            self.container != Container::Webm,
            "saving.container",
            "instant saves support MP4 or MKV",
        )?;
        if let Some(cmd) = &self.post_save.run_command {
            check(
                cmd.len() <= 1024 && !cmd.contains('\0') && !cmd.contains('\n'),
                "saving.postSave.runCommand",
                "command must be a single line up to 1024 characters",
            )?;
        }
        self.reencode.validate_at("saving.reencode")?;
        Ok(())
    }
}

impl PostSaveActions {
    /// The clipboard holds one thing: with both copy actions on (settings from before
    /// `copy_video` existed), the video wins and the path option is switched off.
    fn one_clipboard_action(&mut self) -> Option<String> {
        (self.copy_video && self.copy_path).then(|| {
            self.copy_path = false;
            "saving.postSave.copyPath turned off: the video is copied to the clipboard instead"
                .to_string()
        })
    }
}

impl ExportDefaults {
    pub fn validate(&self) -> AppResult<()> {
        self.validate_at("export")
    }

    /// Validates with error fields under `prefix` (`export`, `saving.reencode`).
    pub fn validate_at(&self, prefix: &str) -> AppResult<()> {
        let f = |name: &str| format!("{prefix}.{name}");
        check_encode(
            &EncodeNumbers {
                quality: self.quality,
                bitrate_kbps: self.bitrate_kbps,
                max_bitrate_kbps: self.max_bitrate_kbps,
                target_size_mb: self.target_size_mb,
                audio_bitrate_kbps: self.audio_bitrate_kbps,
                fps: self.fps,
            },
            f,
        )?;
        check(
            self.container.supports(self.video_codec, self.audio_codec),
            &f("container"),
            "WebM requires AV1 video and Opus audio",
        )?;
        Ok(())
    }
}

/// Parses `key=value;key2=value2` encoder options. Keys/values are restricted to
/// a safe character set; they are passed to `av_opt_set` on the encoder.
pub fn parse_encoder_options(s: &str) -> AppResult<Vec<(String, String)>> {
    let field = "advanced.encoderOptions";
    let mut out = Vec::new();
    for part in s.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        let (k, v) = part
            .split_once('=')
            .ok_or_else(|| AppError::invalid(field, format!("'{part}' is not key=value")))?;
        let (k, v) = (k.trim(), v.trim());
        let ok_key = !k.is_empty()
            && k.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        let ok_val = !v.is_empty()
            && v.len() <= 64
            && v.chars()
                .all(|c| c.is_ascii_alphanumeric() || "_-.:+".contains(c));
        check(ok_key && ok_val, field, format!("invalid option '{part}'"))?;
        out.push((k.to_string(), v.to_string()));
    }
    Ok(out)
}

impl AdvancedSettings {
    pub fn validate(&self) -> AppResult<()> {
        check_folder(&self.cache_dir, "advanced.cacheDir")?;
        let l = &limits().advanced;
        l.cpu_encoder_threads
            .check(self.cpu_encoder_threads, "advanced.cpuEncoderThreads")?;
        l.hw_queue_depth
            .check(self.hw_queue_depth, "advanced.hwQueueDepth")?;
        check(
            self.encoder_options.len() <= 512,
            "advanced.encoderOptions",
            "too long",
        )?;
        parse_encoder_options(&self.encoder_options)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
