import type {
  AudioCodec,
  EncoderCapabilities,
  EncoderPreference,
  ScalePreset,
  Vendor,
  VideoCodec,
} from "./tauri/types";
import { LIMITS } from "./limits";

/** One choice in a `Select` or `Segmented` control. */
export interface Option<T extends string | number> {
  value: T;
  label: string;
  disabled?: boolean;
}

export const FPS_OPTIONS: Option<number>[] = LIMITS.capture.fps.map((v) => ({
  value: v,
  label: v === 0 ? "Native (display)" : `${v} fps`,
}));

export const SCALE_OPTIONS: Option<ScalePreset>[] = [
  { value: "native", label: "Source (100%)" },
  { value: "1440p", label: "1440p" },
  { value: "1080p", label: "1080p" },
  { value: "720p", label: "720p" },
];

export const AUDIO_CODEC_OPTIONS: Option<AudioCodec>[] = [
  { value: "aac", label: "AAC" },
  { value: "opus", label: "Opus" },
];

const CODEC_LABEL: Record<VideoCodec, string> = { h264: "H.264", hevc: "HEVC (H.265)", av1: "AV1" };
const VENDOR_FOR: Record<Exclude<EncoderPreference, "auto">, Vendor> = {
  nvenc: "nvidia",
  amf: "amd",
  qsv: "intel",
  cpu: "cpu",
};

export function codecOptions(caps: EncoderCapabilities | null): Option<VideoCodec>[] {
  return (["h264", "hevc", "av1"] as VideoCodec[]).map((c) => {
    const best = caps
      ? c === "h264"
        ? caps.bestH264
        : c === "hevc"
          ? caps.bestHevc
          : caps.bestAv1
      : null;
    const hardware = caps?.encoders.find((e) => e.id === best)?.hardware;
    const hw = best ? (hardware ? " · GPU" : " · CPU") : "";
    return {
      value: c,
      label: `${CODEC_LABEL[c]}${caps ? (best ? hw : " · unavailable") : ""}`,
      disabled: Boolean(caps) && !best,
    };
  });
}

export function encoderOptions(
  caps: EncoderCapabilities | null,
  codec: VideoCodec,
): Option<EncoderPreference>[] {
  const avail = (pref: Exclude<EncoderPreference, "auto">) =>
    !caps ||
    caps.encoders.some((e) => e.codec === codec && e.vendor === VENDOR_FOR[pref] && e.available);
  const opts: [EncoderPreference, string][] = [
    ["auto", "Auto (best available)"],
    ["nvenc", "NVIDIA NVENC"],
    ["amf", "AMD AMF"],
    ["qsv", "Intel Quick Sync"],
    ["cpu", "CPU (x264 / x265 / SVT-AV1)"],
  ];
  return opts.map(([value, label]) => {
    const ok = value === "auto" || avail(value);
    return { value, label: ok ? label : `${label} - not available`, disabled: !ok };
  });
}
