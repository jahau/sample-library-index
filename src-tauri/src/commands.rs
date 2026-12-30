//! What the window can ask for. It names samples and folders by their number in the index, and
//! never sends a path. Paths come from the system's own dialogs.

use crate::{AppState, jobs};
use sample_index_core::db::{Facets, Index, Page, Query, Root};
use sample_index_core::duplicates::{self, DuplicateGroup};
use sample_index_core::export::{self, ExportFormat};
use sample_index_core::{Cancel, audio};
use serde::Serialize;
use std::sync::{MutexGuard, PoisonError};
use tauri::ipc::Response;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

type Reply<T> = Result<T, String>;

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn index<'a>(state: &'a State<'_, AppState>) -> MutexGuard<'a, Index> {
    state.index.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Serialize)]
pub struct Overview {
    roots: Vec<Root>,
    facets: Facets,
}

// Commands are async so that a slow disk does not freeze the window.
#[tauri::command(async)]
pub fn overview(state: State<'_, AppState>) -> Reply<Overview> {
    let index = index(&state);
    Ok(Overview {
        roots: index.roots().map_err(text)?,
        facets: index.facets().map_err(text)?,
    })
}

#[tauri::command(async)]
pub fn search(state: State<'_, AppState>, query: Query) -> Reply<Page> {
    index(&state).search(&query).map_err(text)
}

/// Returns the number of the new folder, or nothing if the dialog was closed.
#[tauri::command(async)]
pub fn add_root(app: AppHandle, state: State<'_, AppState>) -> Reply<Option<i64>> {
    let picked = app
        .dialog()
        .file()
        .set_title("Choose a folder with samples")
        .blocking_pick_folder();
    let Some(folder) = picked else {
        return Ok(None);
    };
    let folder = folder.into_path().map_err(text)?;
    index(&state).add_root(&folder).map(Some).map_err(text)
}

#[tauri::command(async)]
pub fn remove_root(state: State<'_, AppState>, root_id: i64) -> Reply<()> {
    index(&state).remove_root(root_id).map_err(text)
}

#[tauri::command(async)]
pub fn remove_missing(state: State<'_, AppState>, root_id: i64) -> Reply<usize> {
    index(&state).remove_missing(root_id).map_err(text)
}

#[tauri::command(async)]
pub fn set_tags(
    state: State<'_, AppState>,
    sample_id: i64,
    tags: Vec<String>,
) -> Reply<Vec<String>> {
    index(&state).set_tags(sample_id, &tags).map_err(text)
}

#[tauri::command(async)]
pub fn set_favorite(state: State<'_, AppState>, sample_id: i64, favorite: bool) -> Reply<()> {
    index(&state)
        .set_favorite(sample_id, favorite)
        .map_err(text)
}

/// Decoded audio as bytes: sample rate, channels and "shortened" as 32-bit numbers, then 16-bit
/// samples. Everything is little-endian.
#[tauri::command(async)]
pub fn preview(state: State<'_, AppState>, sample_id: i64) -> Reply<Response> {
    let cancel = Cancel::new();
    {
        let mut current = state.preview.lock().unwrap_or_else(PoisonError::into_inner);
        current.cancel();
        *current = cancel.clone();
    }
    let path = index(&state).sample_file(sample_id).map_err(text)?;
    let audio = audio::preview(&path, &cancel).map_err(text)?;
    let mut bytes = Vec::with_capacity(12 + audio.samples.len() * 2);
    for number in [
        audio.sample_rate,
        u32::from(audio.channels),
        u32::from(audio.shortened),
    ] {
        bytes.extend(number.to_le_bytes());
    }
    bytes.extend(audio.samples.iter().flat_map(|s| s.to_le_bytes()));
    Ok(Response::new(bytes))
}

#[tauri::command(async)]
pub fn duplicate_groups(state: State<'_, AppState>) -> Reply<Vec<DuplicateGroup>> {
    duplicates::groups(&index(&state), 500).map_err(text)
}

#[tauri::command(async)]
pub fn start_indexing(state: State<'_, AppState>, root_ids: Vec<i64>) -> Reply<()> {
    jobs::start_indexing(&state, root_ids)
}

#[tauri::command(async)]
pub fn start_duplicate_check(state: State<'_, AppState>) -> Reply<()> {
    jobs::start_duplicate_check(&state)
}

#[tauri::command(async)]
pub fn job_status(state: State<'_, AppState>) -> Option<jobs::Job> {
    state
        .job
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

#[tauri::command(async)]
pub fn cancel_job(state: State<'_, AppState>) {
    jobs::cancel(&state);
}

/// Returns how many samples were written, or nothing if the dialog was closed.
#[tauri::command(async)]
pub fn export_index(
    app: AppHandle,
    state: State<'_, AppState>,
    format: ExportFormat,
    full_paths: bool,
) -> Reply<Option<u64>> {
    let extension = format.extension();
    let picked = app
        .dialog()
        .file()
        .set_title("Export the index")
        .add_filter(extension.to_uppercase(), &[extension])
        .set_file_name(format!("sample-library-index.{extension}"))
        .blocking_save_file();
    let Some(target) = picked else {
        return Ok(None);
    };
    let mut target = target.into_path().map_err(text)?;
    if target.extension().is_none() {
        target.set_extension(extension);
    }
    export::export(&index(&state), &target, format, full_paths)
        .map(Some)
        .map_err(text)
}

/// The window calls this when it shows the library. It ends a smoke test.
#[tauri::command]
pub fn ready(app: AppHandle, state: State<'_, AppState>, samples: i64) {
    if state.smoke_test {
        println!("smoke test passed: the window shows {samples} samples");
        app.exit(0);
    }
}
