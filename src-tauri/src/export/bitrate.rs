//! Bitrate and size estimation for exports (pure functions, unit-tested).

use crate::settings::VideoCodec;

/// Container overhead allowance (MP4/MKV index, headers, interleaving).
pub const CONTAINER_OVERHEAD: f64 = 0.02;
/// Aim a little below the target so single-pass hardware encoders still fit.
pub const TARGET_SAFETY: f64 = 0.96;
pub const MIN_VIDEO_KBPS: u32 = 100;

/// Video bitrate (kbps) so the whole file lands at `target_mb`.
/// `audio_kbps` is the total bitrate of all output audio tracks.
pub fn bitrate_for_target_size(target_mb: f64, duration_s: f64, audio_kbps: u32) -> u32 {
    if duration_s <= 0.0 || target_mb <= 0.0 {
        return MIN_VIDEO_KBPS;
    }
    let total_kbits =
        target_mb * 1_000_000.0 * 8.0 / 1000.0 * TARGET_SAFETY * (1.0 - CONTAINER_OVERHEAD);
    let total_kbps = total_kbits / duration_s;
    let video = total_kbps - f64::from(audio_kbps);
    (video.floor() as i64).max(i64::from(MIN_VIDEO_KBPS)) as u32
}

/// Expected file size in bytes for given bitrates and duration.
pub fn estimate_bytes(video_kbps: u32, audio_kbps: u32, duration_s: f64) -> u64 {
    let kbits = f64::from(video_kbps + audio_kbps) * duration_s.max(0.0);
    (kbits * 1000.0 / 8.0 * (1.0 + CONTAINER_OVERHEAD)) as u64
}

/// Rough average bitrate a constant-quality encode will produce. Only used to
/// show an estimate ("~"), so it errs on the high side.
pub fn estimate_quality_kbps(
    codec: VideoCodec,
    quality: u32,
    width: u32,
    height: u32,
    fps: f64,
) -> u32 {
    // Bits per pixel at quality 23 for H.264 game footage; each +6 halves the size.
    let base_bpp = match codec {
        VideoCodec::H264 => 0.10,
        VideoCodec::Hevc => 0.07,
        VideoCodec::Av1 => 0.06,
    };
    let bpp = base_bpp * 2f64.powf((23.0 - f64::from(quality)) / 6.0);
    let fps_eff = 30.0 * (fps.max(1.0) / 30.0).powf(0.75);
    let kbps = f64::from(width) * f64::from(height) * fps_eff * bpp / 1000.0;
    kbps.round().clamp(50.0, 400_000.0) as u32
}

/// True if the bitrate is so low for the resolution that the result will look
/// blocky; the UI then suggests downscaling.
pub fn is_starved(video_kbps: u32, width: u32, height: u32, fps: f64) -> bool {
    let bpp = f64::from(video_kbps) * 1000.0
        / (f64::from(width.max(1)) * f64::from(height.max(1)) * fps.max(1.0));
    bpp < 0.02
}

/// Next bitrate after an attempt overshot the target (scaled by the miss, with margin).
pub fn corrected_bitrate(previous_kbps: u32, target_bytes: u64, actual_bytes: u64) -> u32 {
    if actual_bytes == 0 {
        return previous_kbps;
    }
    let ratio = target_bytes as f64 / actual_bytes as f64;
    ((f64::from(previous_kbps) * ratio * 0.95).floor() as u32).max(MIN_VIDEO_KBPS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_size_bitrate_fits_the_target() {
        for (mb, secs, audio) in [(20.0, 30.0, 128), (8.0, 60.0, 96), (50.0, 5.0, 320)] {
            let v = bitrate_for_target_size(mb, secs, audio);
            assert!(v > MIN_VIDEO_KBPS, "{mb} MB / {secs} s");
            let bytes = estimate_bytes(v, audio, secs);
            assert!(
                bytes <= (mb * 1_000_000.0) as u64,
                "{mb} MB / {secs} s: {bytes}"
            );
            // ...without wasting much of it.
            assert!(
                bytes as f64 >= mb * 1_000_000.0 * 0.85,
                "{mb} MB / {secs} s: {bytes}"
            );
        }
        // Longer clips and more audio leave less for the video.
        assert!(
            bitrate_for_target_size(20.0, 60.0, 128) < bitrate_for_target_size(20.0, 30.0, 128)
        );
        assert!(
            bitrate_for_target_size(20.0, 30.0, 320) < bitrate_for_target_size(20.0, 30.0, 128)
        );
        // Impossible targets clamp to the minimum.
        assert_eq!(bitrate_for_target_size(0.5, 600.0, 320), MIN_VIDEO_KBPS);
        assert_eq!(bitrate_for_target_size(10.0, 0.0, 128), MIN_VIDEO_KBPS);
        assert_eq!(bitrate_for_target_size(0.0, 30.0, 128), MIN_VIDEO_KBPS);
    }

    #[test]
    fn size_estimate_covers_the_streams() {
        let raw = |kbps: u64, secs: u64| kbps * 1000 / 8 * secs;
        assert!(estimate_bytes(1000, 0, 8.0) >= raw(1000, 8));
        assert!(estimate_bytes(1000, 160, 8.0) >= raw(1160, 8));
        assert!(estimate_bytes(1000, 160, 16.0) > estimate_bytes(1000, 160, 8.0));
        assert_eq!(estimate_bytes(1000, 160, -1.0), 0);
    }

    #[test]
    fn quality_estimates_follow_quality_codec_and_size() {
        let est = |codec, q, w, h, fps| estimate_quality_kbps(codec, q, w, h, fps);
        let q23 = est(VideoCodec::H264, 23, 1920, 1080, 60.0);
        // Higher CRF-style numbers mean smaller files.
        assert!(est(VideoCodec::H264, 29, 1920, 1080, 60.0) < q23);
        assert!(est(VideoCodec::H264, 18, 1920, 1080, 60.0) > q23);
        // Newer codecs need less for the same quality.
        assert!(est(VideoCodec::Hevc, 23, 1920, 1080, 60.0) < q23);
        assert!(est(VideoCodec::Av1, 23, 1920, 1080, 60.0) < q23);
        // More pixels or frames cost more.
        assert!(est(VideoCodec::H264, 23, 2560, 1440, 60.0) > q23);
        assert!(est(VideoCodec::H264, 23, 1920, 1080, 30.0) < q23);
        // Tiny, very compressed outputs still get a usable bitrate.
        assert!(est(VideoCodec::Av1, 51, 16, 16, 1.0) > 0);
    }

    #[test]
    fn starvation_and_correction() {
        assert!(is_starved(300, 2560, 1440, 60.0));
        assert!(!is_starved(8000, 1920, 1080, 60.0));
        assert!(
            !is_starved(1000, 0, 0, 0.0),
            "degenerate sizes do not divide by zero"
        );
        // An overshoot lowers the bitrate by at least the miss.
        let next = corrected_bitrate(5000, 20_000_000, 22_000_000);
        assert!(next < 5000 * 20 / 22, "{next}");
        assert!(next > 5000 / 2, "{next}");
        assert_eq!(corrected_bitrate(5000, 20_000_000, 0), 5000);
        assert_eq!(corrected_bitrate(200, 1, 1_000_000), MIN_VIDEO_KBPS);
    }
}
