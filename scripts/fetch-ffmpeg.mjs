// Downloads the FFmpeg shared dev build (headers + import libs + DLLs) that Vido links against.
// Source: BtbN/FFmpeg-Builds (https://github.com/BtbN/FFmpeg-Builds). Verified against the release checksums.
//
// usage: node scripts/fetch-ffmpeg.mjs [--version 8.1] [--variant gpl|lgpl]
import { createHash, randomUUID } from "node:crypto";
import { cpSync, existsSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { parseArgs } from "node:util";

import { root, run, windowsTar } from "./lib.mjs";

const { values } = parseArgs({
  options: {
    version: { type: "string", default: "8.1" },
    variant: { type: "string", default: "gpl" },
  },
});
const { version, variant } = values;
if (variant !== "gpl" && variant !== "lgpl") throw new Error("--variant must be gpl or lgpl");

const dest = join(root, "third_party", "ffmpeg");
const name = `ffmpeg-n${version}-latest-win64-${variant}-shared-${version}`;
const base = "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest";

async function download(url) {
  const res = await fetch(url);
  if (!res.ok) throw new Error(`${url}: HTTP ${res.status}`);
  return Buffer.from(await res.arrayBuffer());
}

const tmp = join(tmpdir(), `vido-ffmpeg-${randomUUID().replaceAll("-", "")}`);
mkdirSync(tmp);
try {
  console.log(`Downloading ${name}.zip ...`);
  const zip = await download(`${base}/${name}.zip`);
  const sums = (await download(`${base}/checksums.sha256`)).toString("utf8");

  const line = sums.split(/\r?\n/).find((l) => l.includes(`${name}.zip`));
  if (!line) throw new Error(`No checksum entry for ${name}.zip`);
  const expected = line.split(/\s+/)[0].toLowerCase();
  const actual = createHash("sha256").update(zip).digest("hex");
  if (expected !== actual) {
    throw new Error(`Checksum mismatch for ${name}.zip (expected ${expected}, got ${actual})`);
  }
  console.log(`Checksum OK (${actual})`);

  const zipPath = join(tmp, `${name}.zip`);
  writeFileSync(zipPath, zip);
  const extract = join(tmp, "x");
  mkdirSync(extract);
  run(windowsTar(), ["-xf", zipPath, "-C", extract]);
  const inner = join(extract, name);
  for (const sub of ["bin", "include", "lib"]) {
    if (!existsSync(join(inner, sub))) throw new Error(`Archive is missing '${sub}'`);
  }
  rmSync(dest, { recursive: true, force: true });
  // A copy, not a rename: the temp folder may be on another drive.
  cpSync(inner, dest, { recursive: true });
  writeFileSync(join(dest, "VERSION.txt"), `${name}\nsha256=${actual}\n`);
  console.log(`FFmpeg installed to ${dest}`);
} finally {
  rmSync(tmp, { recursive: true, force: true });
}
