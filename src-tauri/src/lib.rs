pub mod artwork;
pub mod autostart;
pub mod backup;
pub mod db;
pub mod episode;
pub mod error;
pub mod ffprobe;
pub mod filename;
pub mod library;
pub mod metadata;
pub mod movies;
pub mod playback;
pub mod scanner;
pub mod series;
pub mod settings;
pub mod storage;
pub mod tmdb;
pub mod transfer;
pub mod volume;

use std::path::Path;

use sqlx::SqlitePool;
use tauri::{AppHandle, Manager, State, webview::PageLoadEvent};

use artwork::Artwork;
use backup::Startup;
use error::{AppError, AppResult};
use metadata::Metadata;
use storage::{ARTWORK, BACKUPS, DATABASE};
use tmdb::Servers;

/// Holds the failure too, so the window can explain it instead of never opening.
struct DatabaseStatus(Result<Startup, String>);

#[tauri::command]
fn database_status(status: State<DatabaseStatus>) -> AppResult<Startup> {
    status.0.clone().map_err(|message| AppError::Known {
        code: "DATABASE_UNAVAILABLE",
        message,
    })
}

async fn start_database(dir: &Path) -> AppResult<(SqlitePool, Startup)> {
    let backups = dir.join(BACKUPS);
    let (pool, startup) = backup::open_or_recover(&dir.join(DATABASE), &backups).await?;
    let background = pool.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(error) = backup::backup_if_due(&background, &backups, chrono::Utc::now()).await {
            eprintln!("database backup failed: {error}");
        }
    });
    Ok((pool, startup))
}

/// At start and when the window is active again: a drive or the internet may be back.
fn look_around(app: &AppHandle, starting: bool) {
    scanner::commands::look_around(app, starting);
    metadata::commands::wake(app);
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_libmpv::init())
        .invoke_handler(tauri::generate_handler![
            database_status,
            library::add_library_folder,
            library::list_library_folders,
            library::remove_library_folder,
            library::set_folder_enabled,
            library::add_excluded_folder,
            library::remove_excluded_folder,
            scanner::commands::scan_library,
            scanner::commands::cancel_scan,
            scanner::commands::refresh_availability,
            scanner::commands::relink_media,
            scanner::commands::list_problem_files,
            movies::commands::get_movies,
            movies::commands::get_movie_detail,
            movies::commands::list_genres,
            movies::commands::set_favorite,
            movies::commands::set_watchlist,
            movies::commands::hide_movie,
            movies::commands::unhide_movie,
            movies::commands::list_hidden_movies,
            metadata::commands::refresh_metadata,
            metadata::commands::search_candidates,
            metadata::commands::apply_candidate,
            metadata::commands::update_movie_metadata,
            metadata::commands::unlock_field,
            metadata::commands::set_custom_artwork,
            metadata::commands::clear_artwork_cache,
            playback::commands::prepare_playback,
            playback::commands::save_watch_progress,
            playback::commands::end_playback,
            playback::commands::reset_progress,
            playback::commands::set_watched,
            playback::commands::get_continue_watching,
            series::commands::place_episodes,
            series::commands::make_film,
            settings::commands::get_settings,
            settings::commands::update_setting,
            autostart::commands::get_open_at_login,
            autostart::commands::set_open_at_login,
            storage::commands::get_storage_info,
            storage::commands::open_storage_folder,
            transfer::commands::export_library,
            transfer::commands::import_library,
        ])
        .setup(|app| {
            let dir = app.path().app_local_data_dir()?;
            let status =
                tauri::async_runtime::block_on(start_database(&dir)).and_then(|(pool, startup)| {
                    app.manage(scanner::commands::scanner(app.handle(), pool.clone())?);
                    let artwork = Artwork::new(dir.join(ARTWORK));
                    app.manage(Metadata::new(pool.clone(), artwork, Servers::default())?);
                    metadata::commands::start(app.handle());
                    app.manage(pool);
                    Ok(startup)
                });
            app.manage(DatabaseStatus(status.map_err(|error| error.to_string())));
            look_around(app.handle(), true);
            Ok(())
        })
        .on_page_load(|webview, page| {
            // A reloaded window has no player any more, so nobody else would let the scan go on.
            if let (PageLoadEvent::Started, Some(scanner)) =
                (page.event(), webview.try_state::<scanner::Scanner>())
            {
                playback::end(&scanner.ctx);
            }
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Focused(true) = event {
                look_around(window.app_handle(), false);
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
