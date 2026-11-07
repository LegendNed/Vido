//! The capture engine: owns the replay-buffer session (video pipeline + audio
//! engine + buffer epoch), saving, manual recording and a supervisor that
//! reports problems and recovers from lost sources.

mod game_buffer;
pub mod recording;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::Serialize;
use tauri::AppHandle;
use ts_rs::TS;

use crate::audio::engine::{AudioEngine, AudioEngineConfig};
use crate::audio::wasapi::DeviceEvent;
use crate::audio::{AudioTrackStatus, SourceState};
use crate::av;
use crate::buffer::clock::SessionClock;
use crate::buffer::{
    auto_storage_is_memory, estimate_buffer_bytes, Epoch, Limits, ReplayBuffer, Storage,
    StreamInfo, StreamKind,
};
use crate::capture::convert::Rect;
use crate::capture::enumerate;
use crate::capture::pipeline::{TargetSpec, VideoConfig, VideoPipeline};
use crate::encode::CapabilityCache;
use crate::error::{AppError, AppResult, ErrorCode};

/// The buffer doesn't run with less free space than this on the clips or buffer
/// drive (clips, recordings and disk buffers would fill it up).
pub const MIN_FREE_BYTES: u64 = 10 * 1024 * 1024 * 1024;

const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

/// What a buffer warning is about: each kind is shown at most once and
/// replaced or cleared by kind, whatever its text says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Warning {
    LowDisk,
    Hdr,
    BlackFrames,
}

/// Sets (or with `None` clears) the warning of `kind`; returns whether it changed.
fn set_warning(warnings: &mut Vec<(Warning, String)>, kind: Warning, msg: Option<String>) -> bool {
    let before = warnings
        .iter()
        .find(|(k, _)| *k == kind)
        .map(|(_, m)| m.clone());
    if before == msg {
        return false;
    }
    warnings.retain(|(k, _)| *k != kind);
    if let Some(m) = msg {
        warnings.push((kind, m));
    }
    true
}

/// "Less than 10 GB free on C: (3.2 GB left)".
fn low_disk_message(dir: &Path, free: u64) -> String {
    let drive = dir
        .components()
        .next()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .unwrap_or_else(|| dir.display().to_string());
    format!(
        "Less than {:.0} GB free on {drive} ({:.1} GB left)",
        MIN_FREE_BYTES as f64 / GIB,
        free as f64 / GIB
    )
}
use crate::events::{self, CaptureIssue, Severity};
use crate::export::remux::write_snapshot;
use crate::paths::AppPaths;
use crate::settings::{
    AdvancedSettings, AudioSettings, BufferStorage, CaptureMode, CaptureSettings, LogLevel,
    SaveMode, Settings,
};
use recording::Recording;

#[derive(Serialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum BufferState {
    Stopped,
    Starting,
    Buffering,
    Paused,
    /// The capture source is unavailable; retrying automatically.
    Waiting,
    Error,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RecordingStatus {
    pub elapsed_seconds: f64,
    pub path: String,
}

#[derive(Serialize, TS, Clone, Debug)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BufferStatus {
    pub state: BufferState,
    pub buffered_seconds: f64,
    pub target_seconds: u32,
    #[ts(type = "number")]
    pub size_bytes: u64,
    /// Something is buffered that "Save clip" can save.
    pub can_save: bool,
    /// Where the buffer is kept (`memory` or `disk`, never `auto`).
    pub storage: BufferStorage,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capture_api: Option<String>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub encoder: Option<String>,
    /// Captured frames go to the encoder without leaving the GPU.
    pub zero_copy: bool,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub video_bitrate_kbps: u32,
    #[ts(type = "number")]
    pub dropped_frames: u64,
    pub audio: Vec<AudioTrackStatus>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recording: Option<RecordingStatus>,
    pub warnings: Vec<String>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<AppError>,
}

#[derive(Serialize, TS, Clone, Debug)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SavedClip {
    pub path: String,
    pub duration_sec: f64,
    #[ts(type = "number")]
    pub size_bytes: u64,
    /// "Make it longer": this clip starts where the previous save started and
    /// replaces it.
    #[serde(skip)]
    #[ts(skip)]
    pub extended: bool,
    /// Written to the staging folder for re-encode-on-save, not the clips folder.
    #[serde(skip)]
    #[ts(skip)]
    pub staged: bool,
}

/// The last save, for "Make it longer".
struct LastSave {
    epoch: u64,
    start_us: i64,
    at: Instant,
}

struct Session {
    clock: Arc<SessionClock>,
    video: VideoPipeline,
    audio: AudioEngine,
    source_name: String,
    storage: BufferStorage,
}

struct State {
    phase: BufferState,
    /// The user wants the buffer running (survives source loss / retries).
    want_running: bool,
    /// A session start is in progress outside the lock.
    starting: bool,
    session: Option<Session>,
    settings: Settings,
    error: Option<AppError>,
    warnings: Vec<(Warning, String)>,
    next_retry: Option<Instant>,
    recording: Option<Recording>,
    black_warned: bool,
    lost_audio: HashSet<String>,
    last_source_name: String,
}

