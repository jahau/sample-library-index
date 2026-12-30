import type { Job } from "./api.ts";
import { bytes, jobNotes, jobSummary, plural } from "./format.ts";
import { Icon } from "./Icons.tsx";

export function JobBar({ job, onCancel, onClose }: { job: Job; onCancel: () => void; onClose: () => void }) {
  if (job.state === "running") {
    const h = job.hashing;
    return (
      <div className="job">
        <span>
          {job.kind === "indexing"
            ? `Indexing ${job.current ?? ""}: ${plural(job.files, "sample")}`
            : h
              ? `Comparing files: ${h.files} of ${h.filesTotal} (${bytes(h.bytes)} of ${bytes(h.bytesTotal)})`
              : "Comparing files"}
        </span>
        <progress aria-label="Progress" {...(h?.bytesTotal ? { value: h.bytes, max: h.bytesTotal } : {})} />
        <button type="button" onClick={onCancel}>
          Cancel
        </button>
      </div>
    );
  }
  const notes = jobNotes(job);
  return (
    <div className={job.state === "failed" ? "job failed" : "job"}>
      <span role="status">{jobSummary(job)}</span>
      {notes.length > 0 && (
        <details>
          <summary>{plural(notes.length, "note")}</summary>
          <ul>
            {notes.map((note, i) => (
              <li key={i}>{note}</li>
            ))}
          </ul>
        </details>
      )}
      <button type="button" className="icon" aria-label="Close message" onClick={onClose}>
        <Icon name="close" />
      </button>
    </div>
  );
}
