// Code-signs one Windows binary with SignPath (Tauri's bundle.windows.signCommand).
//
// Tauri calls this for vido.exe, the uninstaller and the installer while it
// builds, before it writes the updater's .sig files, so those match the signed
// files. The release workflow only wires it in when the SignPath secrets exist;
// run by hand it signs nothing without SIGNPATH_API_TOKEN.
//
// Environment (repository secrets / variables in CI):
//   SIGNPATH_API_TOKEN         CI user token (secret)
//   SIGNPATH_ORGANIZATION_ID   organization id
//   SIGNPATH_PROJECT_SLUG      project slug, e.g. "vido"
//   SIGNPATH_POLICY_SLUG       signing policy, e.g. "release-signing"
//   SIGNPATH_ARTIFACT_CONFIG   artifact configuration slug (optional: the
//                              project's default when unset)
//
// usage: node scripts/sign-windows.mjs <file>   (the file is replaced by its signed copy)
import { openAsBlob, renameSync, writeFileSync } from "node:fs";
import { basename } from "node:path";

const API = "https://app.signpath.io/API/v1";
/** Release policies can wait for a manual approval in SignPath. */
const TIMEOUT_MS = 3600 * 1000;
const POLL_MS = 5000;

const path = process.argv[2];
if (!path) throw new Error("usage: node scripts/sign-windows.mjs <file>");

const env = process.env;
if (!env.SIGNPATH_API_TOKEN) {
  console.log(`sign-windows: SIGNPATH_API_TOKEN not set, ${path} stays unsigned`);
  process.exit(0);
}
for (const name of ["SIGNPATH_ORGANIZATION_ID", "SIGNPATH_PROJECT_SLUG", "SIGNPATH_POLICY_SLUG"]) {
  if (!env[name]) throw new Error(`sign-windows: ${name} is not set`);
}
const auth = { Authorization: `Bearer ${env.SIGNPATH_API_TOKEN}` };

async function ok(res, what) {
  if (!res.ok) throw new Error(`sign-windows: ${what}: HTTP ${res.status} ${await res.text()}`);
  return res;
}

console.log(`sign-windows: signing ${path}`);
const form = new FormData();
form.append("ProjectSlug", env.SIGNPATH_PROJECT_SLUG);
form.append("SigningPolicySlug", env.SIGNPATH_POLICY_SLUG);
if (env.SIGNPATH_ARTIFACT_CONFIG)
  form.append("ArtifactConfigurationSlug", env.SIGNPATH_ARTIFACT_CONFIG);
form.append("Artifact", await openAsBlob(path), basename(path));
const submitted = await ok(
  await fetch(`${API}/${env.SIGNPATH_ORGANIZATION_ID}/SigningRequests`, {
    method: "POST",
    headers: auth,
    body: form,
  }),
  "submitting the signing request",
);
const request = submitted.headers.get("location");
if (!request) throw new Error("sign-windows: SignPath returned no signing request URL");

const deadline = Date.now() + TIMEOUT_MS;
let status;
for (;;) {
  status = await (await ok(await fetch(request, { headers: auth }), "reading the request")).json();
  if (status.isFinalStatus) break;
  if (Date.now() > deadline) throw new Error(`sign-windows: still ${status.status} after an hour`);
  await new Promise((r) => setTimeout(r, POLL_MS));
}
if (status.status !== "Completed")
  throw new Error(`sign-windows: signing ended as ${status.status}`);

const signed = await ok(
  await fetch(status.signedArtifactLink, { headers: auth }),
  "downloading the signed file",
);
writeFileSync(`${path}.signed`, Buffer.from(await signed.arrayBuffer()));
renameSync(`${path}.signed`, path);
console.log(`sign-windows: signed ${path}`);
