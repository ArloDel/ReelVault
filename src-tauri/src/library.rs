use std::path::{Path, PathBuf};

use chrono::{SecondsFormat, Utc};
use serde::Serialize;
use sqlx::SqlitePool;

use crate::{
    db::begin_write,
    error::{AppError, AppResult},
    volume::{Volumes, WindowsVolumes, local_dir, resolve},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FolderStatus {
    Available,
    /// The drive is away.
    Offline,
    /// The drive is here, the folder is not.
    Missing,
}

#[derive(Debug, PartialEq, Eq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ExcludedFolder {
    pub id: String,
    /// Relative to the library folder.
    pub rel_path: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryFolder {
    pub id: String,
    pub name: String,
    /// Current path, or the last known one while the drive is away.
    pub path: String,
    pub status: FolderStatus,
    pub is_enabled: bool,
    pub last_scanned_at: Option<String>,
    pub excluded: Vec<ExcludedFolder>,
}

/// Adds a folder, or brings back one that was removed. Returns its id.
pub async fn add_folder(
    pool: &SqlitePool,
    volumes: &dyn Volumes,
    path: &Path,
) -> AppResult<String> {
    let volume_id = volumes.id_of(path)?;
    let rel_path = path_from_root(path)?;
    let full_path = text(path)?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(full_path);

    let mut tx = begin_write(pool).await?;
    let known: Vec<(String, String, bool)> = sqlx::query_as(
        "SELECT id, rel_path, removed_at IS NOT NULL FROM library_folder WHERE volume_id = ?",
    )
    .bind(&volume_id)
    .fetch_all(&mut *tx)
    .await?;
    for (_, other, _) in known.iter().filter(|(_, _, removed)| !removed) {
        if is_within(&rel_path, other) {
            return Err(AppError::Known {
                code: "FOLDER_ALREADY_COVERED",
                message: format!("{full_path} is already in the library"),
            });
        }
        // Accepting it would list every film in the smaller folder twice.
        if is_within(other, &rel_path) {
            return Err(AppError::Known {
                code: "FOLDER_CONTAINS_LIBRARY_FOLDER",
                message: format!("{full_path} contains a folder that is already in the library"),
            });
        }
    }

    let same = |other: &str| other.to_lowercase() == rel_path.to_lowercase();
    if let Some((id, ..)) = known.iter().find(|(_, other, _)| same(other)) {
        sqlx::query(
            "UPDATE library_folder SET removed_at = NULL, is_enabled = 1, last_known_path = ? WHERE id = ?",
        )
        .bind(full_path)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        return Ok(id.clone());
    }

    let id = uuid::Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO library_folder (id, name, volume_id, rel_path, last_known_path) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(name)
    .bind(&volume_id)
    .bind(&rel_path)
    .bind(full_path)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(id)
}

pub async fn list_folders(
    pool: &SqlitePool,
    volumes: &dyn Volumes,
) -> AppResult<Vec<LibraryFolder>> {
    let rows: Vec<FolderRow> = sqlx::query_as(
        "SELECT id, name, volume_id, rel_path, last_known_path, last_scanned_at, is_enabled
         FROM library_folder WHERE removed_at IS NULL ORDER BY name COLLATE NOCASE, last_known_path",
    )
    .fetch_all(pool)
    .await?;

    let mut folders = Vec::with_capacity(rows.len());
    for row in rows {
        let current = resolve(volumes, &row.volume_id, &row.rel_path);
        let status = match &current {
            None => FolderStatus::Offline,
            Some(path) if path.is_dir() => FolderStatus::Available,
            Some(_) => FolderStatus::Missing,
        };
        let path = match current {
            Some(path) => text(&path)?.to_owned(),
            None => row.last_known_path.clone(),
        };
        if path != row.last_known_path {
            sqlx::query("UPDATE library_folder SET last_known_path = ? WHERE id = ?")
                .bind(&path)
                .bind(&row.id)
                .execute(pool)
                .await?;
        }
        let excluded = sqlx::query_as(
            "SELECT id, rel_path FROM excluded_folder WHERE library_folder_id = ? ORDER BY rel_path",
        )
        .bind(&row.id)
        .fetch_all(pool)
        .await?;
        folders.push(LibraryFolder {
            id: row.id,
            name: row.name,
            path,
            status,
            is_enabled: row.is_enabled,
            last_scanned_at: row.last_scanned_at,
            excluded,
        });
    }
    Ok(folders)
}

/// Hides a folder. Its films and watch progress stay in the database.
pub async fn remove_folder(pool: &SqlitePool, id: &str) -> AppResult<()> {
    let result =
        sqlx::query("UPDATE library_folder SET removed_at = ? WHERE id = ? AND removed_at IS NULL")
            .bind(Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true))
            .bind(id)
            .execute(pool)
            .await?;
    found(result.rows_affected())
}

