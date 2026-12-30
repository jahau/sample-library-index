//! The desktop window. All work with files and the database is in `sample-index-core`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod jobs;

use sample_index_core::Cancel;
use sample_index_core::db::Index;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

pub struct AppState {
    pub database: PathBuf,
    pub index: Mutex<Index>,
    pub job: Arc<Mutex<Option<jobs::Job>>>,
    /// Stops the preview that is being decoded when another one starts.
    pub preview: Mutex<Cancel>,
    pub smoke_test: bool,
}

struct Options {
    data_dir: Option<PathBuf>,
    smoke_test: bool,
}

const USAGE: &str = "Usage: sample-library-index [--data-dir <folder>] [--smoke-test] [--version]";

fn options() -> Result<Options, String> {
    let mut options = Options {
        data_dir: None,
        smoke_test: false,
    };
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--data-dir") => {
                options.data_dir = Some(args.next().ok_or(USAGE)?.into());
            }
            Some("--smoke-test") => options.smoke_test = true,
            Some("--version") => {
                println!("sample-library-index {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            _ => return Err(USAGE.into()),
        }
    }
    Ok(options)
}

fn main() {
    let options = options().unwrap_or_else(|message| {
        eprintln!("{message}");
        std::process::exit(2);
    });
    if options.smoke_test {
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(90));
            eprintln!("smoke test failed: the window did not load");
            std::process::exit(1);
        });
    }
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            commands::overview,
            commands::search,
            commands::add_root,
            commands::remove_root,
            commands::remove_missing,
            commands::set_tags,
            commands::set_favorite,
            commands::preview,
            commands::duplicate_groups,
            commands::start_indexing,
            commands::start_duplicate_check,
            commands::job_status,
            commands::cancel_job,
            commands::export_index,
            commands::ready,
        ])
        .setup(move |app| {
            let folder = match options.data_dir {
                Some(folder) => folder,
                None => app.path().app_local_data_dir()?,
            };
            std::fs::create_dir_all(&folder)?;
            let database = folder.join("index.db");
            let index = match Index::open(&database) {
                Ok(index) => index,
                Err(e) => {
                    use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
                    let message = format!("{e}\n\n{}", database.display());
                    eprintln!("{message}");
                    if options.smoke_test {
                        std::process::exit(1);
                    }
                    // Not the blocking version: this thread has to show the dialog.
                    app.dialog()
                        .message(message)
                        .title("Sample Library Index cannot start")
                        .kind(MessageDialogKind::Error)
                        .show(|_| std::process::exit(1));
                    return Ok(());
                }
            };
            app.manage(AppState {
                database,
                index: Mutex::new(index),
                job: Arc::default(),
                preview: Mutex::default(),
                smoke_test: options.smoke_test,
            });
            WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
                .title("Sample Library Index")
                .inner_size(1240.0, 800.0)
                .min_inner_size(760.0, 520.0)
                // The window shows only the app itself, never a web page.
                .on_navigation(|url| {
                    url.scheme() == "tauri"
                        || url.host_str() == Some("tauri.localhost")
                        || (cfg!(debug_assertions) && url.host_str() == Some("localhost"))
                })
                .build()?;
            Ok(())
        })
        .run(tauri::generate_context!());
    if let Err(e) = result {
        eprintln!("Sample Library Index could not start: {e}");
        std::process::exit(1);
    }
}
