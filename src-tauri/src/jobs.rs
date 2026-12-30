//! Long operations. One runs at a time, in a thread with its own database connection.

use crate::AppState;
use sample_index_core::db::{Index, root_name};
use sample_index_core::duplicates::{HashReport, hash_candidates};
use sample_index_core::scan::{ScanReport, index_root};
use sample_index_core::{Cancel, Error};
use serde::Serialize;
use std::sync::{Arc, Mutex, PoisonError};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum JobState {
    Running,
    Done,
    Cancelled,
    Failed,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderResult {
    name: String,
    report: Option<ScanReport>,
    error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    kind: &'static str,
    state: JobState,
    /// The folder that is being indexed.
    current: Option<String>,
    files: u64,
    folders: Vec<FolderResult>,
    hashing: Option<HashReport>,
    error: Option<String>,
    #[serde(skip)]
    cancel: Cancel,
}

type Shared = Arc<Mutex<Option<Job>>>;

fn update(shared: &Shared, change: impl FnOnce(&mut Job)) {
    let mut job = shared.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(job) = job.as_mut() {
        change(job);
    }
}

pub fn cancel(state: &AppState) {
    update(&state.job, |job| job.cancel.cancel());
}

fn start(
    state: &AppState,
    kind: &'static str,
    work: impl FnOnce(&mut Index, &Cancel, &Shared) -> Result<(), Error> + Send + 'static,
) -> Result<(), String> {
    let cancel = Cancel::new();
    {
        let mut job = state.job.lock().unwrap_or_else(PoisonError::into_inner);
        if job.as_ref().is_some_and(|j| j.state == JobState::Running) {
            return Err("Wait until the current task is done, or cancel it.".into());
        }
        *job = Some(Job {
            kind,
            state: JobState::Running,
            current: None,
            files: 0,
            folders: Vec::new(),
            hashing: None,
            error: None,
            cancel: cancel.clone(),
        });
    }
    let shared = state.job.clone();
    let database = state.database.clone();
    std::thread::spawn(move || {
        let run = std::panic::AssertUnwindSafe(|| {
            let mut index = Index::open(&database)?;
            work(&mut index, &cancel, &shared)
        });
        let result = std::panic::catch_unwind(run)
            .unwrap_or_else(|_| Err(Error::Invalid("The task stopped unexpectedly.".into())));
        update(&shared, |job| {
            job.current = None;
            job.state = match result {
                Ok(()) => JobState::Done,
                Err(Error::Cancelled) => JobState::Cancelled,
                Err(e) => {
                    job.error = Some(e.to_string());
                    JobState::Failed
                }
            };
        });
    });
    Ok(())
}

pub fn start_indexing(state: &AppState, root_ids: Vec<i64>) -> Result<(), String> {
    start(state, "indexing", move |index, cancel, shared| {
        for id in root_ids {
            let name = root_name(&index.root_path(id)?);
            update(shared, |job| {
                job.current = Some(name.clone());
                job.files = 0;
            });
            let result = index_root(index, id, cancel, |report| {
                update(shared, |job| job.files = report.found);
            });
            // One disconnected drive must not stop the other folders.
            let (report, error) = match result {
                Ok(report) => (Some(report), None),
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Err(e) => (None, Some(e.to_string())),
            };
            update(shared, |job| {
                job.folders.push(FolderResult {
                    name,
                    report,
                    error,
                });
            });
        }
        Ok(())
    })
}

pub fn start_duplicate_check(state: &AppState) -> Result<(), String> {
    start(state, "duplicates", |index, cancel, shared| {
        hash_candidates(index, cancel, |report| {
            update(shared, |job| job.hashing = Some(report.clone()));
        })?;
        Ok(())
    })
}
