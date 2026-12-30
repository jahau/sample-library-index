//! The local index database: library folders, samples, tags and favorites.

use crate::{Error, Result};
use rusqlite::{Connection, OptionalExtension, Row, params, params_from_iter, types::Value};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Each step moves the database one format forward. Published steps never change; add new ones.
const MIGRATIONS: [&str; 2] = [
    "CREATE TABLE roots (
        id INTEGER PRIMARY KEY,
        path TEXT NOT NULL UNIQUE,
        added_at INTEGER NOT NULL,
        indexed_at INTEGER
     );
     CREATE TABLE samples (
        id INTEGER PRIMARY KEY,
        root_id INTEGER NOT NULL REFERENCES roots(id) ON DELETE CASCADE,
        rel_path TEXT NOT NULL,
        name TEXT NOT NULL,
        size INTEGER NOT NULL,
        modified_ns INTEGER NOT NULL,
        format TEXT,
        duration_ms INTEGER,
        sample_rate INTEGER,
        channels INTEGER,
        bits INTEGER,
        error TEXT,
        sha256 TEXT,
        missing INTEGER NOT NULL DEFAULT 0,
        UNIQUE (root_id, rel_path)
     );
     CREATE INDEX samples_by_size ON samples (size);
     CREATE INDEX samples_by_hash ON samples (sha256) WHERE sha256 IS NOT NULL;",
    "ALTER TABLE samples ADD COLUMN favorite INTEGER NOT NULL DEFAULT 0;
     CREATE TABLE tags (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL UNIQUE COLLATE NOCASE
     );
     CREATE TABLE sample_tags (
        sample_id INTEGER NOT NULL REFERENCES samples(id) ON DELETE CASCADE,
        tag_id INTEGER NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
        PRIMARY KEY (sample_id, tag_id)
     ) WITHOUT ROWID;
     CREATE INDEX sample_tags_by_tag ON sample_tags (tag_id);",
];
pub const SCHEMA_VERSION: i64 = MIGRATIONS.len() as i64;

pub const MAX_TAG_LENGTH: usize = 50;
pub const MAX_TAGS_PER_SAMPLE: usize = 50;
pub const MAX_PAGE: u32 = 500;