struct Inner {
    app: AppHandle,
    buffer: Arc<ReplayBuffer>,
    caps: Arc<CapabilityCache>,
    paths: AppPaths,
    state: Mutex<State>,
    meters: AtomicBool,
    shutting_down: AtomicBool,
    last_save: Mutex<Option<LastSave>>,
    /// Called with every published status (tray, overlay; see [`Engine::on_status`]).
    status_listeners: Mutex<Vec<StatusListener>>,
    /// Called when the engine stops the buffer on its own (see [`Engine::on_alert`]).
    alert_listeners: Mutex<Vec<AlertListener>>,
    /// Called with every recording that ended, however it ended.
    recording_listeners: Mutex<Vec<RecordingListener>>,
}

type StatusListener = Box<dyn Fn(&BufferStatus) + Send + Sync>;
type AlertListener = Box<dyn Fn(&str, &str) + Send + Sync>;
type RecordingListener = Box<dyn Fn(&AppResult<PathBuf>) + Send + Sync>;

#[derive(Clone)]
pub struct Engine {
    inner: Arc<Inner>,
}

const RETRY_INTERVAL: Duration = Duration::from_secs(3);

/// Settings changes that require a new capture session (vs. live updates).
pub fn restart_required(old: &Settings, new: &Settings) -> bool {
    session_settings(old) != session_settings(new)
}

/// What a running session is built from: the capture, audio and advanced
/// settings, minus the ones that apply live. A new setting restarts the
/// buffer unless it is cleared here.
fn session_settings(s: &Settings) -> (CaptureSettings, AudioSettings, AdvancedSettings) {
    let mut capture = s.capture.clone();
    capture.buffer_seconds = 0;
    capture.buffer_max_mb = None;
    capture.buffer_only_in_games = false;
    let mut audio = s.audio.clone();
    // Unchecked devices kept in the list only remember their settings.
    audio.tracks.retain(|t| t.enabled);
    for t in &mut audio.tracks {
        t.device_name = None;
        t.muted = false;
        t.volume = 0.0;
        t.gain_db = 0.0;
        t.mono = false;
        t.noise_suppression = false;
    }
    let mut advanced = s.advanced.clone();
    advanced.log_level = LogLevel::default();
    (capture, audio, advanced)
}

fn limits_for(s: &Settings) -> Limits {
    Limits {
        // Keep one extra keyframe interval so a full-length save is always possible,
        // and the "Make it longer" window so a second save can reach back to the
        // first one's start.
        target_us: i64::from(
            s.capture.buffer_seconds
                + s.capture.keyframe_interval_sec
                + if s.saving.extend_on_resave {
                    crate::limits::limits().saving.extend_window_secs
                } else {
                    0
                },
        ) * 1_000_000,
        max_bytes: s
            .capture
            .buffer_max_mb
            .map(|mb| u64::from(mb) * 1024 * 1024),
    }
}

fn physical_ram() -> u64 {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut m = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: valid, sized struct.
    if unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() {
        m.ullTotalPhys
    } else {
        8 << 30
    }
}

/// Resolves the configured capture target to a concrete display/window.
fn resolve_target(s: &Settings) -> AppResult<(TargetSpec, String, bool)> {
    let c = &s.capture;
    match c.mode {
        CaptureMode::Monitor => {
            let m = enumerate::find_monitor(c.monitor_id.as_deref())
                .ok_or_else(|| AppError::new(ErrorCode::Capture, "no display found"))?;
            let name = m.info.name.clone();
            Ok((
                TargetSpec::Monitor {
                    monitor: m.handle.0 as isize,
                    name: name.clone(),
                    refresh: m.info.refresh_hz,
                },
                name,
                m.info.hdr,
            ))
        }
        CaptureMode::Region => {
            let r = c
                .region
                .as_ref()
                .ok_or_else(|| AppError::invalid("capture.region", "no region selected"))?;
            let m = enumerate::find_monitor(Some(&r.monitor_id))
                .filter(|m| m.info.id == r.monitor_id)
                .ok_or_else(|| {
                    AppError::new(
                        ErrorCode::Capture,
                        "the display for the selected region is not connected",
                    )
                })?;
            let name = format!("{} (region)", m.info.name);
            Ok((
                TargetSpec::Region {
                    monitor: m.handle.0 as isize,
                    name: name.clone(),
                    refresh: m.info.refresh_hz,
                    rect: Rect {
                        x: r.x.max(0) as u32,
                        y: r.y.max(0) as u32,
                        w: r.width,
                        h: r.height,
                    },
                },
                name,
                m.info.hdr,
            ))
        }
        CaptureMode::Window => {
            let w = c
                .window
                .as_ref()
                .ok_or_else(|| AppError::invalid("capture.window", "no window selected"))?;
            let (hwnd, info) = enumerate::find_window(w).ok_or_else(|| {
                AppError::new(
                    ErrorCode::Capture,
                    format!("waiting for \"{}\" ({})", w.title, w.exe),
                )
                .with_hint("Capture starts automatically when the window appears.")
            })?;
            let mon = enumerate::monitor_for_window(hwnd);
            let refresh = mon
                .as_ref()
                .map_or(crate::capture::FALLBACK_REFRESH_HZ, |m| m.info.refresh_hz);
            let hdr = mon.is_some_and(|m| m.info.hdr);
            let name = if info.title.is_empty() {
                info.exe.clone()
            } else {
                info.title.clone()
            };
            Ok((
                TargetSpec::Window {
                    hwnd: hwnd.0 as isize,
                    title: name.clone(),
                    refresh,
                },
                name,
                hdr,
            ))
        }
    }
}

