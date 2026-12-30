/**
 * Uses the built application like a person would, through WebKitWebDriver (Linux only).
 *
 *   npx tauri build --no-bundle && xvfb-run npm run test:app
 *
 * It creates a synthetic library in a temporary folder and never touches your own index.
 * `--media <folder>` also saves the pictures for the README, and the frames of the demo.
 */
import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

const root = new URL("../", import.meta.url).pathname;
const app = join(process.env["CARGO_TARGET_DIR"] ?? join(root, "target"), "release", "sample-library-index");
const driver = process.env["WEBKIT_DRIVER"] ?? "WebKitWebDriver";
const mediaAt = process.argv.indexOf("--media");
const media = mediaAt > 0 ? process.argv[mediaAt + 1] : undefined;
const PORT = 4577;
const ELEMENT = "element-6066-11e4-a52e-4f735466cecf";

const work = mkdtempSync(join(tmpdir(), "sample-index-"));
const library = join(work, "demo");
const data = join(work, "data");

let session = "";
async function call<T>(method: string, path: string, body?: unknown): Promise<T> {
  const response = await fetch(`http://127.0.0.1:${PORT}${path}`, {
    method,
    signal: AbortSignal.timeout(60_000),
    ...(body === undefined ? {} : { body: JSON.stringify(body) }),
  });
  const { value } = (await response.json()) as { value: T & { message?: string } };
  if (!response.ok) throw new Error(`${method} ${path}: ${value.message}`);
  return value;
}
const wd = <T>(method: string, path: string, body?: unknown) => call<T>(method, `/session/${session}${path}`, body);
const run = <T>(script: string, ...args: unknown[]) => wd<T>("POST", "/execute/sync", { script, args });

async function until<T>(what: string, check: () => Promise<T | false | null | undefined>, seconds = 15): Promise<T> {
  const end = Date.now() + seconds * 1000;
  for (;;) {
    const result = await check().catch(() => false as const);
    if (result) return result;
    if (Date.now() > end) throw new Error(`Timed out: ${what}`);
    await sleep(100);
  }
}
/** Finds an enabled button by its accessible name or text. */
async function button(name: string, within = "body") {
  const found = await until(`button "${name}"`, () =>
    run<Record<string, string> | null>(
      `const [name, within] = arguments;
       const label = (b) => (b.getAttribute("aria-label") ?? b.textContent).trim();
       return [...document.querySelectorAll(within + " button")].find((b) => label(b).startsWith(name) && !b.disabled) ?? null;`,
      name,
      within,
    ),
  );
  return found[ELEMENT];
}
const click = async (name: string, within?: string) =>
  wd("POST", `/element/${await button(name, within)}/click`, {});
const type = async (selector: string, text: string) => {
  const found = await wd<Record<string, string>>("POST", "/element", { using: "css selector", value: selector });
  await wd("POST", `/element/${found[ELEMENT]}/value`, { text });
};
const text = (selector: string) =>
  run<string>("return document.querySelector(arguments[0])?.textContent ?? '';", selector);
const shows = (selector: string, wanted: string, seconds?: number) =>
  until(`"${wanted}" in ${selector}`, async () => (await text(selector)).includes(wanted), seconds);
const shot = async (name: string) => {
  if (!media) return;
  mkdirSync(media, { recursive: true });
  writeFileSync(join(media, `${name}.png`), Buffer.from(await wd<string>("GET", "/screenshot"), "base64"));
};
let frameNumber = 0;
/** Holds the picture in the demo for some tenths of a second. */
const frame = async (tenths: number) => {
  if (!media) return;
  const name = `frames/${String(frameNumber++).padStart(3, "0")}-${tenths}`;
  mkdirSync(join(media, "frames"), { recursive: true });
  await shot(name);
};

/** Names, sizes, times and contents of all files in the library. */
function fingerprint(folder: string): string {
  const hash = createHash("sha256");
  for (const name of readdirSync(folder, { recursive: true, encoding: "utf8" }).sort()) {
    const path = join(folder, name);
    const stat = statSync(path);
    hash.update(`${name} ${stat.size} ${stat.mtimeMs} ${stat.mode}`);
    if (stat.isFile()) hash.update(readFileSync(path));
  }
  return hash.digest("hex");
}

async function open() {
  session = "";
  const created = await call<{ sessionId: string }>("POST", "/session", {
    capabilities: { alwaysMatch: { "webkitgtk:browserOptions": { binary: app, args: ["--data-dir", data] } } },
  });
  session = created.sessionId;
  await wd("POST", "/window/rect", { width: 1240, height: 800 }).catch(() => undefined);
  await until("the library", () => run<boolean>("return document.querySelector('.app') !== null;"));
}