/// A disabled folder stays listed but is not scanned.
pub async fn set_enabled(pool: &SqlitePool, id: &str, enabled: bool) -> AppResult<()> {
    let result =
        sqlx::query("UPDATE library_folder SET is_enabled = ? WHERE id = ? AND removed_at IS NULL")
            .bind(enabled)
            .bind(id)
            .execute(pool)
            .await?;
    found(result.rows_affected())
}

/// Leaves a subfolder out of scans. `path` is absolute. Excluding it twice is fine.
pub async fn exclude_folder(
    pool: &SqlitePool,
    volumes: &dyn Volumes,
    folder_id: &str,
    path: &Path,
) -> AppResult<ExcludedFolder> {
    let (volume_id, folder_path): (String, String) = sqlx::query_as(
        "SELECT volume_id, rel_path FROM library_folder WHERE id = ? AND removed_at IS NULL",
    )
    .bind(folder_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(unknown_folder)?;

    let rel_path = path_from_root(path)?;
    let depth = Path::new(&folder_path).components().count();
    let below: PathBuf = Path::new(&rel_path).components().skip(depth).collect();
    if volumes.id_of(path)? != volume_id
        || !is_within(&rel_path, &folder_path)
        || below.as_os_str().is_empty()
    {
        return Err(AppError::Known {
            code: "NOT_INSIDE_LIBRARY_FOLDER",
            message: format!("{} is not inside this library folder", path.display()),
        });
    }

    // The no-op update makes RETURNING give back the entry that is already there.
    Ok(sqlx::query_as(
        "INSERT INTO excluded_folder (id, library_folder_id, rel_path) VALUES (?, ?, ?)
         ON CONFLICT (library_folder_id, rel_path) DO UPDATE SET rel_path = excluded.rel_path
         RETURNING id, rel_path",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(folder_id)
    .bind(text(&below)?)
    .fetch_one(pool)
    .await?)
}

pub async fn remove_exclusion(pool: &SqlitePool, id: &str) -> AppResult<()> {
    sqlx::query("DELETE FROM excluded_folder WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

fn found(rows: u64) -> AppResult<()> {
    if rows == 0 {
        Err(unknown_folder())
    } else {
        Ok(())
    }
}

fn unknown_folder() -> AppError {
    AppError::Known {
        code: "LIBRARY_FOLDER_UNKNOWN",
        message: "This folder is not in the library".into(),
    }
}

#[derive(sqlx::FromRow)]
struct FolderRow {
    id: String,
    name: String,
    volume_id: String,
    rel_path: String,
    last_known_path: String,
    last_scanned_at: Option<String>,
    is_enabled: bool,
}

/// `E:\Films\Movies` -> `Films\Movies`
pub(crate) fn path_from_root(path: &Path) -> AppResult<String> {
    let rest: PathBuf = path.components().skip(2).collect();
    Ok(text(&rest)?.to_owned())
}

pub(crate) fn text(path: &Path) -> AppResult<&str> {
    path.to_str()
        .ok_or_else(|| AppError::Internal(format!("Path is not valid Unicode: {}", path.display())))
}

/// True when `path` is `parent` or lies under it. Ignores case, as Windows does.
pub(crate) fn is_within(path: &str, parent: &str) -> bool {
    Path::new(&path.to_lowercase()).starts_with(parent.to_lowercase())
}

type Pool<'a> = tauri::State<'a, SqlitePool>;

#[tauri::command]
pub async fn add_library_folder(pool: Pool<'_>, path: PathBuf) -> AppResult<String> {
    add_folder(&pool, &WindowsVolumes, &local_dir(&path)?).await
}

#[tauri::command]
pub async fn list_library_folders(pool: Pool<'_>) -> AppResult<Vec<LibraryFolder>> {
    list_folders(&pool, &WindowsVolumes).await
}

#[tauri::command]
pub async fn remove_library_folder(pool: Pool<'_>, folder_id: String) -> AppResult<()> {
    remove_folder(&pool, &folder_id).await
}

#[tauri::command]
pub async fn set_folder_enabled(pool: Pool<'_>, folder_id: String, enabled: bool) -> AppResult<()> {
    set_enabled(&pool, &folder_id, enabled).await
}

#[tauri::command]
pub async fn add_excluded_folder(
    pool: Pool<'_>,
    folder_id: String,
    path: PathBuf,
) -> AppResult<ExcludedFolder> {
    exclude_folder(&pool, &WindowsVolumes, &folder_id, &local_dir(&path)?).await
}

#[tauri::command]
pub async fn remove_excluded_folder(pool: Pool<'_>, id: String) -> AppResult<()> {
    remove_exclusion(&pool, &id).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{db::test_pool, volume::FakeVolumes};

    fn drives() -> FakeVolumes {
        FakeVolumes(vec![("AAAA0001", "E:\\"), ("BBBB0002", "F:\\")])
    }

    async fn add(pool: &SqlitePool, path: &str) -> AppResult<String> {
        add_folder(pool, &drives(), Path::new(path)).await
    }

    async fn paths(pool: &SqlitePool, volumes: &dyn Volumes) -> Vec<String> {
        let folders = list_folders(pool, volumes).await.unwrap();
        folders.into_iter().map(|f| f.path).collect()
    }

    #[tokio::test]
    async fn added_folder_is_listed() {
        let pool = test_pool().await;
        let id = add(&pool, "E:\\Films\\Movies").await.unwrap();
        let folders = list_folders(&pool, &drives()).await.unwrap();
        assert_eq!(folders.len(), 1);
        assert_eq!(folders[0].id, id);
        assert_eq!(folders[0].name, "Movies");
        assert_eq!(folders[0].path, "E:\\Films\\Movies");
        assert!(folders[0].is_enabled);
    }

    #[tokio::test]
    async fn whole_drive_can_be_added() {
        let pool = test_pool().await;
        add(&pool, "E:\\").await.unwrap();
        let folders = list_folders(&pool, &drives()).await.unwrap();
        assert_eq!(
            (folders[0].name.as_str(), folders[0].path.as_str()),
            ("E:\\", "E:\\")
        );
    }

    #[tokio::test]
    async fn rejects_duplicate_and_nested_folder() {
        let pool = test_pool().await;
        add(&pool, "E:\\Movies").await.unwrap();
        for path in ["E:\\Movies", "E:\\MOVIES", "E:\\Movies\\SciFi"] {
            let error = add(&pool, path).await.unwrap_err();
            assert_eq!(error.code(), "FOLDER_ALREADY_COVERED", "{path}");
        }
        // Neither a longer name nor the same path on another drive is nested.
        add(&pool, "E:\\Movies 2").await.unwrap();
        add(&pool, "F:\\Movies").await.unwrap();
    }

    #[tokio::test]
    async fn rejects_parent_of_a_library_folder() {
        let pool = test_pool().await;
        add(&pool, "E:\\Films\\Movies").await.unwrap();
        for path in ["E:\\Films", "E:\\"] {
            let error = add(&pool, path).await.unwrap_err();
            assert_eq!(error.code(), "FOLDER_CONTAINS_LIBRARY_FOLDER", "{path}");
        }
    }

    #[tokio::test]
    async fn listed_path_follows_the_drive_letter() {
        let pool = test_pool().await;
        add(&pool, "E:\\Movies").await.unwrap();
        let moved = FakeVolumes(vec![("AAAA0001", "G:\\")]);
        assert_eq!(paths(&pool, &moved).await, ["G:\\Movies"]);
        // The newest letter is remembered while the drive is away.
        assert_eq!(paths(&pool, &FakeVolumes(vec![])).await, ["G:\\Movies"]);
    }

    #[tokio::test]
    async fn status_tells_missing_folder_from_absent_drive() {
        let pool = test_pool().await;
        let dir = tempfile::tempdir().unwrap();
        let path = local_dir(dir.path()).unwrap();
        add_folder(&pool, &WindowsVolumes, &path).await.unwrap();
        async fn status(pool: &SqlitePool, volumes: &dyn Volumes) -> FolderStatus {
            list_folders(pool, volumes).await.unwrap()[0].status
        }
        assert_eq!(
            status(&pool, &WindowsVolumes).await,
            FolderStatus::Available
        );
        assert_eq!(
            status(&pool, &FakeVolumes(vec![])).await,
            FolderStatus::Offline
        );
        dir.close().unwrap();
        assert_eq!(status(&pool, &WindowsVolumes).await, FolderStatus::Missing);
    }

    #[tokio::test]
    async fn remove_keeps_media_and_progress() {
        let pool = test_pool().await;
        let id = add(&pool, "E:\\Movies").await.unwrap();
        for sql in [
            "INSERT INTO movie (id, title, created_at, updated_at) VALUES ('m', 'Dune', '', '')",
            "INSERT INTO media_file (id, movie_id, library_folder_id, rel_path, file_name, file_size, modified_at)
             SELECT 'f', 'm', id, 'Dune.mkv', 'Dune.mkv', 1, '' FROM library_folder",
            "INSERT INTO watch_progress (media_file_id, position_sec, last_watched_at) VALUES ('f', 90, '')",
        ] {
            sqlx::query(sql).execute(&pool).await.unwrap();
        }

        remove_folder(&pool, &id).await.unwrap();

        assert!(list_folders(&pool, &drives()).await.unwrap().is_empty());
        let position: i64 = sqlx::query_scalar(
            "SELECT position_sec FROM watch_progress JOIN media_file ON media_file.id = media_file_id WHERE movie_id = 'm'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(position, 90);
    }

    #[tokio::test]
    async fn adding_removed_folder_again_restores_it() {
        let pool = test_pool().await;
        let id = add(&pool, "E:\\Movies").await.unwrap();
        set_enabled(&pool, &id, false).await.unwrap();
        remove_folder(&pool, &id).await.unwrap();

        assert_eq!(add(&pool, "E:\\movies").await.unwrap(), id);

        let folders = list_folders(&pool, &drives()).await.unwrap();
        assert_eq!(folders.len(), 1);
        assert!(folders[0].is_enabled);
    }

    #[tokio::test]
    async fn removed_folder_does_not_block_its_subfolder() {
        let pool = test_pool().await;
        let id = add(&pool, "E:\\Movies").await.unwrap();
        remove_folder(&pool, &id).await.unwrap();
        add(&pool, "E:\\Movies\\SciFi").await.unwrap();
        // Bringing the big one back would now list SciFi twice.
        let error = add(&pool, "E:\\Movies").await.unwrap_err();
        assert_eq!(error.code(), "FOLDER_CONTAINS_LIBRARY_FOLDER");
    }

    #[tokio::test]
    async fn folder_can_be_disabled_and_enabled() {
        let pool = test_pool().await;
        let id = add(&pool, "E:\\Movies").await.unwrap();
        for enabled in [false, true] {
            set_enabled(&pool, &id, enabled).await.unwrap();
            assert_eq!(
                list_folders(&pool, &drives()).await.unwrap()[0].is_enabled,
                enabled
            );
        }
    }

    #[tokio::test]
    async fn unknown_or_removed_folder_is_reported() {
        let pool = test_pool().await;
        let id = add(&pool, "E:\\Movies").await.unwrap();
        remove_folder(&pool, &id).await.unwrap();
        for id in [id.as_str(), "no-such-id"] {
            assert_eq!(
                remove_folder(&pool, id).await.unwrap_err().code(),
                "LIBRARY_FOLDER_UNKNOWN"
            );
            assert_eq!(
                set_enabled(&pool, id, true).await.unwrap_err().code(),
                "LIBRARY_FOLDER_UNKNOWN"
            );
        }
    }

    async fn exclude(pool: &SqlitePool, id: &str, path: &str) -> AppResult<ExcludedFolder> {
        exclude_folder(pool, &drives(), id, Path::new(path)).await
    }

    #[tokio::test]
    async fn excluded_folder_is_listed_until_removed() {
        let pool = test_pool().await;
        let id = add(&pool, "E:\\Movies").await.unwrap();
        add(&pool, "F:\\Other").await.unwrap();
        // Typed in another case: the library folder part still has to match.
        let extras = exclude(&pool, &id, "E:\\MOVIES\\Dune\\Extras")
            .await
            .unwrap();
        assert_eq!(extras.rel_path, "Dune\\Extras");

        let folders = list_folders(&pool, &drives()).await.unwrap();
        assert_eq!(folders[0].excluded, [extras]);
        assert!(folders[1].excluded.is_empty());

        remove_exclusion(&pool, &folders[0].excluded[0].id)
            .await
            .unwrap();
        assert!(
            list_folders(&pool, &drives()).await.unwrap()[0]
                .excluded
                .is_empty()
        );
    }

    #[tokio::test]
    async fn excluding_twice_keeps_one_entry() {
        let pool = test_pool().await;
        let id = add(&pool, "E:\\Movies").await.unwrap();
        let first = exclude(&pool, &id, "E:\\Movies\\Extras").await.unwrap();
        let second = exclude(&pool, &id, "E:\\Movies\\extras").await.unwrap();
        assert_eq!(first.id, second.id);
    }

    #[tokio::test]
    async fn only_a_subfolder_can_be_excluded() {
        let pool = test_pool().await;
        let id = add(&pool, "E:\\Movies").await.unwrap();
        for path in ["E:\\Movies", "E:\\Music", "F:\\Movies\\Extras"] {
            let error = exclude(&pool, &id, path).await.unwrap_err();
            assert_eq!(error.code(), "NOT_INSIDE_LIBRARY_FOLDER", "{path}");
        }
        let error = exclude(&pool, "no-such-id", "E:\\Movies\\Extras")
            .await
            .unwrap_err();
        assert_eq!(error.code(), "LIBRARY_FOLDER_UNKNOWN");
    }
}
