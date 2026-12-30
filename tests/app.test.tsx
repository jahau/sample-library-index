import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { DuplicateGroup, Job, Query, Root, Sample } from "../src/api.ts";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
const { App } = await import("../src/App.tsx");

const sample = (id: number, name: string, change: Partial<Sample> = {}): Sample => ({
  id, rootId: 1, relPath: `Drums/${name}`, name, size: 5000, format: "wav", durationMs: 450, sampleRate: 44_100,
  channels: 1, bits: 24, error: null, favorite: false, missing: false, duplicate: false, tags: [], ...change,
});
const folder = (id: number, name: string, change: Partial<Root> = {}): Root => ({
  id, name, path: `/music/${name}`, indexedAt: 1, samples: 3, missing: 0, state: "available", ...change,
});

let roots: Root[];
let samples: Sample[];
let groups: DuplicateGroup[];
let job: Job | null;
let fail: Record<string, string>;
const queries = () => invoke.mock.calls.filter(([c]) => c === "search").map(([, a]) => (a as { query: Query }).query);
const lastQuery = () => queries().at(-1);
const calls = (name: string) => invoke.mock.calls.filter(([c]) => c === name).map(([, args]) => args as unknown);

beforeEach(() => {
  roots = [folder(1, "Studio"), folder(2, "Old", { state: "disconnected" })];
  samples = [
    sample(1, "kick.wav", { duplicate: true, tags: ["low"] }),
    sample(2, "<img src=x onerror=alert(1)>.wav"),
    sample(3, "cut.wav", { error: "The file ends too early.", format: null, durationMs: null }),
    sample(4, "away.wav", { rootId: 2 }),
  ];
  groups = [{ sha256: "ab".repeat(32), size: 5000, files: [{ id: 1, rootId: 1, relPath: "Drums/kick.wav" }, { id: 4, rootId: 2, relPath: "Drums/away.wav" }] }];
  job = null;
  fail = {};
  invoke.mockReset();
  invoke.mockImplementation(async (command: string) => {
    await Promise.resolve();
    if (fail[command]) throw fail[command];
    switch (command) {
      case "overview":
        return { roots, facets: { sampleRates: [44_100, 48_000], channels: [1, 2], tags: [{ name: "low", count: 1 }] } };
      case "search":
        return { total: samples.length, samples };
      case "duplicate_groups":
        return groups;
      case "job_status":
        return job;
      case "export_index":
        return 4;
      case "add_root":
        return 7;
      default:
        return null;
    }
  });
});

const show = async () => {
  const user = userEvent.setup();
  render(<App />);
  await screen.findByRole("heading", { name: "Sample Library Index" });
  return user;
};

