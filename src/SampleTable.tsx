import type { KeyboardEvent } from "react";
import type { Page, Query, Root, Sample, SortKey } from "./api.ts";
import { bytes, channels, duration, encoding, folderOf, plural, sampleRate } from "./format.ts";
import { Icon } from "./Icons.tsx";

const COLUMNS: [SortKey, string][] = [
  ["name", "Name"],
  ["duration", "Length"],
  ["sampleRate", "Rate"],
  ["channels", "Channels"],
  ["size", "Size"],
];

export function SampleTable({
  page,
  roots,
  query,
  selectedId,
  playingId,
  onQuery,
  onSelect,
  onPlay,
  onFavorite,
}: {
  page: Page;
  roots: Root[];
  query: Query;
  selectedId: number | null;
  playingId: number | null;
  onQuery: (change: Partial<Query>) => void;
  onSelect: (id: number) => void;
  onPlay: (sample: Sample) => void;
  onFavorite: (sample: Sample) => void;
}) {
  const disconnected = new Set(roots.filter((r) => r.state === "disconnected").map((r) => r.id));
  const sort = (key: SortKey) =>
    onQuery({ sort: key, descending: query.sort === key ? !query.descending : false });
  // Arrow keys move between the names, like in a list.
  const move = (e: KeyboardEvent<HTMLTableSectionElement>) => {
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    const target = e.target as HTMLElement;
    if (!target.matches("button.sample")) return;
    const row = target.closest("tr");
    const next = e.key === "ArrowDown" ? row?.nextElementSibling : row?.previousElementSibling;
    const button = next?.querySelector<HTMLButtonElement>("button.sample");
    if (!button) return;
    e.preventDefault();
    button.focus();
    button.click();
  };
  const last = Math.min(page.total, query.offset + page.samples.length);
  return (
    <>
      <div className="table" tabIndex={-1}>
        <table>
          <caption className="sr-only">Samples</caption>
          <thead>
            <tr>
              <th scope="col" className="tools">
                <span className="sr-only">Play and favorite</span>
              </th>
              {COLUMNS.map(([key, label]) => {
                const active = query.sort === key;
                return (
                  <th
                    key={key}
                    scope="col"
                    className={key}
                    aria-sort={active ? (query.descending ? "descending" : "ascending") : undefined}
                  >
                    <button type="button" onClick={() => sort(key)}>
                      {label}
                      {active && <Icon name={query.descending ? "down" : "up"} />}
                    </button>
                  </th>
                );
              })}
              <th scope="col" className="format">
                Format
              </th>
              <th scope="col" className="tag-cell">
                Tags
              </th>
            </tr>
          </thead>
          <tbody onKeyDown={move}>
            {page.samples.map((s) => {
              const playing = playingId === s.id;
              const off = disconnected.has(s.rootId);
              return (
                <tr
                  key={s.id}
                  className={[selectedId === s.id && "selected", (s.missing || off) && "away"].filter(Boolean).join(" ") || undefined}
                >
                  <td className="tools">
                    <button
                      type="button"
                      className="icon"
                      aria-label={`${playing ? "Stop" : "Play"} ${s.name}`}
                      disabled={off || s.missing || s.error !== null}
                      onClick={() => onPlay(s)}
                    >
                      <Icon name={playing ? "stop" : "play"} filled />
                    </button>
                    <button
                      type="button"
                      className="icon star"
                      aria-label={`Favorite ${s.name}`}
                      aria-pressed={s.favorite}
                      onClick={() => onFavorite(s)}
                    >
                      <Icon name="star" filled={s.favorite} />
                    </button>
                  </td>
                  <td className="name">
                    <div>
                      <button
                        type="button"
                        className="sample"
                        aria-current={selectedId === s.id || undefined}
                        onClick={() => onSelect(s.id)}
                      >
                        <span>{s.name}</span>
                        <span className="folder">{folderOf(s.relPath)}</span>
                      </button>
                      {s.duplicate && <span className="mark">Duplicate</span>}
                      {s.missing && <span className="mark warn">Missing</span>}
                      {off && <span className="mark warn">Disconnected</span>}
                      {s.error !== null && (
                        <span className="mark warn" title={s.error}>
                          Unreadable
                        </span>
                      )}
                    </div>
                  </td>
                  <td className="number">{duration(s.durationMs)}</td>
                  <td className="number">{sampleRate(s.sampleRate)}</td>
                  <td>{channels(s.channels)}</td>
                  <td className="number">{bytes(s.size)}</td>
                  <td>{encoding(s)}</td>
                  <td className="tag-cell">{s.tags.join(", ")}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
        {page.total === 0 && <p className="empty">No samples match. Change the search or reset the filters.</p>}
      </div>
      <div className="pager">
        <span role="status">
          {page.total <= page.samples.length
            ? plural(page.total, "sample")
            : `${(query.offset + 1).toLocaleString("en")}–${last.toLocaleString("en")} of ${plural(page.total, "sample")}`}
        </span>
        {page.total > query.limit && (
          <>
            <button type="button" disabled={query.offset === 0} onClick={() => onQuery({ offset: Math.max(0, query.offset - query.limit) })}>
              Previous
            </button>
            <button type="button" disabled={last >= page.total} onClick={() => onQuery({ offset: query.offset + query.limit })}>
              Next
            </button>
          </>
        )}
      </div>
    </>
  );
}
