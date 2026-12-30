//! Finds files with exactly the same content.
//!
//! The comparison uses SHA-256 of the whole file. It finds identical files only. Two recordings
//! that sound the same but differ in one byte, for example in a tag, are not duplicates here.

use crate::db::{Index, RootState, root_state};
use crate::scan::modified_ns;
use crate::{Cancel, Error, Result};
use rusqlite::params;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;

const BUFFER: usize = 256 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HashReport {
    pub files: u64,
    pub files_total: u64,
    pub bytes: u64,
    pub bytes_total: u64,
    /// Files in folders that are not available now.
    pub disconnected: u64,
    /// Files that could not be read, or that changed after they were indexed.
    pub skipped: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct DuplicateGroup {
    pub sha256: String,
    pub size: i64,
    pub files: Vec<DuplicateFile>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateFile {
    pub id: i64,
    pub root_id: i64,
    pub rel_path: String,
}

/// SHA-256 of a stream as lowercase hex. Only one small buffer is in memory at a time.
pub fn hash_stream(
    mut reader: impl Read,
    cancel: &Cancel,
    mut on_bytes: impl FnMut(u64),
) -> Result<(String, u64)> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; BUFFER];
    let mut total = 0;
    loop {
        cancel.check()?;
        let n = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.into()),
        };
        hasher.update(&buffer[..n]);
        total += n as u64;
        on_bytes(n as u64);
    }
    let hex = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok((hex, total))
}

/// Hashes the files that can have a duplicate: only those that share their size with another file.
/// Finished hashes are saved one by one, so a cancelled run continues where it stopped.
pub fn hash_candidates(
    index: &mut Index,
    cancel: &Cancel,
    mut progress: impl FnMut(&HashReport),
) -> Result<HashReport> {
    let mut candidates = {
        let mut statement = index.conn.prepare(
            "SELECT id, root_id, rel_path, size, modified_ns FROM samples
             WHERE missing = 0 AND sha256 IS NULL AND size > 0 AND size IN (
                SELECT size FROM samples WHERE missing = 0 GROUP BY size HAVING count(*) > 1)
             ORDER BY root_id, rel_path",
        )?;
        let rows = statement.query_map([], |r| {
            Ok(Candidate {
                id: r.get(0)?,
                root_id: r.get(1)?,
                rel_path: r.get(2)?,
                size: r.get(3)?,
                modified_ns: r.get(4)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    let mut report = HashReport::default();
    let mut roots = HashMap::new();
    for (id, path) in index.root_paths()? {
        if root_state(&path, 1) == RootState::Available {
            roots.insert(id, path);
        }
    }
    let all = candidates.len();
    candidates.retain(|c| roots.contains_key(&c.root_id));
    report.disconnected = (all - candidates.len()) as u64;
    report.files_total = candidates.len() as u64;
    report.bytes_total = candidates.iter().map(|c| c.size as u64).sum();
    progress(&report);

    for candidate in &candidates {
        cancel.check()?;
        let path = roots[&candidate.root_id].join(&candidate.rel_path);
        let before = report.bytes;
        let hash = hash_unchanged(&path, candidate, cancel, |n| {
            report.bytes += n;
            progress(&report);
        });
        match hash {
            Ok(Some(hash)) => {
                index.conn.execute(
                    "UPDATE samples SET sha256 = ?2 WHERE id = ?1 AND size = ?3 AND modified_ns = ?4",
                    params![candidate.id, hash, candidate.size, candidate.modified_ns],
                )?;
            }
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Ok(None) | Err(_) => report.skipped += 1,
        }
        report.bytes = before + candidate.size as u64;
        report.files += 1;
        progress(&report);
    }
    Ok(report)
}

struct Candidate {
    id: i64,
    root_id: i64,
    rel_path: String,
    size: i64,
    modified_ns: i64,
}

/// `None` if the file is not the one that was indexed, or changes while it is read.
fn hash_unchanged(
    path: &Path,
    expected: &Candidate,
    cancel: &Cancel,
    on_bytes: impl FnMut(u64),
) -> Result<Option<String>> {
    let same = || -> Result<bool> {
        let meta = path.symlink_metadata()?;
        Ok(meta.is_file()
            && meta.len() == expected.size as u64
            && modified_ns(&meta) == expected.modified_ns)
    };
    if !same()? {
        return Ok(None);
    }
    // A file that keeps growing must not be read forever.
    let reader = File::open(path)?.take(expected.size as u64 + 1);
    let (hash, bytes) = hash_stream(reader, cancel, on_bytes)?;
    Ok((bytes == expected.size as u64 && same()?).then_some(hash))
}

/// Groups of identical files, those that take the most space first.
pub fn groups(index: &Index, limit: u32) -> Result<Vec<DuplicateGroup>> {
    let mut statement = index.conn.prepare(
        "WITH g AS (SELECT sha256, size, count(*) AS n FROM samples
                    WHERE missing = 0 AND sha256 IS NOT NULL
                    GROUP BY sha256, size HAVING n > 1
                    ORDER BY size * (n - 1) DESC, sha256 LIMIT ?1)
         SELECT g.sha256, g.size, s.id, s.root_id, s.rel_path
         FROM g JOIN samples s ON s.sha256 = g.sha256 AND s.missing = 0
         ORDER BY g.size * (g.n - 1) DESC, g.sha256, s.root_id, s.rel_path",
    )?;
    let mut rows = statement.query([limit])?;
    let mut groups: Vec<DuplicateGroup> = Vec::new();
    while let Some(r) = rows.next()? {
        let sha256: String = r.get(0)?;
        if groups.last().is_none_or(|g| g.sha256 != sha256) {
            groups.push(DuplicateGroup {
                sha256,
                size: r.get(1)?,
                files: Vec::new(),
            });
        }
        if let Some(group) = groups.last_mut() {
            group.files.push(DuplicateFile {
                id: r.get(2)?,
                root_id: r.get(3)?,
                rel_path: r.get(4)?,
            });
        }
    }
    Ok(groups)
}
