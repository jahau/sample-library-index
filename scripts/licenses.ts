/**
 * Checks the licences of all npm packages, and writes THIRD-PARTY-NOTICES.txt for the packages:
 * the npm code in the window, and the Rust crates in the program (with cargo-about).
 * With `--check` it only checks the npm licences. cargo-deny checks the crates, see deny.toml.
 */
import { spawnSync } from "node:child_process";
import { readFileSync, readdirSync, writeFileSync } from "node:fs";

const ALLOWED = new Set([
  "MIT", "MIT-0", "ISC", "0BSD", "BSD-2-Clause", "BSD-3-Clause", "Apache-2.0", "BlueOak-1.0.0",
  "CC0-1.0", "CC-BY-4.0", "Python-2.0", "Unlicense", "MPL-2.0",
]);
/** Copyleft or attribution terms are fine for build tools, but not in what is distributed. */
const DISTRIBUTED = new Set(["MIT", "ISC", "0BSD", "BSD-2-Clause", "BSD-3-Clause", "Apache-2.0"]);

interface Entry {
  version?: string;
  license?: string;
  dev?: boolean;
  devOptional?: boolean;
}
const root = new URL("../", import.meta.url);
const lock = JSON.parse(readFileSync(new URL("package-lock.json", root), "utf8")) as {
  packages: Record<string, Entry>;
};
const accepts = (allowed: Set<string>, expression = "") => {
  const text = expression.replace(/[()]/g, "");
  return text.includes(" AND ")
    ? text.split(" AND ").every((l) => allowed.has(l))
    : text.split(" OR ").some((l) => allowed.has(l));
};

const problems: string[] = [];
let notices = `Sample Library Index is under the MIT licence. It includes the third-party software below.

SQLite, which is part of the libsqlite3-sys crate, is in the public domain: https://sqlite.org/copyright.html

The crates under the Mozilla Public License 2.0 are used without changes. Their source code is at
the address after each name.

The Linux packages contain libgsttauriasset.so, a GStreamer plugin that Tauri's bundler adds by itself.
This application does not use it. It is under the MIT licence of the Tauri project, with the same text
as the tauri crate below: https://github.com/tauri-apps/tauri-gstreamer-plugin

The system's own web view (WebKitGTK or Microsoft Edge WebView2) shows the window. It is not part
of this package.

`;
for (const [path, entry] of Object.entries(lock.packages)) {
  if (!path) continue;
  const name = path.replace(/^.*node_modules\//, "");
  const distributed = !entry.dev && !entry.devOptional;
  if (!accepts(distributed ? DISTRIBUTED : ALLOWED, entry.license)) {
    problems.push(`${name}: ${entry.license ?? "no licence"}`);
  }
  if (!distributed) continue;
  const dir = new URL(`${path}/`, root);
  const files = readdirSync(dir).filter((f) => /^licen[cs]e/i.test(f) && !f.endsWith(".spdx"));
  if (files.length === 0) problems.push(`${name}: no licence file`);
  const texts = files.map((f) => readFileSync(new URL(f, dir), "utf8").trim());
  notices += `${"=".repeat(72)}\n${name} ${entry.version} (${entry.license})\n\n${texts.join("\n\n")}\n\n`;
}
if (problems.length > 0) {
  console.error(problems.join("\n"));
  process.exit(1);
}
console.log(`${Object.keys(lock.packages).length - 1} npm packages checked.`);

if (!process.argv.includes("--check")) {
  const run = spawnSync("cargo", ["about", "generate", "--locked", "--fail", "--workspace", "about.hbs"], {
    cwd: root,
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
  });
  // Problems with single crates are only warnings for cargo-about.
  if (run.status !== 0 || run.stderr.includes("WARN")) {
    console.error(run.error?.message ?? run.stderr);
    process.exit(1);
  }
  writeFileSync(new URL("THIRD-PARTY-NOTICES.txt", root), notices + run.stdout.trim() + "\n");
  console.log("Wrote THIRD-PARTY-NOTICES.txt");
}
