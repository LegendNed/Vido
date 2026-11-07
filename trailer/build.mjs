// Builds the Vido trailer (trailer/Vido-trailer.mp4): stand-in gameplay frames,
// music, sound effects and voice-over, then renders trailer.html frame by frame
// and mixes everything together. Intermediate files go to trailer/build/.
//
// Needs: Node, Python 3 with Pillow, Microsoft Edge, FFmpeg in third_party
// (pnpm fetch:ffmpeg) and, once, the voice model (--setup).
//
// usage: node trailer/build.mjs [--setup] [--capture] [--preview] [--out <file.mp4>]
//   --setup    creates trailer/.tts (Python venv with kokoro-onnx) and downloads the
//              Kokoro model (~350 MB). Needed once, for the voice-over.
//   --capture  re-takes the UI screenshots in trailer/shots from the real UI
//              (trailer/mock.html on Vite) - do this after UI changes.
//   --preview  renders a contact sheet of stills (build/preview.png) instead of the video.
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

import { root, run } from "../scripts/lib.mjs";

const { values } = parseArgs({
  options: {
    setup: { type: "boolean", default: false },
    capture: { type: "boolean", default: false },
    preview: { type: "boolean", default: false },
    out: { type: "string", default: "" },
  },
});

const here = dirname(fileURLToPath(import.meta.url));
const build = join(here, "build");
const tts = join(here, ".tts");
const venvPython = join(tts, "venv", "Scripts", "python.exe");
const ffmpeg = join(root, "third_party", "ffmpeg", "bin", "ffmpeg.exe");
const out = values.out || join(here, "Vido-trailer.mp4");
if (!existsSync(ffmpeg)) throw new Error(`Missing ${ffmpeg} - run: pnpm fetch:ffmpeg`);
mkdirSync(join(build, "audio"), { recursive: true });

if (values.setup) {
  console.log(`Setting up the voice model in ${tts}...`);
  if (!existsSync(join(tts, "venv"))) run("python", ["-m", "venv", join(tts, "venv")]);
  run(venvPython, ["-m", "pip", "install", "--quiet", "--disable-pip-version-check", "kokoro-onnx", "soundfile"]);
  mkdirSync(join(tts, "model"), { recursive: true });
  const release = "https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.0";
  for (const f of ["kokoro-v1.0.onnx", "voices-v1.0.bin"]) {
    const dest = join(tts, "model", f);
    if (existsSync(dest)) continue;
    console.log(`Downloading ${f}...`);
    const res = await fetch(`${release}/${f}`);
    if (!res.ok) throw new Error(`${f}: HTTP ${res.status}`);
    writeFileSync(dest, Buffer.from(await res.arrayBuffer()));
  }
}

console.log("Stand-in gameplay frames...");
run("python", [join(here, "make_frames.py"), join(build, "assets"), join(build, "mock-assets")]);

if (values.capture) {
  console.log("Capturing the UI...");
  // The editor needs a real video to load (the frame captured over it is f0.png).
  run(ffmpeg, [
    "-hide_banner", "-loglevel", "error", "-y", "-loop", "1", "-framerate", "30",
    "-i", join(build, "assets", "g0.png"),
    "-t", "30", "-vf", "scale=2560:1440,format=yuv420p", "-c:v", "libx264", "-preset", "veryfast", "-crf", "26",
    join(build, "mock-assets", "clip.mp4"),
  ]);
  const vite = spawn("pnpm", ["exec", "vite", "--port", "5199", "--strictPort"], {
    cwd: root,
    shell: true,
    stdio: "ignore",
  });
  try {
    await new Promise((r) => setTimeout(r, 6000));
    run("node", [join(here, "capture.mjs"), join(here, "shots"), join(here, "capture-steps.json")]);
  } finally {
    // Vite runs under pnpm and a shell: end the whole process tree.
    run("taskkill", ["/pid", String(vite.pid), "/t", "/f"], { stdio: "ignore" });
  }
}

if (values.preview) {
  run("node", [join(here, "render.mjs"), "stills", join(build, "stills"), "1.5,7.6,12,16,20.8,23.5,29.5,36,42,48,53,58"]);
  run("python", [join(here, "sheet.py"), join(build, "stills"), join(build, "preview.png")]);
  console.log(`Preview: ${join(build, "preview.png")}`);
  process.exit(0);
}

if (!existsSync(venvPython) || !existsSync(join(tts, "model", "kokoro-v1.0.onnx"))) {
  throw new Error("The voice model is missing - run once: node trailer/build.mjs --setup");
}

console.log("Music, sound effects and voice-over...");
run("python", [join(here, "music.py"), join(build, "audio", "music.wav"), "lofi", "60"]);
run("python", [join(here, "sfx.py"), join(build, "audio")]);
run(venvPython, [join(here, "voice.py"), join(tts, "model"), join(build, "audio", "voice")]);

console.log("Rendering the video (a few minutes)...");
run("node", [join(here, "render.mjs"), "video", join(build, "video.mp4"), "30"]);

console.log("Mixing...");
run("python", [join(here, "mix.py"), build, out]);
console.log(`Done: ${out}`);
