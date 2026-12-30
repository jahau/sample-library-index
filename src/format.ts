import type { Job, Sample } from "./api.ts";

export function duration(ms: number | null): string {
  if (ms === null) return "–";
  if (ms < 10_000) return `${(ms / 1000).toFixed(2)} s`;
  const seconds = Math.round(ms / 1000);
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes}:${String(seconds % 60).padStart(2, "0")}`;
  return `${Math.floor(minutes / 60)}:${String(minutes % 60).padStart(2, "0")}:${String(seconds % 60).padStart(2, "0")}`;
}

export function bytes(size: number): string {
  if (size < 1000) return `${size} B`;
  const units = ["kB", "MB", "GB", "TB"];
  let value = size;
  let unit = -1;
  do {
    value /= 1000;
    unit++;
  } while (value >= 999.5 && unit < units.length - 1);
  return `${value < 10 ? value.toFixed(1) : Math.round(value)} ${units[unit]}`;
}

export const sampleRate = (hz: number | null) =>
  hz === null ? "–" : `${Number((hz / 1000).toFixed(3))} kHz`;

export function channels(count: number | null): string {
  if (count === null) return "–";
  return count === 1 ? "Mono" : count === 2 ? "Stereo" : `${count} ch`;
}

export const plural = (count: number, one: string, many = `${one}s`) =>
  `${count.toLocaleString("en")} ${count === 1 ? one : many}`;

/** The folder part of a path inside the library, or an empty text. */
export const folderOf = (path: string) => path.slice(0, Math.max(0, path.lastIndexOf("/")));

export function encoding(sample: Sample): string {
  const format = sample.format?.toUpperCase() ?? "–";
  return sample.bits ? `${format} ${sample.bits}-bit` : format;
}

/** One line that tells what a finished task did. */
export function jobSummary(job: Job): string {
  if (job.state === "failed") return job.error ?? "The task failed.";
  if (job.state === "cancelled") return "Cancelled. Finished work was saved.";
  if (job.kind === "duplicates") {
    const h = job.hashing;
    if (!h) return "Duplicate check done.";
    const parts = [
      h.filesTotal === 0
        ? "Duplicate check done. No new files to compare."
        : `Duplicate check done. Compared ${plural(h.filesTotal - h.skipped, "file")}.`,
    ];
    if (h.skipped) parts.push(`${plural(h.skipped, "file")} could not be read or changed since indexing.`);
    if (h.disconnected) parts.push(`${plural(h.disconnected, "file")} in disconnected folders left out.`);
    return parts.join(" ");
  }
  const sum = { found: 0, added: 0, updated: 0, unreadable: 0, missing: 0 };
  for (const { report } of job.folders) {
    if (!report) continue;
    for (const key of Object.keys(sum) as (keyof typeof sum)[]) sum[key] += report[key];
  }
  const parts = [`${plural(sum.found, "sample")} found`, `${sum.added} new`, `${sum.updated} changed`];
  if (sum.missing) parts.push(`${sum.missing} missing`);
  if (sum.unreadable) parts.push(`${sum.unreadable} unreadable`);
  return `Indexing done: ${parts.join(", ")}.`;
}

/** Problems that a finished indexing run met, for the details list. */
export function jobNotes(job: Job): string[] {
  return job.folders.flatMap(({ name, report, error }) => {
    if (error) return [`${name}: ${error}`];
    if (!report) return [];
    const notes = report.notes.map((n) => `${name}: ${n}`);
    if (report.notesLeftOut) notes.push(`${name}: ${report.notesLeftOut} more notes`);
    if (report.linksSkipped)
      notes.push(`${name}: ${plural(report.linksSkipped, "link")} skipped. Links are never followed.`);
    return notes;
  });
}
