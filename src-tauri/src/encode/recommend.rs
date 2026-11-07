//! The first-run recording quality suggestion, from what the PC has.

use serde::Serialize;
use ts_rs::TS;

/// A recording quality the PC is suggested to use (first run).
#[derive(Serialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum QualityTier {
    /// 720p 30 fps: no hardware encoder.
    Low,
    /// 1080p 60 fps.
    Standard,
    /// 1440p 60 fps: strong GPU and a 1440p+ display.
    High,
}

/// Suggests a recording quality from what the PC has: a hardware encoder, the
/// GPU's dedicated memory (GB) and the primary display's height.
pub fn recommend_tier(hardware_encoder: bool, vram_gb: f64, display_height: u32) -> QualityTier {
    if !hardware_encoder {
        QualityTier::Low
    } else if vram_gb >= 10.0 && display_height >= 1440 {
        QualityTier::High
    } else {
        QualityTier::Standard
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recommended_quality_follows_the_hardware() {
        assert_eq!(recommend_tier(false, 24.0, 2160), QualityTier::Low);
        assert_eq!(recommend_tier(true, 8.0, 1440), QualityTier::Standard);
        assert_eq!(recommend_tier(true, 32.0, 1080), QualityTier::Standard);
        assert_eq!(recommend_tier(true, 32.0, 1440), QualityTier::High);
    }
}