impl Engine {
    pub fn new(
        app: AppHandle,
        caps: Arc<CapabilityCache>,
        paths: AppPaths,
        settings: Settings,
    ) -> Self {
        let limits = limits_for(&settings);
        let inner = Arc::new(Inner {
            app,
            buffer: Arc::new(ReplayBuffer::new(limits, Storage::Memory)),
            caps,
            paths,
            state: Mutex::new(State {
                phase: BufferState::Stopped,
                want_running: false,
                starting: false,
                session: None,
                settings,
                error: None,
                warnings: Vec::new(),
                next_retry: None,
                recording: None,
                black_warned: false,
                lost_audio: HashSet::new(),
                last_source_name: String::new(),
            }),
            meters: AtomicBool::new(false),
            shutting_down: AtomicBool::new(false),
            last_save: Mutex::new(None),
            status_listeners: Mutex::new(Vec::new()),
            alert_listeners: Mutex::new(Vec::new()),
            recording_listeners: Mutex::new(Vec::new()),
        });
        let engine = Self { inner };
        engine.clean_stale_buffers();
        let sup = engine.clone();
        std::thread::Builder::new()
            .name("vido-supervisor".into())
            .spawn(move || sup.supervise())
            .expect("spawn supervisor");
        let house = engine.clone();
        std::thread::Builder::new()
            .name("vido-housekeeping".into())
            .spawn(move || house.housekeeping())
            .expect("spawn housekeeping");
        engine
    }

    /// Every few seconds: stops the buffer when the disk runs low, and starts or
    /// stops it for "Only buffer while a game runs". Its own thread, because
    /// starting the buffer can take a while and the supervisor must keep ticking.
    fn housekeeping(&self) {
        let mut games = game_buffer::GameBuffer::default();
        loop {
            std::thread::sleep(Duration::from_secs(3));
            if self.inner.shutting_down.load(Ordering::SeqCst) {
                return;
            }
            crate::util::catch_panic("engine housekeeping", || {
                if let Some(why) = self.check_disk() {
                    for f in self.inner.alert_listeners.lock().iter() {
                        f("Buffer stopped", &why);
                    }
                }
                games.tick(self);
            });
        }
    }

    /// Why the buffer can't run for lack of space: less than `MIN_FREE_BYTES` on
    /// the clips folder's drive or the buffer cache's drive.
    pub fn low_disk(&self) -> Option<String> {
        let s = self.inner.state.lock().settings.clone();
        let dirs = [
            self.inner.paths.output_dir(&s),
            self.inner.paths.buffer_dir(&s),
        ];
        dirs.iter().find_map(|d| {
            let (free, _) = crate::win::disk_space(d)?;
            (free < MIN_FREE_BYTES).then(|| low_disk_message(d, free))
        })
    }

    /// Stops the buffer (and a recording) when space runs low; `Some(why)` when
    /// it did. Called every few seconds while buffering.
    pub fn check_disk(&self) -> Option<String> {
        if self.status().state == BufferState::Stopped {
            return None;
        }
        let msg = self.low_disk()?;
        tracing::warn!("{msg}: stopping the buffer");
        self.stop();
        self.set_low_disk_warning(Some(&msg));
        Some(msg)
    }

    fn set_low_disk_warning(&self, msg: Option<&str>) {
        let changed = set_warning(
            &mut self.inner.state.lock().warnings,
            Warning::LowDisk,
            msg.map(|m| format!("{m}. Buffering is off until there is more room.")),
        );
        if changed {
            self.emit_status();
        }
    }

