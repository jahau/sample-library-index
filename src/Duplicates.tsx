import type { DuplicateGroup, Root } from "./api.ts";
import { bytes, plural } from "./format.ts";

export function Duplicates({
  groups,
  roots,
  busy,
  onCheck,
  onShow,
}: {
  groups: DuplicateGroup[];
  roots: Root[];
  busy: boolean;
  onCheck: () => void;
  onShow: (file: DuplicateGroup["files"][number]) => void;
}) {
  const names = new Map(roots.map((r) => [r.id, r]));
  const extra = groups.reduce((sum, g) => sum + g.size * (g.files.length - 1), 0);
  return (
    <div className="duplicates">
      <div className="intro">
        <div>
          <p role="status">
            {groups.length === 0
              ? "No identical files are known."
              : `${plural(groups.length, "group")} of identical files. The extra copies take ${bytes(extra)}.`}
          </p>
          <p className="hint">
            Compares whole files by their SHA-256 checksums. Recordings that only sound alike are not found. This app
            never deletes files.
          </p>
        </div>
        <button type="button" className="primary" disabled={busy || roots.length === 0} onClick={onCheck}>
          Check for duplicates
        </button>
      </div>
      <ol>
        {groups.map((group) => (
          <li key={group.sha256}>
            <h3>
              {plural(group.files.length, "copy", "copies")} · {bytes(group.size)} each
              <code title={group.sha256}>SHA-256 {group.sha256.slice(0, 12)}…</code>
            </h3>
            <ul>
              {group.files.map((file) => {
                const root = names.get(file.rootId);
                return (
                  <li key={file.id}>
                    <button type="button" onClick={() => onShow(file)}>
                      <span className="library">{root?.name}</span> {file.relPath}
                    </button>
                    {root?.state === "disconnected" && <span className="mark warn">Disconnected</span>}
                  </li>
                );
              })}
            </ul>
          </li>
        ))}
      </ol>
    </div>
  );
}
