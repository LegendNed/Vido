import { LIMITS } from "../../lib/limits";
import type { AudioCodec, Container, VideoCodec } from "../../lib/tauri/types";

const CODECS: Record<Container, { video: string[]; audio: string[] }> =
  LIMITS.export.containerCodecs;
const CONTAINERS = Object.keys(CODECS) as Container[];

/** Whether Vido encodes `video` + `audio` into `container` (same table as Rust). */
export function fits(container: Container, video: VideoCodec, audio: AudioCodec): boolean {
  const c = CODECS[container];
  return c.video.includes(video) && c.audio.includes(audio);
}

/** A new container, with the codecs switched to ones it holds where needed. */
export function withContainer(
  container: Container,
  video: VideoCodec,
  audio: AudioCodec,
): { container: Container; videoCodec: VideoCodec; audioCodec: AudioCodec } {
  const c = CODECS[container];
  const videoCodec = c.video.includes(video) ? video : (c.video[0] as VideoCodec);
  const audioCodec = c.audio.includes(audio) ? audio : (c.audio[0] as AudioCodec);
  return { container, videoCodec, audioCodec };
}

/** The container for new codecs: the current one if it holds them, else the first that does. */
export function containerFor(current: Container, video: VideoCodec, audio: AudioCodec): Container {
  if (fits(current, video, audio)) return current;
  return CONTAINERS.find((c) => fits(c, video, audio)) ?? current;
}
