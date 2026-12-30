import { invoke } from "@tauri-apps/api/core";

export interface Root {
  id: number;
  path: string;
  name: string;
  indexedAt: number | null;
  samples: number;
  missing: number;
  state: "available" | "disconnected";
}
export interface Facets {
  sampleRates: number[];
  channels: number[];
  tags: { name: string; count: number }[];
}
export interface Overview {
  roots: Root[];
  facets: Facets;
}
export interface Sample {
  id: number;
  rootId: number;
  relPath: string;
  name: string;
  size: number;
  format: string | null;
  durationMs: number | null;
  sampleRate: number | null;
  channels: number | null;
  bits: number | null;
  error: string | null;
  favorite: boolean;
  missing: boolean;
  duplicate: boolean;
  tags: string[];
}
export type SortKey = "name" | "duration" | "sampleRate" | "channels" | "size";
export interface Query {
  text: string;
  rootId: number | null;
  format: string | null;
  tags: string[];
  favorites: boolean;
  minMs: number | null;
  maxMs: number | null;
  sampleRate: number | null;
  channels: number | null;
  problem: "unreadable" | "missing" | null;
  sort: SortKey;
  descending: boolean;
  offset: number;
  limit: number;
}
export interface Page {
  total: number;
  samples: Sample[];
}
export interface DuplicateGroup {
  sha256: string;
  size: number;
  files: { id: number; rootId: number; relPath: string }[];
}
export interface ScanReport {
  found: number;
  added: number;
  updated: number;
  unchanged: number;
  unreadable: number;
  missing: number;
  linksSkipped: number;
  notes: string[];
  notesLeftOut: number;
}
export interface HashReport {
  files: number;
  filesTotal: number;
  bytes: number;
  bytesTotal: number;
  disconnected: number;
  skipped: number;
}
export interface Job {
  kind: "indexing" | "duplicates";
  state: "running" | "done" | "cancelled" | "failed";
  current: string | null;
  files: number;
  folders: { name: string; report: ScanReport | null; error: string | null }[];
  hashing: HashReport | null;
  error: string | null;
}

export const api = {
  overview: () => invoke<Overview>("overview"),
  search: (query: Query) => invoke<Page>("search", { query }),
  addRoot: () => invoke<number | null>("add_root"),
  removeRoot: (rootId: number) => invoke<null>("remove_root", { rootId }),
  removeMissing: (rootId: number) => invoke<number>("remove_missing", { rootId }),
  setTags: (sampleId: number, tags: string[]) => invoke<string[]>("set_tags", { sampleId, tags }),
  setFavorite: (sampleId: number, favorite: boolean) =>
    invoke<null>("set_favorite", { sampleId, favorite }),
  preview: (sampleId: number) => invoke<ArrayBuffer>("preview", { sampleId }),
  duplicateGroups: () => invoke<DuplicateGroup[]>("duplicate_groups"),
  startIndexing: (rootIds: number[]) => invoke<null>("start_indexing", { rootIds }),
  startDuplicateCheck: () => invoke<null>("start_duplicate_check"),
  jobStatus: () => invoke<Job | null>("job_status"),
  cancelJob: () => invoke<null>("cancel_job"),
  exportIndex: (format: "csv" | "json", fullPaths: boolean) =>
    invoke<number | null>("export_index", { format, fullPaths }),
  ready: (samples: number) => invoke<null>("ready", { samples }),
};
