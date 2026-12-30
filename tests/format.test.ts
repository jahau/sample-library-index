import { describe, expect, it } from "vitest";
import type { Job } from "../src/api.ts";
import { bytes, channels, duration, folderOf, jobNotes, jobSummary, sampleRate } from "../src/format.ts";
import { decodePreview, peaks } from "../src/player.ts";

const job = (change: Partial<Job>): Job => ({
  kind: "indexing",
  state: "done",
  current: null,
  files: 0,
  folders: [],
  hashing: null,
  error: null,
  ...change,
});
const report = {
  found: 3,
  added: 2,
  updated: 1,
  unchanged: 0,
  unreadable: 1,
  missing: 0,
  linksSkipped: 1,
  notes: ["x could not be opened"],
  notesLeftOut: 2,
};

describe("format", () => {
  it("shows lengths", () => {
    expect([null, 0, 450, 9_999, 10_000, 59_600, 61_000, 3_723_000].map(duration)).toEqual([
      "–", "0.00 s", "0.45 s", "10.00 s", "0:10", "1:00", "1:01", "1:02:03",
    ]);
  });
  it("shows sizes, rates and channels", () => {
    expect([0, 999, 1000, 9_960, 999_600, 5_250_000, 3e12].map(bytes)).toEqual([
      "0 B", "999 B", "1.0 kB", "10.0 kB", "1.0 MB", "5.3 MB", "3.0 TB",
    ]);
    expect([44_100, 48_000, null].map(sampleRate)).toEqual(["44.1 kHz", "48 kHz", "–"]);
    expect([1, 2, 6, null].map(channels)).toEqual(["Mono", "Stereo", "6 ch", "–"]);
    expect(["a/b/c.wav", "c.wav"].map(folderOf)).toEqual(["a/b", ""]);
  });
  it("sums up finished tasks", () => {
    const folders = [
      { name: "A", report, error: null },
      { name: "B", report: null, error: "The folder is not available." },
    ];
    expect(jobSummary(job({ folders }))).toBe("Indexing done: 3 samples found, 2 new, 1 changed, 1 unreadable.");
    expect(jobNotes(job({ folders }))).toEqual([
      "A: x could not be opened",
      "A: 2 more notes",
      "A: 1 link skipped. Links are never followed.",
      "B: The folder is not available.",
    ]);
    expect(jobSummary(job({ state: "cancelled" }))).toContain("Finished work was saved");
    const hashing = { files: 4, filesTotal: 4, bytes: 9, bytesTotal: 9, disconnected: 2, skipped: 1 };
    expect(jobSummary(job({ kind: "duplicates", hashing }))).toBe(
      "Duplicate check done. Compared 3 files. 1 file could not be read or changed since indexing. 2 files in disconnected folders left out.",
    );
  });
});

describe("player data", () => {
  const encode = (header: number[], samples: number[]) => {
    const view = new DataView(new ArrayBuffer(12 + samples.length * 2));
    header.forEach((n, i) => view.setUint32(i * 4, n, true));
    samples.forEach((n, i) => view.setInt16(12 + i * 2, n, true));
    return view.buffer;
  };
  it("reads the reply of the preview command", () => {
    const got = decodePreview(encode([48_000, 2, 1], [0, -32_768, 16_384, 5]));
    expect(got).toMatchObject({ sampleRate: 48_000, channels: 2, shortened: true });
    expect([...got.samples]).toEqual([0, -32_768, 16_384, 5]);
    expect(peaks(got, 2)).toEqual([1, 0.5]);
    expect(peaks(got, 8)).toHaveLength(8);
    expect(() => decodePreview(encode([48_000, 9, 0], []))).toThrow();
  });
});
