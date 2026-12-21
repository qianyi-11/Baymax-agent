// Builds the Windows installer for sharing with other people.
//
// Use this instead of `npm run tauri build`. It does three extra things:
//
// 1. Keeps your Windows user name out of the program. The Rust compiler
//    normally bakes full source paths such as C:\Users\<you>\.cargo\... into
//    the exe, where anyone can read them. They are rewritten to "~" and ".".
// 2. Checks the finished exe and fails if any personal path is still in it.
// 3. Prints the installer's SHA-256 fingerprint. Publish it next to the
//    download so people can confirm the file was not altered on the way.
//
// Run with:  npm run installer

import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const projectRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const home = homedir();

// Cargo splits this variable on the "unit separator" character, so paths
// that contain spaces survive intact. Later rules win, so the more specific
// project path comes last.
const SEPARATOR = "\x1f";
const rustFlags = [
  `--remap-path-prefix=${home}=~`,
  `--remap-path-prefix=${projectRoot}=.`,
].join(SEPARATOR);

console.log("Building the installer (personal paths are removed from the program)...\n");

// One fixed command string (no arguments built from input), run through the
// shell because npm is a .cmd file on Windows.
const build = spawnSync("npm run tauri build", {
  cwd: projectRoot,
  stdio: "inherit",
  shell: true,
  env: { ...process.env, CARGO_ENCODED_RUSTFLAGS: rustFlags },
});
if (build.status !== 0) {
  console.error("\nThe build failed; no installer was produced.");
  process.exit(build.status ?? 1);
}

const releaseDir = join(projectRoot, "src-tauri", "target", "release");
const exePath = join(releaseDir, "baymax-desktop-pet.exe");
const bundleDir = join(releaseDir, "bundle", "nsis");

// --- Privacy check -----------------------------------------------------------

/** Counts occurrences of `text` in `buffer`, as plain bytes and as UTF-16. */
function countOccurrences(buffer, text) {
  let total = 0;
  for (const needle of [Buffer.from(text, "latin1"), Buffer.from(text, "utf16le")]) {
    let from = 0;
    for (;;) {
      const at = buffer.indexOf(needle, from);
      if (at < 0) break;
      total += 1;
      from = at + needle.length;
    }
  }
  return total;
}

const exe = readFileSync(exePath);
// Check both slash styles; compilers and tools are not consistent.
const personalPaths = [home, home.replaceAll("\\", "/")];
const leaks = personalPaths.reduce((sum, path) => sum + countOccurrences(exe, path), 0);
if (leaks > 0) {
  console.error(
    `\nPrivacy check FAILED: your user folder path appears ${leaks} time(s) inside the program.` +
      "\nDo not share this installer.",
  );
  process.exit(1);
}
console.log("\nPrivacy check passed: your user folder path is not in the program.");

// --- Fingerprint -------------------------------------------------------------

const installers = existsSync(bundleDir)
  ? readdirSync(bundleDir).filter((name) => name.endsWith("-setup.exe"))
  : [];
if (installers.length === 0) {
  console.error("\nNo installer file was found in " + bundleDir);
  process.exit(1);
}

for (const name of installers) {
  const path = join(bundleDir, name);
  const sha256 = createHash("sha256").update(readFileSync(path)).digest("hex");
  const megabytes = (statSync(path).size / 1024 / 1024).toFixed(2);
  console.log(`\nInstaller: ${path}`);
  console.log(`Size:      ${megabytes} MB`);
  console.log(`SHA-256:   ${sha256}`);
}
