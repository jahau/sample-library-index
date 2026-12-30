import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { type DuplicateGroup, type Job, type Overview, type Page, type Query, type Root, type Sample, api } from "./api.ts";
import { Details } from "./Details.tsx";
import { Dialog } from "./Dialog.tsx";
import { Duplicates } from "./Duplicates.tsx";
import { Filters } from "./Filters.tsx";
import { plural } from "./format.ts";
import { Icon } from "./Icons.tsx";
import { JobBar } from "./JobBar.tsx";
import { type Preview, Player, decodePreview } from "./player.ts";
import { SampleTable } from "./SampleTable.tsx";
import { Sidebar } from "./Sidebar.tsx";

const EVERYTHING: Query = {
  text: "",
  rootId: null,
  format: null,
  tags: [],
  favorites: false,
  minMs: null,
  maxMs: null,
  sampleRate: null,
  channels: null,
  problem: null,
  sort: "name",
  descending: false,
  offset: 0,
  limit: 200,
};

type Open = { kind: "export" } | { kind: "remove" | "forget"; root: Root } | null;

export function App() {
  const [overview, setOverview] = useState<Overview | null>(null);
  const [query, setQuery] = useState(EVERYTHING);
  const [page, setPage] = useState<Page | null>(null);
  const [groups, setGroups] = useState<DuplicateGroup[]>([]);
  const [view, setView] = useState<"samples" | "duplicates">("samples");
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [preview, setPreview] = useState<{ id: number; audio: Preview } | null>(null);
  const [playingId, setPlayingId] = useState<number | null>(null);
  const [job, setJob] = useState<Job | null>(null);
  const [message, setMessage] = useState<{ text: string; error: boolean } | null>(null);
  const [open, setOpen] = useState<Open>(null);
  const [exportFormat, setExportFormat] = useState<"csv" | "json">("csv");
  const [fullPaths, setFullPaths] = useState(false);
  const [version, setVersion] = useState(0);
  const [player] = useState(() => new Player());
  const playRequest = useRef(0);

  const fail = useCallback((e: unknown) => setMessage({ text: String(e), error: true }), []);
  const refresh = useCallback(() => setVersion((v) => v + 1), []);
  /** A change of any filter starts again from the first page. */
  const changeQuery = useCallback((change: Partial<Query>) => setQuery((q) => ({ ...q, offset: 0, ...change })), []);

  useEffect(() => {
    let current = true;
    Promise.all([api.overview(), api.duplicateGroups()])
      .then(([next, found]) => {
        if (!current) return;
        setOverview(next);
        setGroups(found);
        // Tags and folders that no longer exist must not stay as hidden filters.
        setQuery((q) => {
          const tags = q.tags.filter((t) => next.facets.tags.some((f) => f.name === t));
          const rootId = next.roots.some((r) => r.id === q.rootId) ? q.rootId : null;
          return tags.length === q.tags.length && rootId === q.rootId ? q : { ...q, tags, rootId, offset: 0 };
        });
      })
      .catch(fail);
    return () => {
      current = false;
    };
  }, [version, fail]);

  useEffect(() => {
    let current = true;
    api
      .search(query)
      .then((next) => current && setPage(next))
      .catch(fail);
    return () => {
      current = false;
    };
  }, [query, version, fail]);

  const loaded = overview !== null && page !== null;
  const total = page?.total ?? 0;
  const announced = useRef(false);
  useEffect(() => {
    if (!loaded || announced.current) return;
    announced.current = true;
    api.ready(total).catch(fail);
  }, [loaded, total, fail]);

  const running = job?.state === "running";
  useEffect(() => {
    if (!running) return;
    const timer = setInterval(() => {
      api
        .jobStatus()
        .then((next) => {
          setJob(next);
          if (next?.state !== "running") refresh();
        })
        .catch(fail);
    }, 200);
    return () => clearInterval(timer);
  }, [running, refresh, fail]);

  const startJob = (start: Promise<unknown>) => {
    setMessage(null);
    start
      .then(() => api.jobStatus())
      .then(setJob)
      .then(refresh)
      .catch(fail);
  };

  const stop = useCallback(() => {
    playRequest.current++;
    player.stop();
    setPlayingId(null);
  }, [player]);
  useEffect(() => () => player.stop(), [player]);

  const play = async (sample: Sample) => {
    setSelectedId(sample.id);
    if (playingId === sample.id) {
      stop();
      return;
    }
    stop();
    const request = playRequest.current;
    try {
      const audio = decodePreview(await api.preview(sample.id));
      if (request !== playRequest.current) return;
      setPreview({ id: sample.id, audio });
      setPlayingId(sample.id);
      setMessage((m) => (m?.error ? null : m));
      await player.play(audio, () => setPlayingId((id) => (id === sample.id ? null : id)));
    } catch (e) {
      if (request !== playRequest.current) return;
      setPlayingId(null);
      fail(e);
    }
  };

  const addFolder = () => {
    api
      .addRoot()
      .then((id) => {
        if (id === null) return;
        startJob(api.startIndexing([id]));
      })
      .catch(fail);
  };
  const saveTags = async (sample: Sample, tags: string[]) => {
    try {
      await api.setTags(sample.id, tags);
      setMessage(null);
      refresh();
      return true;
    } catch (e) {
      fail(e);
      return false;
    }
  };
  const confirm = () => {
    setOpen(null);
    if (open?.kind === "export") {
      api
        .exportIndex(exportFormat, fullPaths)
        .then((count) => count !== null && setMessage({ text: `Exported ${plural(count, "sample")}.`, error: false }))
        .catch(fail);
    } else if (open) {
      const { id } = open.root;
      (open.kind === "remove" ? api.removeRoot(id) : api.removeMissing(id)).then(refresh).catch(fail);
    }
  };

  const selected = useMemo(() => page?.samples.find((s) => s.id === selectedId), [page, selectedId]);

  if (!overview || !page) {
    return message ? (
      <p className="fatal" role="alert">
        {message.text}
      </p>
    ) : null;
  }
  const { roots, facets } = overview;
  const busy = running;
  return (
    <div className="app">
      <Sidebar
        overview={overview}
        query={query}
        busy={busy}
        onQuery={(change) => {
          setView("samples");
          changeQuery(change);
        }}
        onAdd={addFolder}
        onIndex={(ids) => startJob(api.startIndexing(ids))}
        onRemove={(root) => setOpen({ kind: "remove", root })}
        onRemoveMissing={(root) => setOpen({ kind: "forget", root })}
      />
      <main>
        <h1 className="sr-only">Sample Library Index</h1>
        <nav aria-label="Views">
          <button type="button" aria-current={view === "samples" ? "page" : undefined} onClick={() => setView("samples")}>
            Samples
          </button>
          <button
            type="button"
            aria-current={view === "duplicates" ? "page" : undefined}
            onClick={() => setView("duplicates")}
          >
            Duplicates{groups.length > 0 && <span className="count">{groups.length}</span>}
          </button>
          <button type="button" className="export" disabled={roots.length === 0} onClick={() => setOpen({ kind: "export" })}>
            Export…
          </button>
        </nav>
        {message && (
          <div className={message.error ? "message error" : "message"}>
            <span role={message.error ? "alert" : "status"}>{message.text}</span>
            <button type="button" className="icon" aria-label="Close message" onClick={() => setMessage(null)}>
              <Icon name="close" />
            </button>
          </div>
        )}
        {view === "duplicates" ? (
          <Duplicates
            groups={groups}
            roots={roots}
            busy={busy}
            onCheck={() => startJob(api.startDuplicateCheck())}
            onShow={(file) => {
              setQuery({ ...EVERYTHING, rootId: file.rootId, text: file.relPath.slice(0, 200) });
              setSelectedId(file.id);
              setView("samples");
            }}
          />
        ) : roots.length === 0 ? (
          <div className="welcome">
            <h2>Index your own samples</h2>
            <p>
              Choose a folder with WAV, AIFF or FLAC files. The index stays on this computer, and your files are only
              read, never changed.
            </p>
            <button type="button" className="primary" disabled={busy} onClick={addFolder}>
              Add folder
            </button>
          </div>
        ) : (
          <>
            <Filters query={query} facets={facets} onQuery={changeQuery} />
            <SampleTable
              page={page}
              roots={roots}
              query={query}
              selectedId={selectedId}
              playingId={playingId}
              onQuery={changeQuery}
              onSelect={setSelectedId}
              onPlay={(s) => void play(s)}
              onFavorite={(s) => void api.setFavorite(s.id, !s.favorite).then(refresh, fail)}
            />
          </>
        )}
        {job && <JobBar job={job} onCancel={() => void api.cancelJob().catch(fail)} onClose={() => setJob(null)} />}
        {view === "samples" && selected && (
          <Details
            key={selected.id}
            sample={selected}
            root={roots.find((r) => r.id === selected.rootId)}
            player={player}
            preview={preview?.id === selected.id ? preview.audio : null}
            playing={playingId === selected.id}
            knownTags={facets.tags.map((t) => t.name)}
            onPlay={() => void play(selected)}
            onTags={(tags) => saveTags(selected, tags)}
          />
        )}
      </main>
      {open?.kind === "export" && (
        <Dialog title="Export the index" action="Choose file…" onAction={confirm} onClose={() => setOpen(null)}>
          <fieldset>
            <legend>Format</legend>
            <label>
              <input type="radio" name="format" checked={exportFormat === "csv"} onChange={() => setExportFormat("csv")} />
              CSV, for spreadsheets
            </label>
            <label>
              <input type="radio" name="format" checked={exportFormat === "json"} onChange={() => setExportFormat("json")} />
              JSON, for other programs
            </label>
          </fieldset>
          <label>
            <input type="checkbox" checked={fullPaths} onChange={(e) => setFullPaths(e.target.checked)} />
            Include where the folders are on this computer
          </label>
          <p className="hint">The file lists all samples with their names, tags and metadata. It contains no audio.</p>
        </Dialog>
      )}
      {open?.kind === "remove" && (
        <Dialog title={`Remove “${open.root.name}”?`} action="Remove from library" danger onAction={confirm} onClose={() => setOpen(null)}>
          <p>
            The app forgets {plural(open.root.samples, "sample")} with their tags and favorites. The files on the disk
            are not touched.
          </p>
        </Dialog>
      )}
      {open?.kind === "forget" && (
        <Dialog title={`Forget ${plural(open.root.missing, "missing sample")}?`} action="Forget" danger onAction={confirm} onClose={() => setOpen(null)}>
          <p>
            These files were not found in “{open.root.name}” when it was last indexed. Their tags and favorites are
            removed from the index.
          </p>
        </Dialog>
      )}
    </div>
  );
}
