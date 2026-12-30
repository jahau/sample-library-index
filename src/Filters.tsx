import { useEffect, useState } from "react";
import type { Facets, Query } from "./api.ts";
import { channels, sampleRate } from "./format.ts";
import { Icon } from "./Icons.tsx";

const LENGTHS: Record<string, Pick<Query, "minMs" | "maxMs">> = {
  "": { minMs: null, maxMs: null },
  "Under 1 s": { minMs: null, maxMs: 999 },
  "1–5 s": { minMs: 1000, maxMs: 5000 },
  "5–30 s": { minMs: 5001, maxMs: 30_000 },
  "Over 30 s": { minMs: 30_001, maxMs: null },
};

export function Filters({
  query,
  facets,
  onQuery,
}: {
  query: Query;
  facets: Facets;
  onQuery: (change: Partial<Query>) => void;
}) {
  const [text, setText] = useState(query.text);
  useEffect(() => {
    if (text === query.text) return;
    const timer = setTimeout(() => onQuery({ text }), 150);
    return () => clearTimeout(timer);
  }, [text, query.text, onQuery]);

  const length =
    Object.keys(LENGTHS).find((k) => LENGTHS[k]?.minMs === query.minMs && LENGTHS[k].maxMs === query.maxMs) ?? "";
  const number = (value: string) => (value === "" ? null : Number(value));
  const active =
    query.format ?? query.sampleRate ?? query.channels ?? query.problem ?? (length || query.favorites || text || null);
  return (
    <div className="filters" role="search">
      <input
        type="search"
        aria-label="Search names, folders and tags"
        placeholder="Search names, folders and tags"
        value={text}
        maxLength={200}
        onChange={(e) => setText(e.target.value)}
      />
      <button
        type="button"
        className="toggle"
        aria-pressed={query.favorites}
        onClick={() => onQuery({ favorites: !query.favorites })}
      >
        <Icon name="star" filled={query.favorites} /> Favorites
      </button>
      <select aria-label="Format" value={query.format ?? ""} onChange={(e) => onQuery({ format: e.target.value || null })}>
        <option value="">Any format</option>
        <option value="wav">WAV</option>
        <option value="aiff">AIFF</option>
        <option value="flac">FLAC</option>
      </select>
      <select aria-label="Length" value={length} onChange={(e) => onQuery(LENGTHS[e.target.value] ?? {})}>
        {Object.keys(LENGTHS).map((name) => (
          <option key={name} value={name}>
            {name || "Any length"}
          </option>
        ))}
      </select>
      <select
        aria-label="Sample rate"
        value={query.sampleRate ?? ""}
        onChange={(e) => onQuery({ sampleRate: number(e.target.value) })}
      >
        <option value="">Any rate</option>
        {facets.sampleRates.map((rate) => (
          <option key={rate} value={rate}>
            {sampleRate(rate)}
          </option>
        ))}
      </select>
      <select
        aria-label="Channels"
        value={query.channels ?? ""}
        onChange={(e) => onQuery({ channels: number(e.target.value) })}
      >
        <option value="">Any channels</option>
        {facets.channels.map((count) => (
          <option key={count} value={count}>
            {channels(count)}
          </option>
        ))}
      </select>
      <select
        aria-label="Problems"
        value={query.problem ?? ""}
        onChange={(e) => onQuery({ problem: (e.target.value || null) as Query["problem"] })}
      >
        <option value="">All files</option>
        <option value="unreadable">Unreadable</option>
        <option value="missing">Missing</option>
      </select>
      {active !== null && (
        <button
          type="button"
          className="quiet"
          onClick={() => {
            setText("");
            onQuery({ text: "", favorites: false, format: null, minMs: null, maxMs: null, sampleRate: null, channels: null, problem: null });
          }}
        >
          Reset
        </button>
      )}
    </div>
  );
}
