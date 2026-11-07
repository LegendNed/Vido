// Release CI: checks the tag and writes the Tauri config the installer build uses.
// Code signing (SignPath) is wired in only when SIGNPATH_API_TOKEN is set.
//
// usage: node scripts/release-config.mjs <tag> <out.json>
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

import { appVersion, root } from "./lib.mjs";

const [tag, out] = process.argv.slice(2);
if (!tag || !out) throw new Error("usage: node scripts/release-config.mjs <tag> <out.json>");

const version = appVersion();
if (tag.replace(/^v/, "") !== version) {
  throw new Error(
    `Tag ${tag} does not match the app version ${version} (run: node scripts/set-version.mjs ${tag.replace(/^v/, "")})`,
  );
}
if (!process.env.TAURI_SIGNING_PRIVATE_KEY)
  throw new Error("The TAURI_SIGNING_PRIVATE_KEY secret is missing");

const conf = JSON.parse(readFileSync(join(root, "src-tauri", "tauri.release.conf.json"), "utf8"));
if (process.env.SIGNPATH_API_TOKEN) {
  conf.bundle.windows = {
    signCommand: { cmd: "node", args: [join(root, "scripts", "sign-windows.mjs"), "%1"] },
  };
  console.log("Code signing with SignPath is on");
} else {
  console.log("No SIGNPATH_API_TOKEN secret: building unsigned");
}
writeFileSync(out, JSON.stringify(conf, null, 2));
