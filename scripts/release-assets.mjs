// Release CI: copies the installer and portable zip under stable names, signs the
// zip for the updater and writes latest.json (the updater's manifest). Run after
// the installer build and scripts/package-portable.mjs.
//
// usage: node scripts/release-assets.mjs <tag> <owner/repo>   (release notes in $NOTES)
import { copyFileSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

import { root, run } from "./lib.mjs";

const [tag, repo] = process.argv.slice(2);
if (!tag || !repo) throw new Error("usage: node scripts/release-assets.mjs <tag> <owner/repo>");
const version = tag.replace(/^v/, "");

/** The one file in `dir` whose name ends with `suffix`. */
function find(dir, suffix) {
  const f = readdirSync(dir).find((n) => n.endsWith(suffix));
  if (!f) throw new Error(`No *${suffix} in ${dir}`);
  return join(dir, f);
}

const setup = find(join(root, "src-tauri", "target", "release", "bundle", "nsis"), "-setup.exe");
const zip = find(join(root, "release"), "-portable-x64.zip");
copyFileSync(setup, "Vido-setup.exe");
copyFileSync(`${setup}.sig`, "Vido-setup.exe.sig");
copyFileSync(zip, "Vido-portable-x64.zip");

// The version goes into the signature (the app requires it: requireSignedVersion).
run("pnpm", ["tauri", "signer", "sign", "--app-version", version, "Vido-portable-x64.zip"], {
  shell: true,
});

const base = `https://github.com/${repo}/releases/download/${tag}`;
const sig = (f) => readFileSync(f, "utf8").trim();
const latest = {
  version,
  notes: process.env.NOTES ?? "",
  pub_date: new Date().toISOString().replace(/\.\d{3}Z$/, "Z"),
  platforms: {
    "windows-x86_64": { signature: sig("Vido-setup.exe.sig"), url: `${base}/Vido-setup.exe` },
    "windows-x86_64-portable": {
      signature: sig("Vido-portable-x64.zip.sig"),
      url: `${base}/Vido-portable-x64.zip`,
    },
  },
};
writeFileSync("latest.json", JSON.stringify(latest, null, 2));
console.log(`latest.json for ${version}`);