    fn clean_stale_buffers(&self) {
        let s = self.inner.state.lock().settings.clone();
        let root = self.inner.paths.buffer_dir(&s);
        // A linked `buffer` folder could aim the deletes below at other folders.
        if crate::util::is_link(&root) {
            tracing::warn!("{} is a link: stale buffers not cleaned", root.display());
            return;
        }
        if root.is_dir() {
            if let Ok(rd) = std::fs::read_dir(&root) {
                // Only session folders Vido made (named by their epoch number):
                // anything else in a user-chosen cache folder is left alone.
                for e in rd.flatten() {
                    let name = e.file_name().to_string_lossy().into_owned();
                    let ours = !name.is_empty() && name.bytes().all(|b| b.is_ascii_digit());
                    if ours && e.file_type().is_ok_and(|t| t.is_dir()) {
                        let _ = std::fs::remove_dir_all(e.path());
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // Lifecycle
    // ------------------------------------------------------------------

    pub fn start(&self) -> AppResult<BufferStatus> {
        if let Some(msg) = self.low_disk() {
            self.set_low_disk_warning(Some(&msg));
            return Err(AppError::new(ErrorCode::Io, msg)
                .with_hint("Free up space or pick another clips folder, then start the buffer."));
        }
        self.set_low_disk_warning(None);
        {
            let mut st = self.inner.state.lock();
            st.want_running = true;
            if st.session.is_some() || st.starting {
                drop(st);
                return Ok(self.status());
            }
        }
        let r = self.start_session();
        self.emit_status();
        r.map(|()| self.status())
    }

    /// Builds a session outside the state lock (it takes a few hundred ms).
    fn start_session(&self) -> AppResult<()> {
        let settings = {
            let mut st = self.inner.state.lock();
            if st.starting || st.session.is_some() {
                return Ok(());
            }
            st.starting = true;
            st.phase = BufferState::Starting;
            st.settings.clone()
        };
        self.emit_status();
        let result = self.build_session(&settings);
        let mut st = self.inner.state.lock();
        st.starting = false;
        match result {
            Ok(session) => {
                if !st.want_running {
                    // Stopped while starting.
                    drop(st);
                    drop(session);
                    self.inner.buffer.clear();
                    return Ok(());
                }
                tracing::info!("replay buffer running: {}", session.source_name);
                st.last_source_name = session.source_name.clone();
                st.session = Some(session);
                st.phase = BufferState::Buffering;
                st.error = None;
                st.next_retry = None;
                st.black_warned = false;
                st.lost_audio.clear();
                st.warnings.retain(|(k, _)| *k == Warning::Hdr);
                Ok(())
            }
            Err(e) => {
                let retryable = matches!(e.code, ErrorCode::Capture | ErrorCode::Audio);
                st.phase = if retryable {
                    BufferState::Waiting
                } else {
                    BufferState::Error
                };
                st.next_retry = retryable.then(|| Instant::now() + RETRY_INTERVAL);
                let first_time =
                    st.error.as_ref().map(|x| x.message.clone()) != Some(e.message.clone());
                st.error = Some(e.clone());
                drop(st);
                if first_time {
                    events::issue(
                        &self.inner.app,
                        CaptureIssue::from_error("start-failed", &e),
                    );
                }
                Err(e)
            }
        }
    }

    fn build_session(&self, s: &Settings) -> AppResult<Session> {
        let (target, source_name, hdr) = resolve_target(s)?;
        {
            set_warning(
                &mut self.inner.state.lock().warnings,
                Warning::Hdr,
                hdr.then(|| {
                    "HDR is on for this display; Vido records in SDR, so colours may look different."
                        .into()
                }),
            );
        }
        let clock = Arc::new(SessionClock::new());
        let buffer = self.inner.buffer.clone();
        let tracks: Vec<_> = s
            .audio
            .tracks
            .iter()
            .filter(|t| t.enabled)
            .cloned()
            .collect();
        let audio = AudioEngine::start(
            AudioEngineConfig {
                sample_rate: s.audio.sample_rate,
                codec: s.audio.codec,
                bitrate_kbps: s.audio.bitrate_kbps,
                tracks,
                mixed: s.audio.mixed_track,
                separate: s.audio.separate_tracks,
            },
            clock.clone(),
            buffer.clone(),
            crate::buffer::FIRST_AUDIO_STREAM,
        )?;
        let caps = self.inner.caps.cached();
        let mut video = VideoPipeline::start(
            VideoConfig {
                target,
                capture: s.capture.clone(),
                advanced: s.advanced.clone(),
                caps,
            },
            clock.clone(),
            buffer.clone(),
            crate::buffer::VIDEO_STREAM,
        )?;

        let info = &video.info;
        let mut streams = vec![StreamInfo {
            kind: StreamKind::Video,
            params: info.params.clone(),
            time_base: info.time_base,
            title: "Video".into(),
        }];
        for a in &audio.streams {
            streams.push(StreamInfo {
                kind: StreamKind::Audio,
                params: a.params.clone(),
                time_base: a.time_base,
                title: a.title.clone(),
            });
        }
        let epoch_id = crate::clips::now_ms();
        let epoch = Arc::new(Epoch {
            id: epoch_id,
            streams,
            width: info.width,
            height: info.height,
            fps: av::q2d(info.fps),
            encoder: info.encoder.clone(),
            video_codec: info.codec_name.clone(),
            source_name: source_name.clone(),
        });

        let total_kbps = info.bitrate_kbps + s.audio.bitrate_kbps * audio.streams.len() as u32;
        let estimated = estimate_buffer_bytes(s.capture.buffer_seconds, total_kbps);
        let disk_root = self.inner.paths.buffer_dir(s);
        // Footage is never written through a linked `buffer` folder.
        let disk_ok = !crate::util::is_link(&disk_root);
        if !disk_ok {
            tracing::warn!("{} is a link: buffering in memory", disk_root.display());
        }
        let use_memory = !disk_ok
            || match s.capture.buffer_storage {
                BufferStorage::Memory => true,
                BufferStorage::Disk => false,
                BufferStorage::Auto => auto_storage_is_memory(estimated, physical_ram()),
            };
        let (storage, kept_in) = if use_memory {
            (Storage::Memory, BufferStorage::Memory)
        } else {
            let dir = disk_root.join(epoch_id.to_string());
            (Storage::Disk(dir), BufferStorage::Disk)
        };
        tracing::info!(
            "buffer: {} s, ~{} MB estimated, {kept_in:?} storage",
            s.capture.buffer_seconds,
            estimated / 1_000_000,
        );
        buffer.begin_epoch(epoch, storage, limits_for(s))?;
        video.go();
        let mut audio = audio;
        audio.go();
        Ok(Session {
            clock,
            video,
            audio,
            source_name,
            storage: kept_in,
        })
    }

    /// Stops capturing. Buffered material is discarded.
    pub fn stop(&self) -> BufferStatus {
        let (session, rec) = {
            let mut st = self.inner.state.lock();
            st.want_running = false;
            st.phase = BufferState::Stopped;
            st.error = None;
            st.next_retry = None;
            (st.session.take(), st.recording.take())
        };
        if let Some(r) = rec {
            self.finish_recording(r);
        }
        if let Some(s) = session {
            drop(s.video);
            drop(s.audio);
        }
        self.inner.buffer.clear();
        self.emit_status();
        self.status()
    }

    pub fn pause(&self) -> AppResult<BufferStatus> {
        {
            let mut st = self.inner.state.lock();
            let s = st.session.as_ref().ok_or_else(|| {
                AppError::new(ErrorCode::NotRunning, "the replay buffer is not running")
            })?;
            s.clock.pause();
            st.phase = BufferState::Paused;
        }
        self.emit_status();
        Ok(self.status())
    }

    pub fn resume(&self) -> AppResult<BufferStatus> {
        let start = {
            let mut st = self.inner.state.lock();
            match st.session.as_ref() {
                Some(s) => {
                    s.clock.resume();
                    st.phase = BufferState::Buffering;
                    false
                }
                None => true,
            }
        };
        if start {
            return self.start();
        }
        self.emit_status();
        Ok(self.status())
    }

    pub fn toggle_pause(&self) -> AppResult<BufferStatus> {
        let phase = self.inner.state.lock().phase;
        match phase {
            BufferState::Paused => self.resume(),
            BufferState::Buffering => self.pause(),
            _ => self.start(),
        }
    }

    pub fn shutdown(&self) {
        self.inner.shutting_down.store(true, Ordering::SeqCst);
        self.stop();
    }

    // ------------------------------------------------------------------
    // Settings
    // ------------------------------------------------------------------

    pub fn apply_settings(&self, new: &Settings) {
        let (old, running) = {
            let mut st = self.inner.state.lock();
            let old = std::mem::replace(&mut st.settings, new.clone());
            (old, st.want_running)
        };
        self.inner.buffer.set_limits(limits_for(new));
        if restart_required(&old, new) {
            if running {
                tracing::info!("capture settings changed; restarting the replay buffer");
                self.stop();
                let _ = self.start();
            }
        } else if let Some(s) = self.inner.state.lock().session.as_ref() {
            s.audio.update_tracks(&new.audio.tracks);
        }
    }

    pub fn settings(&self) -> Settings {
        self.inner.state.lock().settings.clone()
    }

    pub fn on_device_event(&self, ev: &DeviceEvent) {
        if let Some(s) = self.inner.state.lock().session.as_ref() {
            s.audio.on_device_event(ev);
        }
    }

    pub fn set_meters(&self, on: bool) {
        self.inner.meters.store(on, Ordering::SeqCst);
    }

    // ------------------------------------------------------------------
    // Saving / recording
    // ------------------------------------------------------------------

    /// Saves everything in the buffer: the last `capture.bufferSeconds` (from the keyframe
    /// at or before that point), or all of it if less is buffered. Blocks up to ~1 s.
    /// With re-encode-on-save the file goes to [`AppPaths::staging_dir`]. A clip of
    /// `game` goes into that game's folder (when game folders are on).
    pub fn save_clip(&self, game: Option<&str>) -> AppResult<SavedClip> {
        let (settings, end_us, source) = {
            let st = self.inner.state.lock();
            if self.inner.buffer.epoch().is_none() {
                return Err(AppError::new(
                    ErrorCode::NotRunning,
                    "the replay buffer is not running",
                )
                .with_hint("Start the buffer from the tray menu or the main window."));
            }
            let end = match (&st.session, st.phase) {
                (Some(s), BufferState::Buffering) => {
                    s.clock.media_now_hns() / crate::buffer::clock::HNS_PER_US
                }
                _ => self.inner.buffer.stats().newest_us,
            };
            (st.settings.clone(), end, st.last_source_name.clone())
        };
        // The buffer holds a little extra (keyframe margin, whole segments); the clip is
        // the configured length, or - for a second save soon after the last one
        // ("Make it longer") - everything since that clip's start.
        let end = self.inner.buffer.wait_for_streams(end_us);
        let epoch = self.inner.buffer.epoch().map(|e| e.id);
        let window =
            Duration::from_secs(u64::from(crate::limits::limits().saving.extend_window_secs));
        let extend_from = self.inner.last_save.lock().as_ref().and_then(|l| {
            (settings.saving.extend_on_resave && Some(l.epoch) == epoch && l.at.elapsed() <= window)
                .then_some(l.start_us)
        });
        let dur_us = match extend_from {
            Some(start) => end - start,
            None => i64::from(settings.capture.buffer_seconds) * 1_000_000,
        };
        let snap = self.inner.buffer.snapshot(dur_us, end)?;
        let staged = settings.saving.save_mode == SaveMode::Reencode;
        let dir = if staged {
            self.inner.paths.staging_dir(&settings)
        } else {
            self.inner.paths.output_dir(&settings)
        };
        let dir = Self::game_dir(&settings, dir, game);
        std::fs::create_dir_all(&dir).map_err(|e| {
            AppError::new(
                ErrorCode::Io,
                format!("cannot create the clips folder: {e}"),
            )
            .with_hint("Choose another output folder in Settings → Saving.")
        })?;
        let secs = (snap.duration_us() as f64 / 1e6).round() as u32;
        let name = crate::util::render_filename(
            &settings.saving.filename_template,
            chrono::Local::now(),
            &source,
            game,
            secs,
        );
        let path = crate::util::unique_path(&dir, &name, settings.saving.container.extension());
        let started = Instant::now();
        let written = write_snapshot(&snap, &path, settings.saving.container, None)?;
        tracing::info!(
            "saved {} ({:.1} s, {} KB) in {} ms",
            written.path.display(),
            written.duration_sec,
            written.size_bytes / 1024,
            started.elapsed().as_millis()
        );
        // The next save may extend this one: it starts where this clip starts
        // (an extended clip keeps the original start).
        if let Some(epoch) = epoch {
            *self.inner.last_save.lock() = Some(LastSave {
                epoch,
                start_us: extend_from.unwrap_or(snap.start_us),
                at: Instant::now(),
            });
        }
        Ok(SavedClip {
            path: written.path.to_string_lossy().into_owned(),
            duration_sec: written.duration_sec,
            size_bytes: written.size_bytes,
            extended: extend_from.is_some(),
            staged,
        })
    }

    pub fn is_recording(&self) -> bool {
        self.inner.state.lock().recording.is_some()
    }

    /// `dir\<game>` when game folders are on and a game was detected, else `dir`.
    pub fn game_dir(settings: &Settings, dir: PathBuf, game: Option<&str>) -> PathBuf {
        match game {
            Some(g) if settings.saving.game_folders => {
                dir.join(crate::util::sanitize_component(g, 80))
            }
            _ => dir,
        }
    }

    /// Starts or stops manual recording (into `game`'s folder); `true` when it
    /// started. A stopped recording goes to [`Self::on_recording_finished`].
    pub fn toggle_recording(&self, game: Option<&str>) -> AppResult<bool> {
        let existing = self.inner.state.lock().recording.take();
        if let Some(r) = existing {
            self.finish_recording(r);
            self.emit_status();
            return Ok(false);
        }
        let settings = {
            let st = self.inner.state.lock();
            if st.session.is_none() {
                return Err(AppError::new(
                    ErrorCode::NotRunning,
                    "start the replay buffer to record",
                ));
            }
            st.settings.clone()
        };
        let dir = Self::game_dir(&settings, self.inner.paths.output_dir(&settings), game);
        std::fs::create_dir_all(&dir)?;
        let source = self.inner.state.lock().last_source_name.clone();
        let name = crate::util::render_filename(
            &settings.saving.filename_template,
            chrono::Local::now(),
            &source,
            game,
            0,
        );
        let path = crate::util::unique_path(
            &dir,
            &format!("{name}_rec"),
            settings.saving.container.extension(),
        );
        let rec = Recording::start(&self.inner.buffer, path, settings.saving.container)?;
        self.inner.state.lock().recording = Some(rec);
        self.emit_status();
        Ok(true)
    }

    fn finish_recording(&self, r: Recording) {
        let out = r.stop();
        match &out {
            Ok(p) => tracing::info!("recording saved: {}", p.display()),
            Err(e) => tracing::error!("recording failed: {}", e.message),
        }
        for f in self.inner.recording_listeners.lock().iter() {
            f(&out);
        }
    }

    // ------------------------------------------------------------------
    // Status
    // ------------------------------------------------------------------

    pub fn status(&self) -> BufferStatus {
        let st = self.inner.state.lock();
        let stats = self.inner.buffer.stats();
        let mut status = BufferStatus {
            state: st.phase,
            buffered_seconds: (stats.duration_us as f64 / 1e6)
                .min(f64::from(st.settings.capture.buffer_seconds)),
            target_seconds: st.settings.capture.buffer_seconds,
            size_bytes: stats.bytes,
            can_save: self.inner.buffer.epoch().is_some() && stats.duration_us > 0,
            storage: BufferStorage::Memory,
            source: None,
            capture_api: None,
            encoder: None,
            zero_copy: false,
            width: 0,
            height: 0,
            fps: 0.0,
            video_bitrate_kbps: 0,
            dropped_frames: 0,
            audio: Vec::new(),
            recording: st.recording.as_ref().map(|r| RecordingStatus {
                elapsed_seconds: r.elapsed().as_secs_f64(),
                path: r.final_path.to_string_lossy().into_owned(),
            }),
            warnings: st.warnings.iter().map(|(_, m)| m.clone()).collect(),
            error: st.error.clone(),
        };
        if let Some(s) = &st.session {
            let i = &s.video.info;
            status.storage = s.storage;
            status.source = Some(s.source_name.clone());
            status.capture_api = Some(i.capture_api.into());
            status.encoder = Some(i.encoder.clone());
            status.zero_copy = i.zero_copy;
            status.width = i.width;
            status.height = i.height;
            status.fps = (av::q2d(i.fps) * 100.0).round() / 100.0;
            status.video_bitrate_kbps = i.bitrate_kbps;
            status.dropped_frames = s.video.dropped_frames();
            status.audio = s.audio.statuses();
        }
        status
    }

    /// Publishes the current status: to the listeners, then to the windows.
    pub fn emit_status(&self) {
        let s = self.status();
        for f in self.inner.status_listeners.lock().iter() {
            f(&s);
        }
        events::emit(&self.inner.app, events::BUFFER_STATUS, s);
    }

    /// Calls `f` with every status the engine publishes.
    pub fn on_status(&self, f: impl Fn(&BufferStatus) + Send + Sync + 'static) {
        self.inner.status_listeners.lock().push(Box::new(f));
    }

    /// Calls `f` with every recording that ended: stopped by the user, by the
    /// engine stopping, or by the buffer restarting.
    pub fn on_recording_finished(&self, f: impl Fn(&AppResult<PathBuf>) + Send + Sync + 'static) {
        self.inner.recording_listeners.lock().push(Box::new(f));
    }

    /// Calls `f(title, detail)` when the engine stops the buffer on its own
    /// (e.g. the disk ran low), for a popup.
    pub fn on_alert(&self, f: impl Fn(&str, &str) + Send + Sync + 'static) {
        self.inner.alert_listeners.lock().push(Box::new(f));
    }

    // ------------------------------------------------------------------
    // Supervisor
    // ------------------------------------------------------------------

    fn supervise(&self) {
        let mut tick: u64 = 0;
        loop {
            std::thread::sleep(Duration::from_millis(66));
            if self.inner.shutting_down.load(Ordering::SeqCst) {
                return;
            }
            tick += 1;
            if self.inner.meters.load(Ordering::Relaxed) {
                let levels = self
                    .inner
                    .state
                    .lock()
                    .session
                    .as_ref()
                    .map(|s| s.audio.take_levels());
                if let Some(l) = levels {
                    events::emit(&self.inner.app, events::AUDIO_LEVELS, l);
                }
            }
            if tick % 4 == 0 {
                self.check_health();
            }
            if tick % 15 == 0 {
                self.emit_status();
            }
        }
    }

    fn check_health(&self) {
        let app = &self.inner.app;
        let mut issues = Vec::new();
        let mut lost_session = None;
        let mut retry = false;
        let mut ended_recording = None;
        {
            let mut guard = self.inner.state.lock();
            // Reborrow so disjoint fields (session vs. warnings/phase) can be used together.
            let st = &mut *guard;
            let video_lost = st.session.as_ref().is_some_and(|s| s.video.is_finished());
            if video_lost {
                let s = st.session.take().expect("checked");
                let err = s
                    .video
                    .take_failure()
                    .unwrap_or_else(|| AppError::new(ErrorCode::Capture, "capture stopped"));
                lost_session = Some(s);
                st.phase = BufferState::Waiting;
                st.next_retry = Some(Instant::now() + RETRY_INTERVAL);
                issues.push(CaptureIssue::from_error("source-lost", &err).hint(
                    err.hint.clone().unwrap_or_else(|| {
                        "Buffering resumes automatically when the source is back. Already buffered video can still be saved.".into()
                    }),
                ));
                st.error = Some(err);
            } else if let Some(s) = st.session.as_ref() {
                {
                    // Black frames (exclusive fullscreen, protected content, minimized window).
                    let black = s.video.shows_black();
                    if black && !st.black_warned {
                        st.black_warned = true;
                        let msg = "The captured image has been black for several seconds.";
                        set_warning(&mut st.warnings, Warning::BlackFrames, Some(msg.into()));
                        issues.push(
                            CaptureIssue::new(Severity::Warning, "black-frames", msg).hint(
                                "Games in exclusive fullscreen cannot be captured by Windows' capture APIs. \
                                 Switch the game to borderless or windowed mode.",
                            ),
                        );
                    } else if !black && st.black_warned {
                        st.black_warned = false;
                        set_warning(&mut st.warnings, Warning::BlackFrames, None);
                    }
                    let statuses = s.audio.statuses();
                    for a in statuses {
                        let lost = a.state == SourceState::Lost;
                        if lost && st.lost_audio.insert(a.id.clone()) {
                            issues.push(
                                CaptureIssue::new(
                                    Severity::Warning,
                                    "audio-device-lost",
                                    format!(
                                        "\"{}\" is unavailable; recording silence on that track.",
                                        a.name
                                    ),
                                )
                                .hint("Vido switches back automatically when the device returns."),
                            );
                        } else if !lost {
                            st.lost_audio.remove(&a.id);
                        }
                    }
                    if let Some(e) = s.audio.take_failure() {
                        issues.push(CaptureIssue::from_error("audio-failed", &e));
                    }
                }
            } else if st.want_running
                && !st.starting
                && matches!(st.phase, BufferState::Waiting | BufferState::Error)
                && st.next_retry.is_some_and(|t| Instant::now() >= t)
            {
                st.next_retry = Some(Instant::now() + RETRY_INTERVAL);
                retry = true;
            }
            // The recorder ends on its own when the buffer restarts.
            if st.recording.as_ref().is_some_and(Recording::is_finished) {
                ended_recording = st.recording.take();
            }
        }
        if let Some(r) = ended_recording {
            self.finish_recording(r);
            self.emit_status();
        }
        if let Some(e) = self.inner.buffer.take_write_error() {
            issues.push(
                CaptureIssue::new(Severity::Error, "buffer-write", e)
                    .hint("Check free space in the cache folder (Settings → Advanced)."),
            );
        }
        if let Some(s) = lost_session {
            // Keep the buffered epoch so it can still be saved; just stop the threads.
            drop(s.audio);
            drop(s.video);
            self.emit_status();
        }
        for i in issues {
            events::issue(app, i);
        }
        if retry {
            // Silently retry (errors were reported the first time).
            let _ = self.start_session();
            self.emit_status();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_disk_message_names_the_drive() {
        let m = low_disk_message(Path::new(r"D:\Clips\Vido"), 3 * 1024 * 1024 * 1024 + 1);
        assert!(m.contains("D:") && !m.contains("Clips"), "{m}");
        assert!(m.contains("3.0 GB"), "{m}");
    }

    #[test]
    fn restart_rules() {
        let a = Settings::default();
        let mut b = a.clone();
        b.audio.tracks[0].volume = 0.5;
        b.audio.tracks[0].muted = true;
        b.capture.buffer_seconds = 120;
        b.capture.buffer_max_mb = Some(8192);
        b.general.sound_on_save = false;
        b.hotkeys.save_clip = None;
        assert!(!restart_required(&a, &b), "live-updatable changes");

        let mut c = a.clone();
        c.capture.fps = 30;
        assert!(restart_required(&a, &c));
        let mut d = a.clone();
        d.audio.tracks[1].enabled = true;
        assert!(restart_required(&a, &d));
        // Settings of an unchecked device are only remembered.
        let mut f = a.clone();
        f.audio.tracks[1].name = "Headset".into();
        f.audio.tracks[1].device_id = Some("{headset}".into());
        assert!(!restart_required(&a, &f));
        let mut g = a.clone();
        g.audio.tracks[0].name = "Game".into();
        assert!(restart_required(&a, &g), "stream titles changed");
        let mut e = a.clone();
        e.advanced.encoder_options = "spatial_aq=1".into();
        assert!(restart_required(&a, &e));
    }

    #[test]
    fn limits_include_keyframe_margin() {
        let mut s = Settings::default();
        s.capture.buffer_seconds = 30;
        s.capture.keyframe_interval_sec = 2;
        s.capture.buffer_max_mb = Some(2048);
        s.saving.extend_on_resave = false;
        let plain = limits_for(&s);
        // A full-length save can still start on a keyframe.
        assert!(plain.target_us >= 32_000_000, "{}", plain.target_us);
        assert_eq!(plain.max_bytes, Some(2048 * 1024 * 1024));
        // "Make it longer" keeps its window as well, so a second save can reach
        // back to the first one's start.
        s.saving.extend_on_resave = true;
        let window = i64::from(crate::limits::limits().saving.extend_window_secs) * 1_000_000;
        assert!(limits_for(&s).target_us >= plain.target_us + window);
        s.capture.buffer_max_mb = None;
        assert_eq!(limits_for(&s).max_bytes, None);
    }
}
