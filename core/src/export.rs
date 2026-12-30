//! Writes the index as CSV or JSON to a file that the user chose.

use crate::db::{Index, MAX_PAGE, Query, root_name};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExportFormat {
    Csv,
    Json,
}

impl ExportFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Json => "json",
        }
    }
}

#[derive(Serialize)]
struct Record {
    library: String,
    path: String,
    format: Option<String>,
    duration_ms: Option<i64>,
    sample_rate: Option<i64>,
    channels: Option<i64>,
    bits_per_sample: Option<i64>,
    size_bytes: i64,
    favorite: bool,
    missing: bool,
    tags: Vec<String>,
    sha256: Option<String>,
    error: Option<String>,
}

/// Exports all samples. Without `full_paths` only the name of each library folder is written, not
/// where it is on the computer.
///
/// The target must not be inside a library folder, so an export can never replace a source file.
pub fn export(index: &Index, target: &Path, format: ExportFormat, full_paths: bool) -> Result<u64> {
    let target = checked_target(index, target, format)?;
    let temporary = target.with_extension(format!("{}.part", format.extension()));
    let result = (|| {
        let mut out = BufWriter::new(File::create_new(&temporary)?);
        let count = write(index, &mut out, format, full_paths)?;
        out.into_inner().map_err(|e| e.into_error())?.sync_all()?;
        fs::rename(&temporary, &target)?;
        Ok(count)
    })();
    match &result {
        Err(Error::Io(e)) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(_) => drop(fs::remove_file(&temporary)),
        Ok(_) => {}
    }
    result
}

fn checked_target(index: &Index, target: &Path, format: ExportFormat) -> Result<PathBuf> {
    let (Some(folder), Some(name)) = (target.parent(), target.file_name()) else {
        return Err(Error::Invalid("Choose a file name for the export.".into()));
    };
    let target = folder.canonicalize()?.join(name);
    if !target
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(format.extension()))
    {
        return Err(Error::Invalid(format!(
            "The file name must end with .{}.",
            format.extension()
        )));
    }
    if index
        .root_paths()?
        .iter()
        .any(|(_, root)| target.starts_with(root))
    {
        return Err(Error::Invalid(
            "Choose a place outside your library folders. This app never writes there.".into(),
        ));
    }
    Ok(target)
}

pub fn write(
    index: &Index,
    out: &mut impl Write,
    format: ExportFormat,
    full_paths: bool,
) -> Result<u64> {
    let roots: HashMap<i64, String> = index
        .roots()?
        .into_iter()
        .map(|r| {
            let name = if full_paths {
                r.path
            } else {
                root_name(Path::new(&r.name))
            };
            (r.id, name)
        })
        .collect();
    let mut hashes = index
        .conn
        .prepare("SELECT sha256 FROM samples WHERE id = ?1")?;
    let mut csv = None;
    if format == ExportFormat::Json {
        out.write_all(
            b"{\n  \"format\": \"sample-library-index\",\n  \"version\": 1,\n  \"samples\": [",
        )?;
    }
    let mut count = 0u64;
    let mut query = Query {
        limit: MAX_PAGE,
        ..Query::default()
    };
    loop {
        let page = index.search(&query)?.samples;
        for sample in &page {
            let record = Record {
                library: roots.get(&sample.root_id).cloned().unwrap_or_default(),
                path: sample.rel_path.clone(),
                format: sample.format.clone(),
                duration_ms: sample.duration_ms,
                sample_rate: sample.sample_rate,
                channels: sample.channels,
                bits_per_sample: sample.bits,
                size_bytes: sample.size,
                favorite: sample.favorite,
                missing: sample.missing,
                tags: sample.tags.clone(),
                sha256: hashes.query_row([sample.id], |r| r.get(0))?,
                error: sample.error.clone(),
            };
            match format {
                ExportFormat::Json => {
                    out.write_all(if count == 0 { b"\n    " } else { b",\n    " })?;
                    serde_json::to_writer(&mut *out, &record).map_err(std::io::Error::from)?;
                }
                ExportFormat::Csv => {
                    let writer = csv.get_or_insert_with(|| csv_writer(Vec::new()));
                    write_csv(writer, &record, count == 0)?;
                    writer.flush()?;
                }
            }
            count += 1;
        }
        if let Some(writer) = csv.take() {
            out.write_all(&writer.into_inner().map_err(|e| e.into_error())?)?;
        }
        query.offset += page.len() as u32;
        if (page.len() as u32) < MAX_PAGE {
            break;
        }
    }
    match format {
        ExportFormat::Json => out.write_all(b"\n  ]\n}\n")?,
        ExportFormat::Csv if count == 0 => {
            let mut writer = csv_writer(Vec::new());
            writer.write_record(COLUMNS).map_err(std::io::Error::from)?;
            out.write_all(&writer.into_inner().map_err(|e| e.into_error())?)?;
        }
        ExportFormat::Csv => {}
    }
    Ok(count)
}

const COLUMNS: [&str; 13] = [
    "library",
    "path",
    "format",
    "duration_ms",
    "sample_rate",
    "channels",
    "bits_per_sample",
    "size_bytes",
    "favorite",
    "missing",
    "tags",
    "sha256",
    "error",
];

fn csv_writer(out: Vec<u8>) -> csv::Writer<Vec<u8>> {
    csv::WriterBuilder::new().from_writer(out)
}

fn write_csv(writer: &mut csv::Writer<Vec<u8>>, r: &Record, header: bool) -> Result<()> {
    if header {
        writer.write_record(COLUMNS).map_err(std::io::Error::from)?;
    }
    let number = |n: Option<i64>| n.map(|n| n.to_string()).unwrap_or_default();
    writer
        .write_record([
            text_cell(&r.library),
            text_cell(&r.path),
            r.format.clone().unwrap_or_default(),
            number(r.duration_ms),
            number(r.sample_rate),
            number(r.channels),
            number(r.bits_per_sample),
            r.size_bytes.to_string(),
            r.favorite.to_string(),
            r.missing.to_string(),
            text_cell(&r.tags.join(", ")),
            r.sha256.clone().unwrap_or_default(),
            r.error.clone().unwrap_or_default(),
        ])
        .map_err(std::io::Error::from)?;
    Ok(())
}

/// Spreadsheets run text that starts with one of these as a formula. File names come from anywhere,
/// so an apostrophe goes in front. JSON exports have the unchanged text.
fn text_cell(text: &str) -> String {
    if text.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{text}")
    } else {
        text.to_owned()
    }
}
