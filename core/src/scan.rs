//! Finds audio files in a library folder and stores what their headers say.

use crate::audio;
use crate::db::{Index, RootState, now, root_state};
use crate::{Cancel, Error, Result};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use std::fs::Metadata;
use std::path::PathBuf;
use std::time::UNIX_EPOCH;

/// Folders nested deeper than this are skipped and reported.
pub const MAX_DEPTH: usize = 64;
/// Results are saved after this many files, so a cancelled run keeps what it has done.
const BATCH: usize = 200;
const MAX_NOTES: usize = 100;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanReport {
    pub found: u64,
    pub added: u64,
    pub updated: u64,
    pub unchanged: u64,
    pub unreadable: u64,
    pub missing: u64,
    /// Symbolic links and Windows junctions. They are never followed.
    pub links_skipped: u64,
    /// Folders and file names that could not be read. At most 100 are listed.
    pub notes: Vec<String>,
    pub notes_left_out: u64,
}

impl ScanReport {
    fn note(&mut self, text: String) {
        if self.notes.len() < MAX_NOTES {
            self.notes.push(text);
        } else {
            self.notes_left_out += 1;
        }
    }
}

struct Entry {
    rel_path: String,
    path: PathBuf,
    size: i64,
    modified_ns: i64,
}

pub(crate) fn modified_ns(meta: &Metadata) -> i64 {
    let Ok(time) = meta.modified() else { return 0 };
    match time.duration_since(UNIX_EPOCH) {
        Ok(after) => i64::try_from(after.as_nanos()).unwrap_or(i64::MAX),
        Err(before) => -i64::try_from(before.duration().as_nanos()).unwrap_or(i64::MAX),
    }
}

/// Indexes one folder. `progress` gets the number of audio files handled so far.
///
/// Files that are gone are marked as missing, not removed, so tags and favorites survive a
/// disconnected drive. Nothing is marked after a cancelled run.
pub fn index_root(
    index: &mut Index,
    root_id: i64,
    cancel: &Cancel,
    mut progress: impl FnMut(&ScanReport),
) -> Result<ScanReport> {
    let root = index.root_path(root_id)?;
    let known: i64 = index.conn.query_row(
        "SELECT count(*) FROM samples WHERE root_id = ?1",
        [root_id],
        |r| r.get(0),
    )?;
    if root_state(&root, known) == RootState::Disconnected {
        return Err(Error::Disconnected);
    }

    index.conn.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS seen (rel_path TEXT PRIMARY KEY) WITHOUT ROWID;
         CREATE TEMP TABLE IF NOT EXISTS unread (prefix TEXT NOT NULL);
         DELETE FROM seen; DELETE FROM unread;",
    )?;
    let mut report = ScanReport::default();
    let mut batch = Vec::with_capacity(BATCH);
    let mut folders = vec![(root.clone(), String::new(), 0usize)];
    while let Some((folder, prefix, depth)) = folders.pop() {
        cancel.check()?;
        let entries = match std::fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(e) if depth == 0 => return Err(e.into()),
            Err(e) => {
                report.note(format!("{prefix} could not be opened: {e}"));
                unread(&index.conn, &prefix)?;
                continue;
            }
        };
        for entry in entries {
            cancel.check()?;
            let entry = match entry {
                Ok(entry) => entry,
                Err(e) => {
                    report.note(format!("{prefix} could not be read completely: {e}"));
                    unread(&index.conn, &prefix)?;
                    break;
                }
            };
            let file_name = entry.file_name();
            let Some(name) = file_name.to_str() else {
                report.note(format!(
                    "{prefix}{} was skipped: the name is not valid Unicode",
                    file_name.to_string_lossy()
                ));
                continue;
            };
            let rel_path = format!("{prefix}{name}");
            // This does not follow links. Windows junctions count as links too.
            let kind = match entry.file_type() {
                Ok(kind) => kind,
                Err(e) => {
                    report.note(format!("{rel_path} could not be read: {e}"));
                    unread(&index.conn, &rel_path)?;
                    continue;
                }
            };
            if kind.is_symlink() {
                report.links_skipped += 1;
            } else if kind.is_dir() {
                if depth == MAX_DEPTH {
                    report.note(format!("{rel_path} was skipped: too many nested folders"));
                } else {
                    folders.push((entry.path(), format!("{rel_path}/"), depth + 1));
                }
            } else if kind.is_file() && audio::has_audio_extension(name) {
                match entry.metadata() {
                    Ok(meta) => batch.push(Entry {
                        path: entry.path(),
                        size: i64::try_from(meta.len()).unwrap_or(i64::MAX),
                        modified_ns: modified_ns(&meta),
                        rel_path,
                    }),
                    Err(e) => {
                        report.note(format!("{rel_path} could not be read: {e}"));
                        unread(&index.conn, &rel_path)?;
                    }
                }
                if batch.len() == BATCH {
                    save(
                        index,
                        root_id,
                        &mut batch,
                        cancel,
                        &mut report,
                        &mut progress,
                    )?;
                }
            }
        }
    }
    save(
        index,
        root_id,
        &mut batch,
        cancel,
        &mut report,
        &mut progress,
    )?;

    // The drive may have been unplugged during the run. Then an unseen file is not a missing file.
    if root_state(&root, known) == RootState::Disconnected {
        return Err(Error::Disconnected);
    }
    let tx = index.conn.transaction()?;
    report.missing = tx.execute(
        "UPDATE samples SET missing = 1 WHERE root_id = ?1
         AND rel_path NOT IN (SELECT rel_path FROM seen)
         AND NOT EXISTS (SELECT 1 FROM unread
                         WHERE substr(samples.rel_path, 1, length(prefix)) = prefix)",
        [root_id],
    )? as u64;
    tx.execute(
        "UPDATE roots SET indexed_at = ?2 WHERE id = ?1",
        params![root_id, now()],
    )?;
    tx.commit()?;
    progress(&report);
    Ok(report)
}