describe("library window", () => {
  it("lists samples with their problems, and shows names as text", async () => {
    await show();
    const row = screen.getByText("kick.wav").closest("tr") as HTMLElement;
    for (const text of ["0.45 s", "44.1 kHz", "Mono", "WAV 24-bit", "5.0 kB", "Duplicate", "low"]) {
      expect(within(row).getByText(text)).toBeTruthy();
    }
    expect(screen.getByText("<img src=x onerror=alert(1)>.wav")).toBeTruthy();
    expect(document.querySelector("img")).toBeNull();
    expect(screen.getByRole("button", { name: "Play cut.wav" })).toHaveProperty("disabled", true);
    expect(screen.getByRole("button", { name: "Play away.wav" })).toHaveProperty("disabled", true);
    await waitFor(() => expect(calls("ready")).toEqual([{ samples: 4 }]));
  });

  it("sends searches and filters, and resets them", async () => {
    const user = await show();
    await user.type(screen.getByRole("searchbox"), "kick deep");
    await waitFor(() => expect(lastQuery()?.text).toBe("kick deep"));
    await user.selectOptions(screen.getByLabelText("Format"), "flac");
    await user.selectOptions(screen.getByLabelText("Length"), "1–5 s");
    await user.selectOptions(screen.getByLabelText("Channels"), "Stereo");
    await user.click(screen.getByRole("button", { name: "Favorites" }));
    await user.click(screen.getByRole("button", { name: /^low/ }));
    expect(lastQuery()).toMatchObject({
      text: "kick deep", format: "flac", minMs: 1000, maxMs: 5000, channels: 2, favorites: true, tags: ["low"],
    });
    await user.click(screen.getByRole("button", { name: "Reset" }));
    expect(lastQuery()).toMatchObject({ text: "", format: null, minMs: null, channels: null, favorites: false });
  });

  it("sorts with the column buttons", async () => {
    const user = await show();
    await user.click(screen.getByRole("button", { name: "Length" }));
    expect(lastQuery()).toMatchObject({ sort: "duration", descending: false });
    await user.click(screen.getByRole("button", { name: "Length" }));
    expect(lastQuery()).toMatchObject({ sort: "duration", descending: true });
    expect(screen.getByRole("columnheader", { name: "Length" }).getAttribute("aria-sort")).toBe("descending");
  });

  it("works with the keyboard: arrows select, and tags can be edited", async () => {
    const user = await show();
    screen.getByRole("button", { name: /^kick\.wav/ }).focus();
    await user.keyboard("{Enter}{ArrowDown}");
    expect(screen.getByRole("heading", { name: /^<img/ })).toBeTruthy();
    await user.keyboard("{ArrowUp}");
    expect(screen.getByRole("heading", { name: "kick.wav" })).toBeTruthy();
    await user.type(screen.getByLabelText("New tag"), "warm, short{Enter}");
    expect(calls("set_tags")).toEqual([{ sampleId: 1, tags: ["low", "warm", "short"] }]);
    await user.click(screen.getByRole("button", { name: "Remove tag low" }));
    expect(calls("set_tags").at(-1)).toEqual({ sampleId: 1, tags: [] });
    await user.click(screen.getByRole("button", { name: "Favorite kick.wav" }));
    expect(calls("set_favorite")).toEqual([{ sampleId: 1, favorite: true }]);
  });

  it("keeps the typed tag when saving fails", async () => {
    fail["set_tags"] = "A tag can have at most 50 characters and no commas.";
    const user = await show();
    await user.click(screen.getByRole("button", { name: /^kick\.wav/ }));
    await user.type(screen.getByLabelText("New tag"), "warm{Enter}");
    expect((await screen.findByRole("alert")).textContent).toContain("at most 50 characters");
    expect(screen.getByLabelText("New tag")).toHaveProperty("value", "warm");
  });

  it("explains a preview that cannot be decoded", async () => {
    fail["preview"] = "Playback does not support this encoding (MP3).";
    const user = await show();
    await user.click(screen.getByRole("button", { name: "Play kick.wav" }));
    expect((await screen.findByRole("alert")).textContent).toContain("MP3");
    expect(screen.getByRole("button", { name: "Play kick.wav" })).toBeTruthy();
  });

  it("shows progress, cancels a task and tells how it ended", async () => {
    const user = await show();
    const running: Job = { kind: "indexing", state: "running", current: "Studio", files: 40, folders: [], hashing: null, error: null };
    job = running;
    await user.click(screen.getByRole("button", { name: "Index all" }));
    expect(calls("start_indexing")).toEqual([{ rootIds: [1] }]); // not the disconnected folder
    await screen.findByText("Indexing Studio: 40 samples");
    expect(screen.getByRole("button", { name: "Add folder" })).toHaveProperty("disabled", true);
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(calls("cancel_job")).toHaveLength(1);
    job = { ...running, state: "cancelled" };
    await screen.findByText("Cancelled. Finished work was saved.");
    expect(screen.getByRole("button", { name: "Add folder" })).toHaveProperty("disabled", false);
  });

  it("indexes a folder after it was added", async () => {
    const user = await show();
    await user.click(screen.getByRole("button", { name: "Add folder" }));
    await waitFor(() => expect(calls("start_indexing")).toEqual([{ rootIds: [7] }]));
  });

  it("asks before it removes a folder from the library", async () => {
    const user = await show();
    await user.click(screen.getByRole("button", { name: /^Studio/ }));
    await user.click(screen.getByRole("button", { name: "Remove from library" }));
    const dialog = screen.getByRole("dialog");
    expect(dialog.textContent).toContain("The files on the disk are not touched");
    expect(calls("remove_root")).toHaveLength(0);
    await user.click(within(dialog).getByRole("button", { name: "Remove from library" }));
    expect(calls("remove_root")).toEqual([{ rootId: 1 }]);
  });

  it("lists duplicates and opens one of them", async () => {
    const user = await show();
    await user.click(screen.getByRole("button", { name: /^Duplicates/ }));
    expect(screen.getByRole("status").textContent).toBe("1 group of identical files. The extra copies take 5.0 kB.");
    expect(screen.getByText("Disconnected", { selector: ".mark" })).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Studio Drums/kick.wav" }));
    await waitFor(() => expect(lastQuery()).toMatchObject({ rootId: 1, text: "Drums/kick.wav" }));
    expect(screen.getByRole("heading", { name: "kick.wav" })).toBeTruthy();
  });

  it("exports without folder locations unless asked", async () => {
    const user = await show();
    await user.click(screen.getByRole("button", { name: "Export…" }));
    await user.click(screen.getByLabelText("JSON, for other programs"));
    await user.click(screen.getByRole("button", { name: "Choose file…" }));
    expect(calls("export_index")).toEqual([{ format: "json", fullPaths: false }]);
    await screen.findByText("Exported 4 samples.");
  });

  it("welcomes a new user", async () => {
    roots = [];
    samples = [];
    await show();
    expect(screen.getByRole("heading", { name: "Index your own samples" })).toBeTruthy();
  });

  it("says why it cannot start", async () => {
    fail["overview"] = "The index database failed: disk I/O error";
    render(<App />);
    expect((await screen.findByRole("alert")).textContent).toContain("disk I/O error");
  });
});
