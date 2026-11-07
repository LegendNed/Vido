// Builds a portable Vido folder + zip:
//   release/Vido-<version>-portable-x64/
//     vido.exe, FFmpeg DLLs, portable (marker), LICENSE, THIRD_PARTY_NOTICES.md, licenses/
// With the `portable` marker present, settings, logs, cache and the WebView2 profile
// are kept in .\data next to the exe. Clips still default to Videos\Vido
// (change the output folder in Settings → Saving to keep everything on a USB drive).
//
// usage: node scripts/package-portable.mjs [--skip-build]
import {
  closeSync,
  copyFileSync,
  existsSync,
  mkdirSync,
  openSync,
  readdirSync,
  renameSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { join } from "node:path";
import { parseArgs } from "node:util";

import { appVersion, root, run, windowsTar } from "./lib.mjs";

const { values } = parseArgs({ options: { "skip-build": { type: "boolean", default: false } } });

if (!values["skip-build"]) {
  console.log("Building release executable...");
  run("pnpm", ["tauri", "build", "--no-bundle"], { cwd: root, shell: true });
}

const exe = join(root, "src-tauri", "target", "release", "vido.exe");
if (!existsSync(exe)) throw new Error(`Missing ${exe} - run without --skip-build`);

const name = `Vido-${appVersion()}-portable-x64`;
const outDir = join(root, "release", name);

/** Whether a vido.exe is running from `dir` (a running exe can't be opened for writing). */
function runningFrom(dir) {
  const path = join(dir, "vido.exe");
  if (!existsSync(path)) return false;
  try {
    closeSync(openSync(path, "r+"));
    return false;
  } catch (e) {
    return e.code === "EBUSY" || e.code === "EPERM";
  }
}

// The folder is replaced: never under a running copy.
if (runningFrom(outDir)) {
  throw new Error(
    `Vido is running from ${outDir} - quit it (tray → Quit) and run this script again.`,
  );
}

// Someone may have run the previous portable build: keep its settings/logs (.\data)
// out of the zip, but don't destroy them.
const userData = join(outDir, "data");
let stash = null;
if (existsSync(userData)) {
  const stamp = new Date().toISOString().replace(/\D/g, "").slice(0, 14);
  stash = join(root, "release", `.${name}-data-${stamp}`);
  renameSync(userData, stash);
}

rmSync(outDir, { recursive: true, force: true });
mkdirSync(join(outDir, "licenses"), { recursive: true });

copyFileSync(exe, join(outDir, "vido.exe"));
const ffBin = join(root, "third_party", "ffmpeg", "bin");
for (const f of readdirSync(ffBin)) {
  if (f.toLowerCase().endsWith(".dll") && !f.toLowerCase().startsWith("avdevice")) {
    copyFileSync(join(ffBin, f), join(outDir, f));
  }
}
copyFileSync(join(root, "LICENSE"), join(outDir, "LICENSE"));
copyFileSync(join(root, "THIRD_PARTY_NOTICES.md"), join(outDir, "THIRD_PARTY_NOTICES.md"));
copyFileSync(
  join(root, "third_party", "ffmpeg", "LICENSE.txt"),
  join(outDir, "licenses", "FFmpeg-LICENSE.txt"),
);
writeFileSync(
  join(outDir, "portable"),
  "This file enables portable mode: data is stored in .\\data next to vido.exe.\r\n",
);

const zip = join(root, "release", `${name}.zip`);
rmSync(zip, { force: true });
// The folder's contents at the zip's root (the updater unpacks them over the install).
run(windowsTar(), ["-a", "-cf", zip, "-C", outDir, ...readdirSync(outDir)]);

if (stash) {
  renameSync(stash, userData);
  console.log(`Kept existing portable data in ${userData} (not included in the zip).`);
}

const mb = (statSync(zip).size / 1024 / 1024).toFixed(1);
console.log(`Portable build: ${outDir}`);
console.log(`Zip: ${zip} (${mb} MB)`);
console.log("Note: requires the Microsoft Edge WebView2 Runtime (preinstalled on Windows 11).");
