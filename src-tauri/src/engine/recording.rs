//! Manual recording: taps the live packet stream of the replay buffer.
//!
//! Recording writes to a Matroska file while running (a crash leaves a playable
//! file), then remuxes to the configured container on stop (no re-encode).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, RecvTimeoutError};

use crate::buffer::{OwnedPacket, ReplayBuffer, Snapshot};
use crate::error::{AppError, AppResult};
use crate::export::remux::{remux_file, ClipWriter};
use crate::settings::Container;

/// `stop_at` value while recording is running.
const RUNNING: i64 = i64::MAX;

pub struct Recording {
    /// Media time (µs) to end the recording at; `RUNNING` while recording.
    stop_at: Arc<AtomicI64>,
    thread: Option<JoinHandle<AppResult<PathBuf>>>,
    started: Instant,
    buffer: Arc<ReplayBuffer>,
    pub final_path: PathBuf,
}

impl Recording {
    pub fn start(
        buffer: &Arc<ReplayBuffer>,
        final_path: PathBuf,
        container: Container,
    ) -> AppResult<Self> {
        let (snap, rx) = buffer.tap()?;
        let stop_at = Arc::new(AtomicI64::new(RUNNING));
        let stop2 = stop_at.clone();
        let fp = final_path.clone();
        let buf = buffer.clone();
        let thread = std::thread::Builder::new()
            .name("vido-recording".into())
            .spawn(move || record(&buf, snap, rx, &fp, container, &stop2))
            .map_err(|e| AppError::internal(format!("spawn recorder: {e}")))?;
        tracing::info!("recording started → {}", final_path.display());
        Ok(Self {
            stop_at,
            thread: Some(thread),
            started: Instant::now(),
            buffer: buffer.clone(),
            final_path,
        })
    }

    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }

    pub fn is_finished(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// Cuts at the newest buffered frame: packets after it are dropped, and the
    /// recorder waits (briefly) until audio, which is encoded ~150 ms behind
    /// video, has caught up to it - so all tracks end together.
    fn request_stop(&self) {
        let end = self.buffer.stats().newest_us;
        let _ = self
            .stop_at
            .compare_exchange(RUNNING, end, Ordering::SeqCst, Ordering::SeqCst);
    }

    /// Stops and finalizes; returns the written file.
    pub fn stop(mut self) -> AppResult<PathBuf> {
        self.request_stop();
        match self.thread.take().map(JoinHandle::join) {
            Some(Ok(r)) => r,
            Some(Err(_)) => Err(AppError::internal("the recorder crashed (see log)")),
            None => Err(AppError::internal("recording already stopped")),
        }
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        self.request_stop();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn record(
    buffer: &ReplayBuffer,
    snap: Snapshot,
    rx: Receiver<OwnedPacket>,
    final_path: &Path,
    container: Container,
    stop_at: &AtomicI64,
) -> AppResult<PathBuf> {
    let tmp = crate::work_files::recording(final_path);
    let mut w = ClipWriter::create(&tmp, "matroska", false, &snap.epoch, snap.start_us)?;
    for p in snap.packets() {
        w.write(&p?)?;
    }
    drop(snap);
    while stop_at.load(Ordering::SeqCst) == RUNNING {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(p) => w.write(&p)?,
            Err(RecvTimeoutError::Timeout) => {}
            // Buffer restarted (new epoch) or stopped.
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    let end = stop_at.load(Ordering::SeqCst);
    if end != RUNNING {
        // Audio lags video: let every stream reach the cut, then take what came.
        let end = buffer.wait_for_streams(end);
        for p in rx.try_iter().filter(|p| p.ts_us <= end) {
            w.write(&p)?;
        }
    }
    w.finish()?;
    if container == Container::Mkv {
        std::fs::rename(&tmp, final_path)?;
        return Ok(final_path.to_path_buf());
    }
    match remux_file(&tmp, final_path, container) {
        Ok(()) => {
            let _ = std::fs::remove_file(&tmp);
            Ok(final_path.to_path_buf())
        }
        Err(e) => {
            tracing::warn!(
                "recording remux failed ({}); keeping {}",
                e.message,
                tmp.display()
            );
            let mkv = final_path.with_extension("mkv");
            std::fs::rename(&tmp, &mkv)?;
            Ok(mkv)
        }
    }
}