async function test() {
  await open();
  await shows(".pager", "19 samples");
  console.log("ok  shows the saved library");

  await type("input[type=search]", "bright");
  await shows(".pager", "3 samples");
  await click("Reset");
  await shows(".pager", "19 samples");
  console.log("ok  searches names and tags");

  await click("Kick Deep 01.wav", "tbody");
  await shows(".details", "Studio Samples / Drums/Kicks/Kick Deep 01.wav");
  await click("Pad Am7 Soft.flac", "tbody");
  await click("Play Pad Am7 Soft.flac", "tbody");
  await button("Stop Pad Am7 Soft.flac", "tbody");
  await sleep(1500);
  await shot("library");
  const before = await run<string>("return document.querySelector('canvas').toDataURL();");
  await sleep(500);
  const after = await run<string>("return document.querySelector('canvas').toDataURL();");
  if (before === after) throw new Error("The playback position does not move.");
  await click("Stop Pad Am7 Soft.flac", "tbody");
  await button("Play Pad Am7 Soft.flac", "tbody");
  console.log("ok  plays and stops a FLAC sample");

  await type(".edit-tags input", "evening");
  await click("Add", ".edit-tags");
  await shows("aside", "evening");
  await click("Favorite tone test 8-bit.wav", "tbody");
  await click("Favorites", ".filters");
  await shows(".pager", "3 samples");
  await click("Reset");
  console.log("ok  saves tags and favorites");

  // The window may use only the app's own commands.
  const refused = await run<string>(
    `return window.__TAURI_INTERNALS__.invoke("plugin:dialog|open", { options: {} }).then(() => "allowed", (e) => String(e));`,
  );
  if (!/not allowed/.test(refused)) throw new Error(`The dialog plugin answered the page: ${refused}`);
  const network = await run<string>(`return fetch("https://example.com/").then(() => "allowed", () => "blocked");`);
  if (network !== "blocked") throw new Error("The page can use the network.");
  console.log("ok  the page has no network and no access to system dialogs");

  await click("Duplicates", "nav");
  await shows(".duplicates", "2 groups of identical files");
  await shot("duplicates");
  await wd("DELETE", "");

  // The demo: a new index of the same folders, without known hashes.
  rmSync(data, { recursive: true });
  makeDemo("--without-hashes");
  await open();
  await shows(".pager", "19 samples");
  await frame(12);
  await click("Duplicates", "nav");
  await shows(".duplicates", "No identical files are known");
  await frame(16);
  await click("Check for duplicates");
  await shows(".duplicates", "2 groups of identical files");
  await shows(".job", "Compared 14 files");
  await frame(32);
  await click("Old Laptop BD_deep_final.wav");
  await shows(".details", "BD_deep_final.wav");
  await sleep(300);
  await frame(24);
  console.log("ok  finds and opens duplicates");

  await click("Index all");
  await shows(".job", "19 samples found, 0 new, 0 changed", 30);
  await click("Export…");
  await sleep(200);
  await shot("export");
  await click("Cancel", "dialog");
  await wd("DELETE", "");

  await open();
  await shows(".pager", "19 samples");
  await click("Duplicates", "nav");
  await shows(".duplicates", "2 groups of identical files");
  await wd("DELETE", "");
  console.log("ok  keeps everything after a restart");
}

function makeDemo(...options: string[]) {
  const target = options.length > 0 ? [library, data, ...options] : [library, data];
  const args = ["run", "--quiet", "--locked", "--release", "-p", "sample-index-core", "--example", "demo_library", "--"];
  const made = spawnSync("cargo", [...args, ...target], { cwd: root, stdio: ["ignore", "ignore", "inherit"] });
  if (made.status !== 0) throw new Error("The demo library could not be created.");
}

let server;
try {
  makeDemo();
  const original = fingerprint(library);
  server = spawn(driver, [`--port=${PORT}`], {
    stdio: "ignore",
    // Tauri lets a driver control the window only with these.
    env: { ...process.env, TAURI_AUTOMATION: "true", TAURI_WEBVIEW_AUTOMATION: "true" },
  });
  await until("WebKitWebDriver", () => fetch(`http://127.0.0.1:${PORT}/status`).then((r) => r.ok));
  await test();
  if (fingerprint(library) !== original) throw new Error("The source files changed.");
  console.log("ok  the source files are unchanged");
} finally {
  if (session) await wd("DELETE", "").catch(() => undefined);
  server?.kill();
  rmSync(work, { recursive: true, force: true });
}