/// Remembers a path that could not be read, so files below it are not marked as missing.
fn unread(conn: &Connection, prefix: &str) -> Result<()> {
    conn.execute("INSERT INTO unread VALUES (?1)", [prefix])?;
    Ok(())
}

fn save(
    index: &mut Index,
    root_id: i64,
    batch: &mut Vec<Entry>,
    cancel: &Cancel,
    report: &mut ScanReport,
    progress: &mut impl FnMut(&ScanReport),
) -> Result<()> {
    let tx = index.conn.transaction()?;
    let mut cancelled = false;
    for entry in batch.drain(..) {
        if cancel.is_cancelled() {
            cancelled = true;
            break;
        }
        save_one(&tx, root_id, &entry, report)?;
        report.found += 1;
        if report.found.is_multiple_of(20) {
            progress(report);
        }
    }
    tx.commit()?;
    progress(report);
    if cancelled {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}

fn save_one(conn: &Connection, root_id: i64, entry: &Entry, report: &mut ScanReport) -> Result<()> {
    let known: Option<(i64, i64, i64, bool)> = conn
        .prepare_cached(
            "SELECT id, size, modified_ns, error IS NOT NULL FROM samples
             WHERE root_id = ?1 AND rel_path = ?2",
        )?
        .query_row(params![root_id, entry.rel_path], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })
        .optional()?;
    if let Some((id, size, modified, failed)) = known
        && (size, modified) == (entry.size, entry.modified_ns)
    {
        conn.prepare_cached("UPDATE samples SET missing = 0 WHERE id = ?1 AND missing = 1")?
            .execute([id])?;
        report.unchanged += 1;
        report.unreadable += u64::from(failed);
        return seen(conn, &entry.rel_path);
    }

    let (info, error) = match audio::probe(&entry.path) {
        Ok(info) => (Some(info), None),
        Err(e) => {
            report.unreadable += 1;
            (None, Some(e.to_string()))
        }
    };
    let name = entry.rel_path.rsplit('/').next().unwrap_or(&entry.rel_path);
    // An update keeps the row, and with it the tags and the favorite mark.
    conn.prepare_cached(
        "INSERT INTO samples (root_id, rel_path, name, size, modified_ns, format, duration_ms,
                              sample_rate, channels, bits, error)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
         ON CONFLICT (root_id, rel_path) DO UPDATE SET
            size = excluded.size, modified_ns = excluded.modified_ns, format = excluded.format,
            duration_ms = excluded.duration_ms, sample_rate = excluded.sample_rate,
            channels = excluded.channels, bits = excluded.bits, error = excluded.error,
            sha256 = NULL, missing = 0",
    )?
    .execute(params![
        root_id,
        entry.rel_path,
        name,
        entry.size,
        entry.modified_ns,
        info.as_ref().map(|i| i.format.as_str()),
        info.as_ref().and_then(audio::AudioInfo::duration_ms),
        info.as_ref().map(|i| i.sample_rate),
        info.as_ref().map(|i| i.channels),
        info.as_ref().and_then(|i| i.bits_per_sample),
        error,
    ])?;
    if known.is_some() {
        report.updated += 1;
    } else {
        report.added += 1;
    }
    seen(conn, &entry.rel_path)
}

fn seen(conn: &Connection, rel_path: &str) -> Result<()> {
    conn.prepare_cached("INSERT OR IGNORE INTO seen VALUES (?1)")?
        .execute([rel_path])?;
    Ok(())
}
