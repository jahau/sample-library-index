import type { Overview, Query, Root } from "./api.ts";
import { plural } from "./format.ts";
import { Icon } from "./Icons.tsx";

export function Sidebar({
  overview,
  query,
  busy,
  onQuery,
  onAdd,
  onIndex,
  onRemove,
  onRemoveMissing,
}: {
  overview: Overview;
  query: Query;
  busy: boolean;
  onQuery: (change: Partial<Query>) => void;
  onAdd: () => void;
  onIndex: (rootIds: number[]) => void;
  onRemove: (root: Root) => void;
  onRemoveMissing: (root: Root) => void;
}) {
  const { roots, facets } = overview;
  const available = roots.filter((r) => r.state === "available").map((r) => r.id);
  const toggleTag = (name: string) =>
    onQuery({ tags: query.tags.includes(name) ? query.tags.filter((t) => t !== name) : [...query.tags, name] });
  return (
    <aside aria-label="Library">
      <section aria-labelledby="folders">
        <header>
          <h2 id="folders">Folders</h2>
          <button type="button" className="quiet" disabled={busy || available.length === 0} onClick={() => onIndex(available)}>
            Index all
          </button>
        </header>
        <ul className="roots">
          {roots.map((root) => {
            const selected = query.rootId === root.id;
            const off = root.state === "disconnected";
            return (
              <li key={root.id} className={selected ? "selected" : undefined}>
                <button
                  type="button"
                  className="root"
                  aria-pressed={selected}
                  title={root.path}
                  onClick={() => onQuery({ rootId: selected ? null : root.id })}
                >
                  <span className="name">{root.name}</span>
                  <span className={off ? "state off" : "state"}>
                    {off
                      ? "Disconnected"
                      : root.indexedAt === null
                        ? "Not indexed yet"
                        : plural(root.samples, "sample")}
                  </span>
                </button>
                {selected && (
                  <div className="root-actions">
                    <p className="path">{root.path}</p>
                    {off && <p>Its {plural(root.samples, "sample")} stay listed. Connect the drive to play them.</p>}
                    <button type="button" disabled={busy || off} onClick={() => onIndex([root.id])}>
                      Index again
                    </button>
                    {root.missing > 0 && (
                      <button type="button" disabled={busy} onClick={() => onRemoveMissing(root)}>
                        Forget {root.missing} missing
                      </button>
                    )}
                    <button type="button" disabled={busy} onClick={() => onRemove(root)}>
                      Remove from library
                    </button>
                  </div>
                )}
              </li>
            );
          })}
        </ul>
        <button type="button" className="add" disabled={busy} onClick={onAdd}>
          <Icon name="plus" /> Add folder
        </button>
      </section>
      <section aria-labelledby="tags">
        <header>
          <h2 id="tags">Tags</h2>
          {query.tags.length > 0 && (
            <button type="button" className="quiet" onClick={() => onQuery({ tags: [] })}>
              Clear
            </button>
          )}
        </header>
        {facets.tags.length === 0 ? (
          <p className="hint">Select a sample to give it tags.</p>
        ) : (
          <ul className="tags">
            {facets.tags.map((tag) => (
              <li key={tag.name}>
                <button type="button" aria-pressed={query.tags.includes(tag.name)} onClick={() => toggleTag(tag.name)}>
                  {tag.name} <span>{tag.count}</span>
                </button>
              </li>
            ))}
          </ul>
        )}
      </section>
    </aside>
  );
}
