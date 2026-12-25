use std::path::{Path, PathBuf};

use chrono::SecondsFormat;
use serde::Serialize;

use crate::{backup, error::AppResult};

pub const DATABASE: &str = "reelvault.db";
pub const ARTWORK: &str = "artwork";
pub const BACKUPS: &str = "backups";

/// Where the app keeps its data and how much there is.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageInfo {
    pub database_path: PathBuf,
    pub database_bytes: u64,
    pub cache_path: PathBuf,
    pub cache_bytes: u64,
    pub last_backup_at: Option<String>,
}

/// Looks into the data folder of the app.
pub fn info(dir: &Path) -> AppResult<StorageInfo> {
    let database_path = dir.join(DATABASE);
    let database_bytes = ["", "-wal", "-shm"]
        .iter()
        .filter_map(|suffix| std::fs::metadata(dir.join(format!("{DATABASE}{suffix}"))).ok())
        .map(|file| file.len())
        .sum();
    let cache_path = dir.join(ARTWORK).join("cache");
    // Not there until the first picture comes in.
    let cache_bytes = std::fs::read_dir(&cache_path)
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.metadata().ok()?.len()))
        .sum();
    Ok(StorageInfo {
        database_path,
        database_bytes,
        cache_path,
        cache_bytes,
        last_backup_at: backup::latest(&dir.join(BACKUPS))?
            .map(|time| time.to_rfc3339_opts(SecondsFormat::Secs, true)),
    })
}

pub mod commands {
    use std::process::Command;

    use tauri::{AppHandle, Manager};

    use super::StorageInfo;
    use crate::error::{AppError, AppResult};

    #[tauri::command(async)]
    pub fn get_storage_info(app: AppHandle) -> AppResult<StorageInfo> {
        super::info(&data_dir(&app)?)
    }

    /// Shows the database or the downloaded pictures in Explorer. The window cannot name a path.
    #[tauri::command(async)]
    pub fn open_storage_folder(app: AppHandle, cache: bool) -> AppResult<()> {
        let dir = data_dir(&app)?;
        let target = if cache {
            super::info(&dir)?.cache_path
        } else {
            dir
        };
        // Explorer opens another folder when this one is not there.
        std::fs::create_dir_all(&target)?;
        let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        Command::new(std::path::Path::new(&windows).join("explorer.exe"))
            .arg(target)
            .spawn()?;
        Ok(())
    }

    fn data_dir(app: &AppHandle) -> AppResult<std::path::PathBuf> {
        app.path()
            .app_local_data_dir()
            .map_err(|error| AppError::Internal(error.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_the_database_and_the_downloaded_pictures() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, size: usize| {
            let path = dir.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, vec![0; size]).unwrap();
        };
        write("reelvault.db", 100);
        let before = info(dir.path()).unwrap();
        assert_eq!((before.cache_bytes, before.last_backup_at), (0, None));

        // Changes wait in the WAL, so it is part of the database.
        write("reelvault.db-wal", 20);
        write("reelvault.db.corrupt-20260101T000000Z", 7);
        write("artwork/cache/w342-a.jpg", 5);
        write("artwork/cache/w342-b.jpg", 6);
        write("artwork/custom/mine.jpg", 9);
        write("backups/reelvault-20260102T030405Z.db", 1);
        write("backups/reelvault-20260101T000000Z.db", 1);
        let expected = StorageInfo {
            database_path: dir.path().join("reelvault.db"),
            database_bytes: 120,
            cache_path: dir.path().join("artwork").join("cache"),
            cache_bytes: 11,
            last_backup_at: Some("2026-01-02T03:04:05Z".into()),
        };
        assert_eq!(info(dir.path()).unwrap(), expected);
    }
}