pub struct Index {
    pub(crate) conn: Connection,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RootState {
    Available,
    /// The folder does not exist or cannot be read, or it is an empty mount point.
    Disconnected,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Root {
    pub id: i64,
    pub path: String,
    pub name: String,
    pub indexed_at: Option<i64>,
    pub samples: i64,
    pub missing: i64,
    pub state: RootState,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sample {
    pub id: i64,
    pub root_id: i64,
    pub rel_path: String,
    pub name: String,
    pub size: i64,
    pub format: Option<String>,
    pub duration_ms: Option<i64>,
    pub sample_rate: Option<i64>,
    pub channels: Option<i64>,
    pub bits: Option<i64>,
    /// Why the header could not be read.
    pub error: Option<String>,
    pub favorite: bool,
    /// The file was not found when its folder was last indexed.
    pub missing: bool,
    /// Another indexed file has the same content.
    pub duplicate: bool,
    pub tags: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Sort {
    #[default]
    Name,
    Duration,
    SampleRate,
    Channels,
    Size,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Problem {
    Unreadable,
    Missing,
}

/// Which samples to list. Empty fields do not limit the result.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Query {
    /// Every word must occur in the path or in a tag.
    pub text: String,
    pub root_id: Option<i64>,
    pub format: Option<String>,
    /// Samples must have all of these.
    pub tags: Vec<String>,
    pub favorites: bool,
    pub min_ms: Option<i64>,
    pub max_ms: Option<i64>,
    pub sample_rate: Option<i64>,
    pub channels: Option<i64>,
    pub problem: Option<Problem>,
    pub sort: Sort,
    pub descending: bool,
    pub offset: u32,
    pub limit: u32,
}

#[derive(Debug, Serialize)]
pub struct Page {
    pub total: i64,
    pub samples: Vec<Sample>,
}

#[derive(Debug, Serialize)]
pub struct TagCount {
    pub name: String,
    pub count: i64,
}

/// The values that occur in the index, for filter menus.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Facets {
    pub sample_rates: Vec<i64>,
    pub channels: Vec<i64>,
    pub tags: Vec<TagCount>,
}

pub(crate) fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

impl Index {
    /// Opens the database, creates it if needed, and moves an older format forward.
    pub fn open(path: &Path) -> Result<Self> {
        let mut conn = Connection::open(path)?;
        conn.busy_timeout(Duration::from_secs(10))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        let found = schema_version(&conn)?;
        if found > 0 && found < SCHEMA_VERSION {
            let copy = path.with_extension(format!("v{found}.bak"));
            conn.backup("main", &copy, None::<fn(rusqlite::backup::Progress)>)?;
        }
        migrate(&mut conn)?;
        conn.pragma_update(None, "foreign_keys", true)?;
        Ok(Self { conn })
    }

    pub fn schema_version(&self) -> Result<i64> {
        schema_version(&self.conn)
    }

    /// Adds a library folder. Folders inside each other are refused, because every file would be
    /// listed twice and look like a duplicate of itself.
    pub fn add_root(&self, path: &Path) -> Result<i64> {
        let path = path.canonicalize()?;
        if !path.is_dir() {
            return Err(Error::Invalid("Choose a folder.".into()));
        }
        let text = path
            .to_str()
            .ok_or_else(|| Error::Invalid("The folder name is not valid Unicode.".into()))?;
        for (_, known) in self.root_paths()? {
            if known == path {
                return Err(Error::Invalid(
                    "This folder is already in the library.".into(),
                ));
            }
            if known.starts_with(&path) || path.starts_with(&known) {
                return Err(Error::Invalid(format!(
                    "This folder overlaps with {}, which is already in the library.",
                    display_path(&known)
                )));
            }
        }
        self.conn.execute(
            "INSERT INTO roots (path, added_at) VALUES (?1, ?2)",
            params![text, now()],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Forgets a folder with its tags and favorites. The files are not touched.
    pub fn remove_root(&self, id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM roots WHERE id = ?1", [id])?;
        self.remove_unused_tags()
    }

    /// Forgets samples whose files were not found when the folder was last indexed.
    pub fn remove_missing(&self, root_id: i64) -> Result<usize> {
        let count = self.conn.execute(
            "DELETE FROM samples WHERE root_id = ?1 AND missing = 1",
            [root_id],
        )?;
        self.remove_unused_tags()?;
        Ok(count)
    }

    fn remove_unused_tags(&self) -> Result<()> {
        self.conn.execute(
            "DELETE FROM tags WHERE id NOT IN (SELECT tag_id FROM sample_tags)",
            [],
        )?;
        Ok(())
    }

    pub(crate) fn root_paths(&self) -> Result<Vec<(i64, PathBuf)>> {
        let mut statement = self.conn.prepare("SELECT id, path FROM roots")?;
        let rows = statement.query_map([], |r| Ok((r.get(0)?, r.get::<_, String>(1)?.into())))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn root_path(&self, id: i64) -> Result<PathBuf> {
        self.conn
            .query_row("SELECT path FROM roots WHERE id = ?1", [id], |r| {
                r.get::<_, String>(0)
            })
            .optional()?
            .map(PathBuf::from)
            .ok_or_else(|| Error::Invalid("The folder is not in the library.".into()))
    }

    pub fn roots(&self) -> Result<Vec<Root>> {
        let mut statement = self.conn.prepare(
            "SELECT r.id, r.path, r.indexed_at, count(s.id), coalesce(sum(s.missing), 0)
             FROM roots r LEFT JOIN samples s ON s.root_id = r.id
             GROUP BY r.id ORDER BY r.path COLLATE NOCASE",
        )?;
        let rows = statement.query_map([], |r| {
            let path = PathBuf::from(r.get::<_, String>(1)?);
            let samples = r.get(3)?;
            Ok(Root {
                id: r.get(0)?,
                name: root_name(&path),
                state: root_state(&path, samples),
                path: display_path(&path),
                indexed_at: r.get(2)?,
                samples,
                missing: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn search(&self, query: &Query) -> Result<Page> {
        let (filter, mut values) = filter(query);
        let total = self.conn.query_row(
            &format!("SELECT count(*) FROM samples s WHERE {filter}"),
            params_from_iter(&values),
            |r| r.get(0),
        )?;
        let column = match query.sort {
            Sort::Name => "s.name COLLATE NOCASE",
            Sort::Duration => "s.duration_ms",
            Sort::SampleRate => "s.sample_rate",
            Sort::Channels => "s.channels",
            Sort::Size => "s.size",
        };
        let direction = if query.descending { "DESC" } else { "ASC" };
        values.push(i64::from(query.limit.clamp(1, MAX_PAGE)).into());
        values.push(i64::from(query.offset).into());
        // Samples without a value come last in both directions.
        let mut statement = self.conn.prepare(&format!(
            "{SELECT_SAMPLE} WHERE {filter}
             ORDER BY {column} IS NULL, {column} {direction}, s.rel_path, s.id LIMIT ? OFFSET ?"
        ))?;
        let samples = statement
            .query_map(params_from_iter(&values), sample_from_row)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Page { total, samples })
    }

    pub fn sample(&self, id: i64) -> Result<Sample> {
        self.conn
            .query_row(
                &format!("{SELECT_SAMPLE} WHERE s.id = ?1"),
                [id],
                sample_from_row,
            )
            .optional()?
            .ok_or_else(|| Error::Invalid("The sample is no longer in the index.".into()))
    }

    /// The path of an indexed file, after a check that it is still a regular file inside its folder.
    pub fn sample_file(&self, id: i64) -> Result<PathBuf> {
        let sample = self.sample(id)?;
        let root = self.root_path(sample.root_id)?;
        let path = root.join(&sample.rel_path);
        match path.symlink_metadata() {
            Ok(meta) if meta.is_file() && path.canonicalize()?.starts_with(&root) => Ok(path),
            Ok(_) => Err(Error::Invalid("This is no longer a regular file.".into())),
            Err(_) if root_state(&root, 1) == RootState::Disconnected => Err(Error::Disconnected),
            Err(_) => Err(Error::Invalid(
                "The file was not found. Index the folder again to update the list.".into(),
            )),
        }
    }

    pub fn set_favorite(&self, id: i64, favorite: bool) -> Result<()> {
        self.conn.execute(
            "UPDATE samples SET favorite = ?2 WHERE id = ?1",
            params![id, favorite],
        )?;
        Ok(())
    }

    /// Replaces the tags of a sample and returns them as they were saved.
    pub fn set_tags(&mut self, id: i64, tags: &[String]) -> Result<Vec<String>> {
        let mut clean: Vec<&str> = Vec::new();
        for tag in tags {
            let tag = tag.trim();
            if tag.is_empty() || clean.iter().any(|c| c.to_lowercase() == tag.to_lowercase()) {
                continue;
            }
            if tag.chars().count() > MAX_TAG_LENGTH
                || tag.chars().any(|c| c.is_control() || c == ',')
            {
                return Err(Error::Invalid(format!(
                    "A tag can have at most {MAX_TAG_LENGTH} characters and no commas."
                )));
            }
            clean.push(tag);
        }
        if clean.len() > MAX_TAGS_PER_SAMPLE {
            return Err(Error::Invalid(format!(
                "A sample can have at most {MAX_TAGS_PER_SAMPLE} tags."
            )));
        }
        self.sample(id)?;
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM sample_tags WHERE sample_id = ?1", [id])?;
        for tag in clean {
            tx.execute("INSERT OR IGNORE INTO tags (name) VALUES (?1)", [tag])?;
            tx.execute(
                "INSERT OR IGNORE INTO sample_tags SELECT ?1, id FROM tags WHERE name = ?2",
                params![id, tag],
            )?;
        }
        tx.commit()?;
        self.remove_unused_tags()?;
        Ok(self.sample(id)?.tags)
    }

    pub fn facets(&self) -> Result<Facets> {
        let numbers = |sql: &str| -> Result<Vec<i64>> {
            let mut statement = self.conn.prepare(sql)?;
            let rows = statement.query_map([], |r| r.get(0))?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        };
        let mut statement = self.conn.prepare(
            "SELECT t.name, count(*) FROM tags t JOIN sample_tags st ON st.tag_id = t.id
             GROUP BY t.id ORDER BY t.name COLLATE NOCASE",
        )?;
        let tags = statement
            .query_map([], |r| {
                Ok(TagCount {
                    name: r.get(0)?,
                    count: r.get(1)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Facets {
            sample_rates: numbers(
                "SELECT DISTINCT sample_rate FROM samples WHERE sample_rate IS NOT NULL ORDER BY 1",
            )?,
            channels: numbers(
                "SELECT DISTINCT channels FROM samples WHERE channels IS NOT NULL ORDER BY 1",
            )?,
            tags,
        })
    }
}

fn schema_version(conn: &Connection) -> Result<i64> {
    Ok(conn.pragma_query_value(None, "user_version", |r| r.get(0))?)
}

fn migrate(conn: &mut Connection) -> Result<()> {
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let found = schema_version(&tx)?;
    if !(0..=SCHEMA_VERSION).contains(&found) {
        return Err(Error::NewerDatabase {
            found,
            supported: SCHEMA_VERSION,
        });
    }
    for step in &MIGRATIONS[found as usize..] {
        tx.execute_batch(step)?;
    }
    tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    tx.commit()?;
    Ok(())
}

pub fn root_state(path: &Path, known_samples: i64) -> RootState {
    let Ok(mut entries) = std::fs::read_dir(path) else {
        return RootState::Disconnected;
    };
    // An unplugged drive can leave its empty mount point behind.
    if known_samples == 0 || entries.next().is_some() {
        RootState::Available
    } else {
        RootState::Disconnected
    }
}

pub fn root_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(|| display_path(path), |n| n.to_string_lossy().into_owned())
}

/// Windows returns canonical paths as `\\?\C:\...`. People expect them without the prefix.
pub fn display_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    if let Some(share) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{share}")
    } else {
        text.strip_prefix(r"\\?\").unwrap_or(&text).to_owned()
    }
}

const SELECT_SAMPLE: &str = "SELECT s.id, s.root_id, s.rel_path, s.name, s.size, s.format,
    s.duration_ms, s.sample_rate, s.channels, s.bits, s.error, s.favorite, s.missing,
    s.missing = 0 AND s.sha256 IS NOT NULL AND EXISTS (
        SELECT 1 FROM samples d WHERE d.sha256 = s.sha256 AND d.id <> s.id AND d.missing = 0),
    (SELECT group_concat(name) FROM (
        SELECT t.name FROM sample_tags st JOIN tags t ON t.id = st.tag_id
        WHERE st.sample_id = s.id ORDER BY t.name COLLATE NOCASE))
    FROM samples s";

fn sample_from_row(r: &Row) -> rusqlite::Result<Sample> {
    let tags: Option<String> = r.get(14)?; // tags cannot contain commas
    Ok(Sample {
        id: r.get(0)?,
        root_id: r.get(1)?,
        rel_path: r.get(2)?,
        name: r.get(3)?,
        size: r.get(4)?,
        format: r.get(5)?,
        duration_ms: r.get(6)?,
        sample_rate: r.get(7)?,
        channels: r.get(8)?,
        bits: r.get(9)?,
        error: r.get(10)?,
        favorite: r.get(11)?,
        missing: r.get(12)?,
        duplicate: r.get(13)?,
        tags: tags.map_or_else(Vec::new, |t| t.split(',').map(str::to_owned).collect()),
    })
}

/// The SQL condition for a query. Values from the user are always bound, never put into the SQL.
fn filter(q: &Query) -> (String, Vec<Value>) {
    let mut sql = vec!["1".to_owned()];
    let mut values: Vec<Value> = Vec::new();
    for word in q.text.split_whitespace().take(20) {
        let escaped = word
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        let pattern = Value::from(format!("%{escaped}%"));
        sql.push(
            "(s.rel_path LIKE ? ESCAPE '\\' OR EXISTS (
                SELECT 1 FROM sample_tags st JOIN tags t ON t.id = st.tag_id
                WHERE st.sample_id = s.id AND t.name LIKE ? ESCAPE '\\'))"
                .into(),
        );
        values.extend([pattern.clone(), pattern]);
    }
    for tag in q.tags.iter().take(MAX_TAGS_PER_SAMPLE) {
        sql.push(
            "EXISTS (SELECT 1 FROM sample_tags st JOIN tags t ON t.id = st.tag_id
                WHERE st.sample_id = s.id AND t.name = ?)"
                .into(),
        );
        values.push(tag.clone().into());
    }
    let numbers = [
        ("s.root_id =", q.root_id),
        ("s.duration_ms >=", q.min_ms),
        ("s.duration_ms <=", q.max_ms),
        ("s.sample_rate =", q.sample_rate),
        ("s.channels =", q.channels),
    ];
    for (condition, value) in numbers {
        if let Some(value) = value {
            sql.push(format!("{condition} ?"));
            values.push(value.into());
        }
    }
    if let Some(format) = &q.format {
        sql.push("s.format = ?".into());
        values.push(format.clone().into());
    }
    if q.favorites {
        sql.push("s.favorite = 1".into());
    }
    match q.problem {
        Some(Problem::Unreadable) => sql.push("s.error IS NOT NULL".into()),
        Some(Problem::Missing) => sql.push("s.missing = 1".into()),
        None => {}
    }
    (sql.join(" AND "), values)
}

/// Creates a database in an older format, for tests of the migration.
#[doc(hidden)]
pub fn create_old_database(path: &Path, version: usize) -> Result<Connection> {
    let conn = Connection::open(path)?;
    for step in &MIGRATIONS[..version] {
        conn.execute_batch(step)?;
    }
    conn.pragma_update(None, "user_version", version as i64)?;
    Ok(conn)
}
