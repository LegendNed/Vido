//! Writing buffered packets into a clip file without re-encoding.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::av::{self, Muxer, Packet, StreamSpec};
use crate::buffer::{Epoch, OwnedPacket, Snapshot, StreamKind};
use crate::error::{AppError, AppResult, ErrorCode};
use crate::settings::Container;

pub struct WrittenClip {
    pub path: PathBuf,
    pub duration_sec: f64,
    pub size_bytes: u64,
}

/// Writes all packets of `snap` to `path` (stream copy). Timestamps are rebased
/// so the first video keyframe is at t = 0.
pub fn write_snapshot(
    snap: &Snapshot,
    path: &Path,
    container: Container,
    cancel: Option<&AtomicBool>,
) -> AppResult<WrittenClip> {
    let tmp = crate::work_files::partial(path);
    let result = write_inner(snap, &tmp, container, cancel);
    match result {
        Ok(()) => {
            std::fs::rename(&tmp, path)?;
            let size_bytes = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
            Ok(WrittenClip {
                path: path.to_path_buf(),
                duration_sec: snap.duration_us() as f64 / 1e6,
                size_bytes,
            })
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// Copies every stream of `input` into a new file/container without re-encoding.
pub fn remux_file(input: &Path, output: &Path, container: Container) -> AppResult<()> {
    let tmp = crate::work_files::partial(output);
    let r = (|| -> AppResult<()> {
        let mut dmx = av::Demuxer::open(input)?;
        let mut mux = Muxer::create(&tmp, container.ffmpeg_format())?;
        let mut params = Vec::new();
        for i in 0..dmx.nb_streams() {
            params.push((
                dmx.codec_params(i)?,
                dmx.stream_time_base(i),
                dmx.stream_title(i),
            ));
        }
        for (i, (p, tb, title)) in params.iter().enumerate() {
            mux.add_stream(StreamSpec {
                params: p,
                time_base: *tb,
                title: title.as_deref(),
                language: None,
                default: i <= 1,
            })?;
        }
        mux.set_metadata("encoder", "Vido");
        mux.write_header(container == Container::Mp4)?;
        let mut pkt = Packet::new();
        while dmx.read(&mut pkt)? {
            let s = pkt.stream_index();
            mux.write_packet(&mut pkt, s)?;
            pkt.unref();
        }
        mux.finish()
    })();
    match r {
        Ok(()) => {
            std::fs::rename(&tmp, output)?;
            Ok(())
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

fn write_inner(
    snap: &Snapshot,
    tmp: &Path,
    container: Container,
    cancel: Option<&AtomicBool>,
) -> AppResult<()> {
    let mut w = ClipWriter::create(
        tmp,
        container.ffmpeg_format(),
        container == Container::Mp4,
        &snap.epoch,
        snap.start_us,
    )?;
    for p in snap.packets() {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Err(AppError::new(ErrorCode::Cancelled, "cancelled"));
        }
        w.write(&p?)?;
    }
    w.finish()
}

/// Writes packets of one buffer epoch to a file without re-encoding, with
/// timestamps moved so that `start_us` (a video keyframe) is t = 0.
pub struct ClipWriter {
    mux: Muxer,
    epoch: Arc<Epoch>,
    /// `start_us` in each stream's time base.
    bases: Vec<i64>,
    wrote_video: bool,
}

impl ClipWriter {
    /// `faststart`: index at the front (MP4).
    pub fn create(
        path: &Path,
        format: &str,
        faststart: bool,
        epoch: &Arc<Epoch>,
        start_us: i64,
    ) -> AppResult<Self> {
        let mut mux = Muxer::create(path, format)?;
        let mut first_audio = true;
        for s in &epoch.streams {
            let default = match s.kind {
                StreamKind::Video => true,
                StreamKind::Audio => std::mem::replace(&mut first_audio, false),
            };
            mux.add_stream(StreamSpec {
                params: &s.params,
                time_base: s.time_base,
                title: Some(&s.title),
                language: None,
                default,
            })?;
        }
        mux.set_metadata("encoder", "Vido");
        mux.set_metadata("comment", &format!("Captured from {}", epoch.source_name));
        mux.write_header(faststart)?;
        let us = av::q(1, 1_000_000);
        let bases = epoch
            .streams
            .iter()
            .map(|s| av::rescale(start_us, us, s.time_base))
            .collect();
        Ok(Self {
            mux,
            epoch: epoch.clone(),
            bases,
            wrote_video: false,
        })
    }

    /// Writes `p`; packets from before the start are skipped.
    pub fn write(&mut self, p: &OwnedPacket) -> AppResult<()> {
        let idx = usize::from(p.stream);
        let base = self.bases[idx];
        let pts = p.pts - base;
        if pts < 0 {
            return Ok(());
        }
        let mut pkt = Packet::from_data(&p.data)?;
        pkt.set_pts(pts);
        pkt.set_dts((p.dts - base).min(pts));
        pkt.set_duration(p.duration);
        pkt.set_key(p.key);
        if self.epoch.streams[idx].kind == StreamKind::Video {
            self.wrote_video = true;
        }
        self.mux.write_packet(&mut pkt, idx)
    }

    /// Completes the file; fails when no video was written.
    pub fn finish(self) -> AppResult<()> {
        if !self.wrote_video {
            return Err(AppError::new(
                ErrorCode::BufferEmpty,
                "no video in the selected range",
            ));
        }
        self.mux.finish()
    }
}
