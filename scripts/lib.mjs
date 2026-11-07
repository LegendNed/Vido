// Helpers shared by the build scripts.
import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

/** The repository root. */
export const root = join(dirname(fileURLToPath(import.meta.url)), "..");

/** The app version (package.json). */
export const appVersion = () =>
  JSON.parse(readFileSync(join(root, "package.json"), "utf8")).version;

/** Runs a program, inheriting the console; throws when it fails. */
export function run(cmd, args, opts = {}) {
  const r = spawnSync(cmd, args, { stdio: "inherit", shell: false, ...opts });
  if (r.error) throw r.error;
  if (r.status !== 0) throw new Error(`${cmd} ${args.join(" ")} failed (exit ${r.status})`);
}

/**
 * Windows' own tar (bsdtar, which reads and writes zip). Named by path: a Git or
 * MSYS `tar` earlier on PATH is GNU tar, which can't.
 */
export const windowsTar = () =>
  join(process.env.SystemRoot ?? "C:\\Windows", "System32", "tar.exe");
