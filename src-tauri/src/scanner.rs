use std::{
    collections::{HashMap, HashSet},
    fs::File,
    future::Future,
    io::{Read, Seek, SeekFrom},
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    pin::Pin,
    sync::{
        Arc, LazyLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use chrono::{DateTime, SecondsFormat, Utc};
use futures_util::{StreamExt, stream};
use regex::Regex;
use serde::Serialize;
use sqlx::{SqliteConnection, SqlitePool};
use walkdir::{DirEntry, WalkDir};

use crate::{
    db::begin_write,
    episode::{EpisodeName, read_episodes, read_known},
    error::{AppError, AppResult},
    ffprobe::ProbeInfo,
    filename::{ParsedName, normalize_title, parse_name},
    library::{is_within, path_from_root, text},
    metadata::{move_to_title, queue_if_unknown},
    movies::Kind,
    settings::settings,
    volume::{Volumes, resolve},
};

pub const VIDEO_EXTENSIONS: [&str; 7] = ["mp4", "mkv", "avi", "mov", "wmv", "webm", "m4v"];

/// Files written to the database in one transaction.
const BATCH: usize = 50;
/// Files probed at the same time.
const PROBES: usize = 2;
/// Reading fails at once when a drive is pulled out, but Windows still lists it for a moment.
const DRIVE_LEAVES: Duration = Duration::from_secs(1);
/// Bytes read from each end of a file for its fingerprint.
const CHUNK: u64 = 64 * 1024;
const PROGRESS_EVERY: Duration = Duration::from_millis(200);
/// `FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM`, as on `$RECYCLE.BIN`.
const HIDDEN_SYSTEM: u32 = 0x2 | 0x4;

pub type ProbeFuture = Pin<Box<dyn Future<Output = AppResult<ProbeInfo>> + Send>>;

/// Everything a scan needs. Cheap to clone.
#[derive(Clone)]
pub struct ScanContext {
    pub pool: SqlitePool,
    pub volumes: Arc<dyn Volumes + Send + Sync>,
    pub probe: Arc<dyn Fn(PathBuf) -> ProbeFuture + Send + Sync>,
    /// Set while a film plays. The scan waits.
    pub paused: Arc<AtomicBool>,
    pub cancel: Arc<AtomicBool>,
    pub on_progress: Arc<dyn Fn(&ScanProgress) + Send + Sync>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgress {
    pub folder_id: String,
    pub done: usize,
    pub total: usize,
    pub current_file: String,
}

#[derive(Debug, Default, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanSummary {
    pub added: u32,
    pub updated: u32,
    pub unchanged: u32,
    pub moved: u32,
    pub missing: u32,
    pub errors: Vec<ScanFileError>,
}

impl ScanSummary {
    fn add(&mut self, other: ScanSummary) {
        self.added += other.added;
        self.updated += other.updated;
        self.unchanged += other.unchanged;
        self.moved += other.moved;
        self.missing += other.missing;
        self.errors.extend(other.errors);
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanFileError {
    pub path: String,
    pub code: String,
    pub message: String,
}

/// Brings the database in line with what is on disk in one library folder. Never writes to the disk.
pub async fn scan_folder(ctx: &ScanContext, folder_id: &str) -> AppResult<ScanSummary> {
    let (volume_id, folder_path, enabled): (String, String, bool) = sqlx::query_as(
        "SELECT volume_id, rel_path, is_enabled FROM library_folder WHERE id = ? AND removed_at IS NULL",
    )
    .bind(folder_id)
    .fetch_optional(&ctx.pool)
    .await?
    .ok_or_else(|| known("LIBRARY_FOLDER_UNKNOWN", "This folder is not in the library".into()))?;
    if !enabled {
        return Err(known("FOLDER_DISABLED", "This folder is turned off".into()));
    }
    let root = reachable_root(ctx, folder_id, &volume_id, &folder_path).await?;

    let excluded: Vec<String> =
        sqlx::query_scalar("SELECT rel_path FROM excluded_folder WHERE library_folder_id = ?")
            .bind(folder_id)
            .fetch_all(&ctx.pool)
            .await?;
    let (walked, episodes) = {
        let root = root.clone();
        tokio::task::spawn_blocking(move || {
            let walked = walk(&root, &excluded);
            let paths: Vec<String> = walked.files.iter().map(|f| f.rel_path.clone()).collect();
            (walked, read_episodes(&paths))
        })
        .await
        .map_err(|error| AppError::Internal(error.to_string()))?
    };

    let known_files: Vec<KnownFile> = sqlx::query_as(
        "SELECT id, rel_path, file_size, modified_at, status FROM media_file WHERE library_folder_id = ?",
    )
    .bind(folder_id)
    .fetch_all(&ctx.pool)
    .await?;
    let mut known_files: HashMap<String, KnownFile> = known_files
        .into_iter()
        .map(|f| (f.rel_path.to_lowercase(), f))
        .collect();

    let seen: HashSet<String> = walked
        .files
        .iter()
        .map(|f| f.rel_path.to_lowercase())
        .collect();
    let mut summary = ScanSummary::default();
    let mut work = Vec::new();
    let mut revived = Vec::new();
    for found in walked.files {
        match known_files.remove(&found.rel_path.to_lowercase()) {
            Some(file) if file.file_size == found.size && file.modified_at == found.modified_at => {
                summary.unchanged += 1;
                if file.status != "available" || file.rel_path != found.rel_path {
                    revived.push((file.id, found));
                }
            }
            file => work.push((file.map(|f| f.id), found)),
        }
    }

    let mut tx = begin_write(&ctx.pool).await?;
    for (id, found) in &revived {
        sqlx::query(
            "UPDATE media_file SET status = 'available', rel_path = ?, file_name = ? WHERE id = ?",
        )
        .bind(&found.rel_path)
        .bind(&found.file_name)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    let total = summary.unchanged as usize + work.len();
    let mut done = summary.unchanged as usize;
    let mut last_progress: Option<Instant> = None;
    let mut claimed = HashSet::new();
    // The total, before the first batch: probing 50 files can take a while.
    if let Some((_, first)) = work.first() {
        (ctx.on_progress)(&ScanProgress {
            folder_id: folder_id.to_owned(),
            done,
            total,
            current_file: first.rel_path.clone(),
        });
    }
    for batch in work.chunks(BATCH) {
        if ctx.cancel.load(Ordering::Relaxed) {
            return Err(known("SCAN_CANCELLED", "The scan was stopped".into()));
        }
        // Collected first, so the closure is not kept inside the future, which has to be Send.
        let inspections: Vec<_> = batch
            .iter()
            .map(|(id, found)| inspect(ctx, &root, id.clone(), found.clone()))
            .collect();
        let inspected: Vec<Inspected> = stream::iter(inspections).buffered(PROBES).collect().await;
        // A drive that was pulled out makes good files look broken. They would stay that way,
        // because the next scan sees them unchanged.
        if inspected
            .iter()
            .any(|(_, _, read, _, probe)| read.is_err() || matches!(probe, Some(Err(_))))
        {
            // ponytail: a fixed second, which each batch with a broken file pays too. Watch for
            // Windows' own device messages if a drive ever takes longer to go.
            tokio::time::sleep(DRIVE_LEAVES).await;
            reachable_root(ctx, folder_id, &volume_id, &folder_path).await?;
        }

        let mut tx = begin_write(&ctx.pool).await?;
        for (id, found, fingerprint, moved_from, probe) in inspected {
            let path = root.join(&found.rel_path).to_string_lossy().into_owned();
            let fingerprint = match fingerprint {
                Ok(fingerprint) => fingerprint,
                Err(error) => {
                    summary
                        .errors
                        .push(file_error(path, "READ_FAILED", error.to_string()));
                    continue;
                }
            };
            if let Some(old) = moved_from {
                // A copy found in the same batch may have claimed this row already.
                if claimed.insert(old.clone()) {
                    move_file(&mut tx, &old, folder_id, &found).await?;
                    summary.moved += 1;
                    continue;
                }
            }
            // ponytail: the rare copy that lost its row above is added without details.
            // Probe it here if that ever shows up.
            let Some(probe) = probe else {
                add_file(
                    &mut tx,
                    folder_id,
                    &found,
                    &fingerprint,
                    None,
                    None,
                    &episodes,
                )
                .await?;
                summary.added += 1;
                continue;
            };
            let probe_error = probe.as_ref().err().map(|error| error.to_string());
            if let Err(error) = &probe {
                summary
                    .errors
                    .push(file_error(path, error.code(), error.to_string()));
            }
            let info = probe.ok();
            match id {
                Some(id) => {
                    update_file(
                        &mut tx,
                        &id,
                        &found,
                        &fingerprint,
                        info.as_ref(),
                        probe_error.as_deref(),
                    )
                    .await?;
                    summary.updated += 1;
                }
                None => {
                    add_file(
                        &mut tx,
                        folder_id,
                        &found,
                        &fingerprint,
                        info.as_ref(),
                        probe_error.as_deref(),
                        &episodes,
                    )
                    .await?;
                    summary.added += 1;
                }
            }
        }
        tx.commit().await?;

        done += batch.len();
        if last_progress.is_none_or(|at| at.elapsed() >= PROGRESS_EVERY) || done == total {
            last_progress = Some(Instant::now());
            (ctx.on_progress)(&ScanProgress {
                folder_id: folder_id.to_owned(),
                done,
                total,
                current_file: batch
                    .last()
                    .map(|(_, f)| f.rel_path.clone())
                    .unwrap_or_default(),
            });
        }
    }

    // Files the walk did not see are only missing if the drive is still here.
    reachable_root(ctx, folder_id, &volume_id, &folder_path).await?;
    let present: Vec<(String, String)> = sqlx::query_as(
        "SELECT id, rel_path FROM media_file WHERE library_folder_id = ? AND status <> 'missing'",
    )
    .bind(folder_id)
    .fetch_all(&ctx.pool)
    .await?;
    let mut tx = begin_write(&ctx.pool).await?;
    for (id, rel_path) in present {
        let unreadable = walked
            .unreadable
            .iter()
            .any(|dir| is_within(&rel_path, dir));
        if !seen.contains(&rel_path.to_lowercase()) && !unreadable {
            sqlx::query("UPDATE media_file SET status = 'missing' WHERE id = ?")
                .bind(id)
                .execute(&mut *tx)
                .await?;
            summary.missing += 1;
        }
    }
    regroup(&mut tx, folder_id, &episodes).await?;
    tx.commit().await?;

    sqlx::query("UPDATE library_folder SET last_scanned_at = ? WHERE id = ?")
        .bind(now())
        .bind(folder_id)
        .execute(&ctx.pool)
        .await?;
    Ok(summary)
}

/// Root of the folder, after checking that it can be read.
/// When it cannot, its files are marked `offline` (drive away) or `missing` (folder gone).
async fn reachable_root(
    ctx: &ScanContext,
    folder_id: &str,
    volume_id: &str,
    folder_path: &str,
) -> AppResult<PathBuf> {
    let (status, error) = match resolve(&*ctx.volumes, volume_id, folder_path) {
        Some(root) if root.is_dir() => return Ok(root),
        Some(_) => (
            "missing",
            known(
                "FOLDER_MISSING",
                "The folder is no longer on its drive".into(),
            ),
        ),
        None => (
            "offline",
            known(
                "DRIVE_OFFLINE",
                "The drive of this folder is not connected".into(),
            ),
        ),
    };
    sqlx::query(
        "UPDATE media_file SET status = ? WHERE library_folder_id = ? AND status = 'available'",
    )
    .bind(status)
    .bind(folder_id)
    .execute(&ctx.pool)
    .await?;
    Err(error)
}

type Inspected = (
    Option<String>,
    Found,
    std::io::Result<String>,
    Option<String>,
    Option<AppResult<ProbeInfo>>,
);

/// The app's scanner. One scan at a time.
pub struct Scanner {
    pub ctx: ScanContext,
    running: Arc<AtomicBool>,
}

/// Held while a scan runs. Dropping it frees the scanner.
pub struct Running {
    running: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
}

impl Scanner {
    pub fn new(ctx: ScanContext) -> Self {
        Self {
            ctx,
            running: Arc::default(),
        }
    }

    pub fn begin(&self) -> AppResult<Running> {
        if self.running.swap(true, Ordering::AcqRel) {
            return Err(known("SCAN_RUNNING", "A scan is already running".into()));
        }
        self.ctx.cancel.store(false, Ordering::Relaxed);
        Ok(Running {
            running: self.running.clone(),
            cancel: self.ctx.cancel.clone(),
        })
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.cancel.store(false, Ordering::Relaxed);
        self.running.store(false, Ordering::Release);
    }
}

/// A folder that could not be scanned. `folder_id` is empty when the library itself failed.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderError {
    pub folder_id: Option<String>,
    pub code: String,
    pub message: String,
}

/// Scans each target (a folder, or `None` for all) and adds up the results.
pub async fn run(
    ctx: &ScanContext,
    targets: Vec<Option<String>>,
) -> (ScanSummary, Vec<FolderError>) {
    let mut total = ScanSummary::default();
    let mut errors = Vec::new();
    let failed = |folder_id: Option<String>, error: AppError| FolderError {
        folder_id,
        code: error.code().to_owned(),
        message: error.to_string(),
    };
    for target in targets {
        match scan_library(ctx, target.as_deref()).await {
            Ok(results) => {
                for (folder_id, result) in results {
                    match result {
                        Ok(summary) => total.add(summary),
                        Err(error) => errors.push(failed(Some(folder_id), error)),
                    }
                }
            }
            Err(error) => errors.push(failed(None, error)),
        }
    }
    (total, errors)
}

/// Scans one folder, or every enabled folder. Returns each folder's result.
pub async fn scan_library(
    ctx: &ScanContext,
    folder_id: Option<&str>,
) -> AppResult<Vec<(String, AppResult<ScanSummary>)>> {
    let ids: Vec<String> = match folder_id {
        Some(id) => vec![id.to_owned()],
        None => {
            sqlx::query_scalar(
                "SELECT id FROM library_folder WHERE removed_at IS NULL AND is_enabled = 1 ORDER BY name",
            )
            .fetch_all(&ctx.pool)
            .await?
        }
    };
    let mut results = Vec::new();
    for id in ids {
        if ctx.cancel.load(Ordering::Relaxed) {
            break;
        }
        let result = scan_folder(ctx, &id).await;
        results.push((id, result));
    }
    Ok(results)
}

/// Marks files on drives that went away as `offline`. Returns the folders whose drive came back,
/// which need a scan, and whether any file was marked.
pub async fn refresh_availability(ctx: &ScanContext) -> AppResult<(Vec<String>, bool)> {
    let folders: Vec<(String, String, String, bool)> = sqlx::query_as(
        "SELECT id, volume_id, rel_path,
            EXISTS (SELECT 1 FROM media_file WHERE library_folder_id = library_folder.id AND status = 'offline')
         FROM library_folder WHERE removed_at IS NULL AND is_enabled = 1",
    )
    .fetch_all(&ctx.pool)
    .await?;
    let mut back = Vec::new();
    let mut changed = false;
    for (id, volume_id, folder_path, has_offline) in folders {
        match resolve(&*ctx.volumes, &volume_id, &folder_path) {
            Some(root) if root.is_dir() => {
                if has_offline {
                    back.push(id);
                }
            }
            // A folder gone from a drive that is here waits for its scan.
            Some(_) => {}
            None => {
                let marked = sqlx::query(
                    "UPDATE media_file SET status = 'offline' WHERE library_folder_id = ? AND status = 'available'",
                )
                .bind(&id)
                .execute(&ctx.pool)
                .await?;
                changed |= marked.rows_affected() > 0;
            }
        }
    }
    Ok((back, changed))
}

/// Folders to scan without being asked, now that the app starts or its window is active again, and
/// whether any file was marked as away or back.
pub async fn due_for_scan(ctx: &ScanContext, starting: bool) -> AppResult<(Vec<String>, bool)> {
    let (back, changed) = refresh_availability(ctx).await?;
    let settings = settings(&ctx.pool).await?;
    if starting && settings.scan_on_start {
        // Drives that are away were just marked. Scanning them would only give an error.
        let folders: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT id, volume_id, rel_path FROM library_folder
             WHERE removed_at IS NULL AND is_enabled = 1 ORDER BY name",
        )
        .fetch_all(&ctx.pool)
        .await?;
        let due = folders
            .into_iter()
            .filter(|(_, volume_id, path)| resolve(&*ctx.volumes, volume_id, path).is_some())
            .map(|(id, ..)| id)
            .collect();
        return Ok((due, changed));
    }
    if settings.scan_on_return {
        return Ok((back, changed));
    }
    let changed = changed || !back.is_empty();
    for id in back {
        sqlx::query("UPDATE media_file SET status = 'available' WHERE library_folder_id = ? AND status = 'offline'")
            .bind(id)
            .execute(&ctx.pool)
            .await?;
    }
    Ok((Vec::new(), changed))
}

/// A file the user may need to fix: gone from its drive, or unreadable by FFprobe.
#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ProblemFile {
    pub id: String,
    pub rel_path: String,
    pub status: String,
    pub probe_error: Option<String>,
    pub movie_title: String,
}

/// Files of one folder that are missing or failed their probe, by path.
pub async fn problem_files(pool: &SqlitePool, folder_id: &str) -> AppResult<Vec<ProblemFile>> {
    Ok(sqlx::query_as(
        "SELECT f.id, f.rel_path, f.status, f.probe_error, m.title AS movie_title
         FROM media_file f JOIN movie m ON m.id = f.movie_id
         WHERE f.library_folder_id = ? AND (f.status = 'missing' OR f.probe_error IS NOT NULL)
         ORDER BY f.rel_path",
    )
    .bind(folder_id)
    .fetch_all(pool)
    .await?)
}

/// Points a known file at another place, chosen by the user. `path` is a real local path.
pub async fn relink_media(ctx: &ScanContext, media_id: &str, path: &Path) -> AppResult<()> {
    if !is_video(path) {
        return Err(known(
            "NOT_A_VIDEO",
            format!("{} is not a video file", path.display()),
        ));
    }
    let exists: Option<String> = sqlx::query_scalar("SELECT id FROM media_file WHERE id = ?")
        .bind(media_id)
        .fetch_optional(&ctx.pool)
        .await?;
    if exists.is_none() {
        return Err(known(
            "MEDIA_UNKNOWN",
            "This file is not in the library".into(),
        ));
    }

    let volume_id = ctx.volumes.id_of(path)?;
    let from_root = path_from_root(path)?;
    let folders: Vec<(String, String)> = sqlx::query_as(
        "SELECT id, rel_path FROM library_folder WHERE volume_id = ? AND removed_at IS NULL AND is_enabled = 1",
    )
    .bind(&volume_id)
    .fetch_all(&ctx.pool)
    .await?;
    let (folder_id, folder_path) = folders
        .into_iter()
        .find(|(_, folder)| is_within(&from_root, folder))
        .ok_or_else(|| {
            known(
                "NOT_IN_LIBRARY",
                format!("{} is not inside a library folder", path.display()),
            )
        })?;
    let depth = Path::new(&folder_path).components().count();
    let rel_path: PathBuf = Path::new(&from_root).components().skip(depth).collect();

    let meta = std::fs::metadata(path)?;
    let found = Found {
        rel_path: text(&rel_path)?.to_owned(),
        file_name: text(Path::new(path.file_name().unwrap_or_default()))?.to_owned(),
        size: meta.len() as i64,
        modified_at: meta.modified().map(time_text)?,
    };
    let taken: Option<String> = sqlx::query_scalar(
        "SELECT id FROM media_file WHERE library_folder_id = ? AND rel_path = ? AND id <> ?",
    )
    .bind(&folder_id)
    .bind(&found.rel_path)
    .bind(media_id)
    .fetch_optional(&ctx.pool)
    .await?;
    if taken.is_some() {
        return Err(known(
            "MEDIA_PATH_TAKEN",
            format!("{} is already in the library", path.display()),
        ));
    }

    let fingerprint = {
        let path = path.to_owned();
        tokio::task::spawn_blocking(move || fingerprint(&path))
            .await
            .map_err(|error| AppError::Internal(error.to_string()))??
    };
    let probe = (ctx.probe)(path.to_owned()).await;
    let probe_error = probe.as_ref().err().map(ToString::to_string);
    let mut tx = begin_write(&ctx.pool).await?;
    move_file(&mut tx, media_id, &folder_id, &found).await?;
    update_file(
        &mut tx,
        media_id,
        &found,
        &fingerprint,
        probe.as_ref().ok(),
        probe_error.as_deref(),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Fingerprint of one file, then the row it moved from, or else its probe. Waits while a film plays.
async fn inspect(ctx: &ScanContext, root: &Path, id: Option<String>, found: Found) -> Inspected {
    while ctx.paused.load(Ordering::Relaxed) && !ctx.cancel.load(Ordering::Relaxed) {
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    let path = root.join(&found.rel_path);
    let fingerprint = {
        let path = path.clone();
        tokio::task::spawn_blocking(move || fingerprint(&path))
            .await
            .unwrap_or_else(|error| Err(std::io::Error::other(error.to_string())))
    };
    let moved_from = match (&fingerprint, &id) {
        (Ok(fingerprint), None) => moved_from(ctx, fingerprint).await,
        _ => None,
    };
    let probe = match moved_from {
        Some(_) => None,
        None => Some((ctx.probe)(path).await),
    };
    (id, found, fingerprint, moved_from, probe)
}

/// A known file with this fingerprint that is no longer where it was, or sits in a removed folder.
/// A file on a drive that is away counts as still there, so a copy is not taken for a move.
async fn moved_from(ctx: &ScanContext, fingerprint: &str) -> Option<String> {
    let files: Vec<(String, String, String, String, bool)> = sqlx::query_as(
        "SELECT f.id, lf.volume_id, lf.rel_path, f.rel_path, lf.removed_at IS NOT NULL
         FROM media_file f JOIN library_folder lf ON lf.id = f.library_folder_id WHERE f.fingerprint = ?",
    )
    .bind(fingerprint)
    .fetch_all(&ctx.pool)
    .await
    .ok()?;
    files
        .into_iter()
        .find_map(|(id, volume_id, folder, file, removed)| {
            let rel = Path::new(&folder).join(file);
            let gone =
                || resolve(&*ctx.volumes, &volume_id, rel.to_str()?).map(|path| !path.exists());
            (removed || gone() == Some(true)).then_some(id)
        })
}

/// Points an existing row at the file's new place. Its id, film, and watch progress stay.
async fn move_file(
    conn: &mut SqliteConnection,
    id: &str,
    folder_id: &str,
    found: &Found,
) -> AppResult<()> {
    let episode: Option<(String, String)> = sqlx::query_as(
        "SELECT f.movie_id, f.rel_path FROM media_file f JOIN movie m ON m.id = f.movie_id
         WHERE f.id = ? AND m.kind = 'series' AND f.placement_locked = 0",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some((series, old_path)) = episode {
        renumber(conn, id, &old_path, &found.rel_path).await?;
        queue_if_unknown(conn, &series).await?;
    }
    sqlx::query(
        "UPDATE media_file SET library_folder_id = ?, rel_path = ?, file_name = ?, file_size = ?,
            modified_at = ?, status = 'available'
         WHERE id = ?",
    )
    .bind(folder_id)
    .bind(&found.rel_path)
    .bind(&found.file_name)
    .bind(found.size)
    .bind(&found.modified_at)
    .bind(id)
    .execute(conn)
    .await?;
    Ok(())
}

/// Gives an episode the number in its new name. A name that still says the same changes nothing,
/// because the file may have a better number by now.
async fn renumber(
    conn: &mut SqliteConnection,
    id: &str,
    old_path: &str,
    new_path: &str,
) -> AppResult<()> {
    let number = |name: &EpisodeName| (name.season, name.episode, name.episode_end);
    let Some(name) = read_known(new_path) else {
        return Ok(());
    };
    if read_known(old_path).is_some_and(|old| number(&old) == number(&name)) {
        return Ok(());
    }
    // An extra has no season. An episode without one stays in its season.
    sqlx::query(
        "UPDATE media_file SET season = iif(?1 IS NULL AND ?2 IS NOT NULL, coalesce(season, 1), ?1),
            episode = ?2, episode_end = ?3
         WHERE id = ?4",
    )
    .bind(name.season)
    .bind(name.episode)
    .bind(name.episode_end)
    .bind(id)
    .execute(conn)
    .await?;
    Ok(())
}

async fn add_file(
    conn: &mut SqliteConnection,
    folder_id: &str,
    found: &Found,
    fingerprint: &str,
    info: Option<&ProbeInfo>,
    probe_error: Option<&str>,
    episodes: &Episodes,
) -> AppResult<()> {
    let episode = episodes.get(&found.rel_path);
    let movie_id = match episode {
        Some(name) => find_or_add_series(conn, folder_id, episodes, name).await?,
        None => film_of_file(conn, &found.rel_path, info.and_then(|i| i.duration_sec)).await?,
    };
    sqlx::query(
        "INSERT INTO media_file (id, movie_id, library_folder_id, rel_path, file_name, file_size, modified_at,
            fingerprint, container, duration, width, height, video_codec, audio_codec, probe_error,
            season, episode, episode_end)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(&movie_id)
    .bind(folder_id)
    .bind(&found.rel_path)
    .bind(&found.file_name)
    .bind(found.size)
    .bind(&found.modified_at)
    .bind(fingerprint)
    .bind(info.and_then(|i| i.container.clone()))
    .bind(info.and_then(|i| i.duration_sec))
    .bind(info.and_then(|i| i.width))
    .bind(info.and_then(|i| i.height))
    .bind(info.and_then(|i| i.video_codec.clone()))
    .bind(info.and_then(|i| i.audio_codec.clone()))
    .bind(probe_error)
    .bind(episode.and_then(season_of))
    .bind(episode.and_then(|e| e.episode))
    .bind(episode.and_then(|e| e.episode_end))
    .execute(&mut *conn)
    .await?;
    queue_if_unknown(conn, &movie_id).await
}

/// A series with numbers but no season has one season.
fn season_of(episode: &EpisodeName) -> Option<i64> {
    episode.season.or(episode.episode.map(|_| 1))
}

/// A file whose content changed. It keeps its film and its watch progress.
async fn update_file(
    conn: &mut SqliteConnection,
    id: &str,
    found: &Found,
    fingerprint: &str,
    info: Option<&ProbeInfo>,
    probe_error: Option<&str>,
) -> AppResult<()> {
    sqlx::query(
        "UPDATE media_file SET rel_path = ?, file_name = ?, file_size = ?, modified_at = ?, fingerprint = ?,
            container = coalesce(?, container), duration = coalesce(?, duration), width = coalesce(?, width),
            height = coalesce(?, height), video_codec = coalesce(?, video_codec),
            audio_codec = coalesce(?, audio_codec), probe_error = ?, status = 'available'
         WHERE id = ?",
    )
    .bind(&found.rel_path)
    .bind(&found.file_name)
    .bind(found.size)
    .bind(&found.modified_at)
    .bind(fingerprint)
    .bind(info.and_then(|i| i.container.clone()))
    .bind(info.and_then(|i| i.duration_sec))
    .bind(info.and_then(|i| i.width))
    .bind(info.and_then(|i| i.height))
    .bind(info.and_then(|i| i.video_codec.clone()))
    .bind(info.and_then(|i| i.audio_codec.clone()))
    .bind(probe_error)
    .bind(id)
    .execute(conn)
    .await?;
    Ok(())
}

/// The film a file is, by its name.
pub(crate) async fn film_of_file(
    conn: &mut SqliteConnection,
    rel_path: &str,
    duration_sec: Option<i64>,
) -> AppResult<String> {
    let runtime = duration_sec.map(|sec| (sec + 30) / 60);
    find_or_add_movie(conn, &film_name(rel_path), runtime).await
}

/// Films merge only when the title and the year match. Without a year every file is its own film.
async fn find_or_add_movie(
    conn: &mut SqliteConnection,
    name: &ParsedName,
    runtime: Option<i64>,
) -> AppResult<String> {
    if let Some(year) = name.year
        && let Some(id) = find_movie(conn, &name.title, year).await?
    {
        return Ok(id);
    }
    add_title(conn, Kind::Movie, &name.title, name.year, runtime).await
}

pub(crate) async fn add_title(
    conn: &mut SqliteConnection,
    kind: Kind,
    title: &str,
    year: Option<i32>,
    runtime: Option<i64>,
) -> AppResult<String> {
    let id = uuid::Uuid::new_v4().to_string();
    let now = now();
    sqlx::query(
        "INSERT INTO movie (id, kind, title, release_year, runtime, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(kind)
    .bind(title)
    .bind(year)
    .bind(runtime)
    .bind(&now)
    .bind(&now)
    .execute(&mut *conn)
    .await?;
    reindex_movie(conn, &id).await?;
    Ok(id)
}

/// The film of a year that has this title, or had it before it was translated.
pub(crate) async fn find_movie(
    conn: &mut SqliteConnection,
    title: &str,
    year: i32,
) -> AppResult<Option<String>> {
    let key = normalize_title(title);
    let films: Vec<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT id, title, original_title FROM movie WHERE release_year = ? AND kind = 'movie'",
    )
    .bind(year)
    .fetch_all(conn)
    .await?;
    let same = |title: &str| normalize_title(title) == key;
    Ok(films
        .into_iter()
        .find(|(_, title, original)| same(title) || original.as_deref().is_some_and(same))
        .map(|(id, ..)| id))
}

/// The series that has this title, or had it before it was translated or renamed.
async fn find_or_add_series(
    conn: &mut SqliteConnection,
    folder_id: &str,
    episodes: &Episodes,
    name: &EpisodeName,
) -> AppResult<String> {
    let known = match find_series(conn, &name.title, name.year).await? {
        Some(id) => Some(id),
        None => find_by_neighbours(conn, folder_id, episodes, name).await?,
    };
    if let Some(id) = known {
        // Keeps a series of another year from joining it later.
        let changed = sqlx::query(
            "UPDATE movie SET release_year = ?1 WHERE id = ?2 AND release_year IS NULL AND ?1 IS NOT NULL
                AND NOT EXISTS (SELECT 1 FROM json_each(locked_fields_json) WHERE value = 'releaseYear')",
        )
        .bind(name.year)
        .bind(&id)
        .execute(&mut *conn)
        .await?;
        if changed.rows_affected() > 0 {
            reindex_movie(conn, &id).await?;
        }
        return Ok(id);
    }
    add_title(conn, Kind::Series, &name.title, name.year, None).await
}

/// Moves films that turn out to be episodes into their series: films from before ReelVault knew
/// series, and the first episodes of one that comes out weekly. A film the user or TMDB knows as
/// a film stays one.
async fn regroup(
    conn: &mut SqliteConnection,
    folder_id: &str,
    episodes: &Episodes,
) -> AppResult<()> {
    let films: Vec<(String, String)> = sqlx::query_as(
        "SELECT f.id, f.rel_path FROM media_file f JOIN movie m ON m.id = f.movie_id
         WHERE f.library_folder_id = ? AND f.placement_locked = 0 AND m.kind = 'movie'
            AND m.match_state NOT IN ('matched', 'manual') AND m.locked_fields_json = '[]'
         ORDER BY f.rel_path",
    )
    .bind(folder_id)
    .fetch_all(&mut *conn)
    .await?;
    for (id, rel_path) in films {
        let Some(name) = episodes.get(&rel_path) else {
            continue;
        };
        let series = find_or_add_series(conn, folder_id, episodes, name).await?;
        sqlx::query("UPDATE media_file SET season = ?, episode = ?, episode_end = ? WHERE id = ?")
            .bind(season_of(name))
            .bind(name.episode)
            .bind(name.episode_end)
            .bind(&id)
            .execute(&mut *conn)
            .await?;
        move_to_title(conn, &[id], &series).await?;
        queue_if_unknown(conn, &series).await?;
    }
    Ok(())
}

/// The series of this title. Years count only when both sides have one.
pub(crate) async fn find_series(
    conn: &mut SqliteConnection,
    title: &str,
    year: Option<i32>,
) -> AppResult<Option<String>> {
    let key = normalize_title(title);
    let series: Vec<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT id, title, original_title FROM movie
         WHERE kind = 'series' AND (?1 IS NULL OR release_year IS NULL OR release_year = ?1)
         ORDER BY release_year IS ?1 DESC, created_at, id",
    )
    .bind(year)
    .fetch_all(conn)
    .await?;
    let same = |title: &str| normalize_title(title) == key;
    Ok(series
        .into_iter()
        .find(|(_, title, original)| same(title) || original.as_deref().is_some_and(same))
        .map(|(id, ..)| id))
}

/// The series that files with the same name in this folder already belong to.
async fn find_by_neighbours(
    conn: &mut SqliteConnection,
    folder_id: &str,
    episodes: &Episodes,
    name: &EpisodeName,
) -> AppResult<Option<String>> {
    let neighbours: Vec<&String> = episodes
        .iter()
        .filter(|(_, other)| other.title == name.title && other.year == name.year)
        .map(|(path, _)| path)
        .collect();
    // Where the user put a file says nothing about the others.
    Ok(sqlx::query_scalar(
        "SELECT m.id FROM json_each(?) path
         JOIN media_file f ON f.library_folder_id = ? AND f.rel_path = path.value AND f.placement_locked = 0
         JOIN movie m ON m.id = f.movie_id AND m.kind = 'series' LIMIT 1",
    )
    .bind(sqlx::types::Json(neighbours))
    .bind(folder_id)
    .fetch_optional(conn)
    .await?)
}

/// Title and year from the file name, or from its folder when that is named like `Dune (2021)`.
fn film_name(rel_path: &str) -> ParsedName {
    static NAMES_A_FILM: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[(\[](19|20)\d{2}[)\]]").expect("pattern is valid"));
    let path = Path::new(rel_path);
    let from_file = parse_name(&path.file_name().unwrap_or_default().to_string_lossy());
    let folder = path
        .parent()
        .and_then(Path::file_name)
        .map(|n| n.to_string_lossy());
    match folder {
        Some(folder) if from_file.year.is_none() && NAMES_A_FILM.is_match(&folder) => {
            // A folder has no extension. Keep dots in its name from looking like one.
            parse_name(&format!("{folder}.dir"))
        }
        _ => from_file,
    }
}

/// Removes the search entry of one film. Call it before the film itself goes.
pub async fn unindex_movie(conn: &mut SqliteConnection, movie_id: &str) -> AppResult<()> {
    // The film's rowid keys its entry, so it is found without a full scan.
    sqlx::query("DELETE FROM movie_fts WHERE rowid = (SELECT rowid FROM movie WHERE id = ?)")
        .bind(movie_id)
        .execute(conn)
        .await?;
    Ok(())
}

/// Rebuilds the search entry of one film.
pub async fn reindex_movie(conn: &mut SqliteConnection, movie_id: &str) -> AppResult<()> {
    unindex_movie(conn, movie_id).await?;
    sqlx::query(
        "INSERT INTO movie_fts (rowid, movie_id, title, original_title, release_year, genres, directors, cast_names)
         SELECT m.rowid, m.id, m.title, m.original_title, m.release_year,
            (SELECT group_concat(g.name, ' ') FROM movie_genre mg JOIN genre g ON g.id = mg.genre_id
             WHERE mg.movie_id = m.id),
            (SELECT group_concat(CASE j.type WHEN 'object' THEN j.value ->> 'name' ELSE j.value END, ' ')
             FROM json_each(m.directors_json) j),
            (SELECT group_concat(CASE j.type WHEN 'object' THEN j.value ->> 'name' ELSE j.value END, ' ')
             FROM json_each(m.cast_json) j)
         FROM movie m WHERE m.id = ?",
    )
    .bind(movie_id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// The files of a library folder that are episodes, by relative path.
type Episodes = HashMap<String, EpisodeName>;

#[derive(sqlx::FromRow)]
struct KnownFile {
    id: String,
    rel_path: String,
    file_size: i64,
    modified_at: String,
    status: String,
}

/// A video file on disk. `rel_path` is relative to the library folder.
#[derive(Debug, Clone)]
struct Found {
    rel_path: String,
    file_name: String,
    size: i64,
    modified_at: String,
}

#[derive(Default)]
struct Walk {
    files: Vec<Found>,
    /// Lower-case relative paths that could not be read. Files under them keep their status.
    unreadable: Vec<String>,
}

fn walk(root: &Path, excluded: &[String]) -> Walk {
    let rel = |path: &Path| path.strip_prefix(root).ok()?.to_str().map(str::to_owned);
    let skip = |entry: &DirEntry| {
        entry.depth() > 0
            && entry.file_type().is_dir()
            && (entry
                .metadata()
                .is_ok_and(|m| m.file_attributes() & HIDDEN_SYSTEM == HIDDEN_SYSTEM)
                || rel(entry.path()).is_some_and(|r| excluded.iter().any(|x| is_within(&r, x))))
    };

    let mut walked = Walk::default();
    for entry in WalkDir::new(root).into_iter().filter_entry(|e| !skip(e)) {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                walked
                    .unreadable
                    .extend(error.path().and_then(rel).map(|r| r.to_lowercase()));
                continue;
            }
        };
        if !entry.file_type().is_file() || !is_video(entry.path()) {
            continue;
        }
        // ponytail: names that are not valid Unicode are skipped. Report them if anyone has such files.
        let (Some(rel_path), Some(file_name)) = (rel(entry.path()), entry.file_name().to_str())
        else {
            continue;
        };
        match entry.metadata() {
            Ok(meta) => walked.files.push(Found {
                file_name: file_name.to_owned(),
                size: meta.len() as i64,
                modified_at: meta.modified().map(time_text).unwrap_or_default(),
                rel_path,
            }),
            Err(_) => walked.unreadable.push(rel_path.to_lowercase()),
        }
    }
    walked
}

pub fn is_video(path: &Path) -> bool {
    let extension = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    VIDEO_EXTENSIONS.contains(&extension.as_str())
}

/// BLAKE3 of the size, the first 64 KB, and the last 64 KB. Finds a file again after it moved.
fn fingerprint(path: &Path) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    let mut hasher = blake3::Hasher::new();
    hasher.update(&size.to_le_bytes());
    let mut chunk = Vec::with_capacity(CHUNK as usize);
    (&mut file).take(CHUNK).read_to_end(&mut chunk)?;
    hasher.update(&chunk);
    if size > CHUNK {
        file.seek(SeekFrom::Start((size - CHUNK).max(CHUNK)))?;
        chunk.clear();
        file.take(CHUNK).read_to_end(&mut chunk)?;
        hasher.update(&chunk);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

fn time_text(time: std::time::SystemTime) -> String {
    DateTime::<Utc>::from(time).to_rfc3339_opts(SecondsFormat::Millis, true)
}

pub(crate) fn now() -> String {
    time_text(std::time::SystemTime::now())
}

fn known(code: &'static str, message: String) -> AppError {
    AppError::Known { code, message }
}

fn file_error(path: String, code: &str, message: String) -> ScanFileError {
    ScanFileError {
        path,
        code: code.to_owned(),
        message,
    }
}

/// What the window calls. Scans run in the background and report through events:
/// `scan_started`, `scan_progress`, one `scan_error` per failed folder, then `scan_completed`.
pub mod commands {
    use std::{path::PathBuf, sync::Arc};

    use serde::Serialize;
    use sqlx::SqlitePool;
    use tauri::{AppHandle, Emitter, Manager, State};

    use super::{Running, ScanContext, ScanSummary, Scanner};
    use crate::{
        error::AppResult,
        ffprobe, metadata,
        volume::{WindowsVolumes, local_file},
    };

    /// The app's scanner. FFprobe ships next to the app's exe.
    pub fn scanner(app: &AppHandle, pool: SqlitePool) -> AppResult<Scanner> {
        let bin = std::env::current_exe()?.with_file_name("ffprobe.exe");
        let window = app.clone();
        Ok(Scanner::new(ScanContext {
            pool,
            volumes: Arc::new(WindowsVolumes),
            probe: Arc::new(move |file| {
                let bin = bin.clone();
                Box::pin(async move { ffprobe::probe(&bin, &file).await })
            }),
            paused: Arc::default(),
            cancel: Arc::default(),
            on_progress: Arc::new(move |progress| {
                let _ = window.emit("scan_progress", progress);
            }),
        }))
    }

    /// `automatic` scans were not asked for, so the window says less about them.
    #[derive(Clone, Serialize)]
    struct Started {
        automatic: bool,
    }

    #[derive(Clone, Serialize)]
    struct Completed {
        summary: ScanSummary,
        automatic: bool,
    }

    fn start(app: AppHandle, running: Running, targets: Vec<Option<String>>, automatic: bool) {
        tauri::async_runtime::spawn(async move {
            let _running = running;
            let ctx = app.state::<Scanner>().ctx.clone();
            let _ = app.emit("scan_started", Started { automatic });
            let (summary, errors) = super::run(&ctx, targets).await;
            for error in errors {
                let _ = app.emit("scan_error", error);
            }
            let _ = app.emit("scan_completed", Completed { summary, automatic });
            metadata::commands::wake(&app);
        });
    }

    /// Starts a scan of one folder, or of every enabled folder.
    #[tauri::command]
    pub fn scan_library(
        app: AppHandle,
        scanner: State<Scanner>,
        folder_id: Option<String>,
    ) -> AppResult<()> {
        start(app, scanner.begin()?, vec![folder_id], false);
        Ok(())
    }

    /// Stops the running scan after its current batch. What it saved stays.
    #[tauri::command]
    pub fn cancel_scan(scanner: State<Scanner>) {
        scanner
            .ctx
            .cancel
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// Returns the folders whose drive came back.
    #[tauri::command]
    pub async fn refresh_availability(scanner: State<'_, Scanner>) -> AppResult<Vec<String>> {
        Ok(super::refresh_availability(&scanner.ctx).await?.0)
    }

    /// At start and when the window is active again: marks drives that left, and scans what the
    /// user wants scanned unasked.
    pub fn look_around(app: &AppHandle, starting: bool) {
        if app.try_state::<Scanner>().is_none() {
            return;
        }
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let scanner = app.state::<Scanner>();
            let due = match super::due_for_scan(&scanner.ctx, starting).await {
                Ok((due, changed)) => {
                    if changed {
                        let _ = app.emit("availability_changed", ());
                    }
                    due
                }
                Err(error) => return eprintln!("drive check failed: {error}"),
            };
            // ponytail: a scan already running is left alone; the next return catches up.
            if !due.is_empty()
                && let Ok(running) = scanner.begin()
            {
                let targets = due.into_iter().map(Some).collect();
                start(app.clone(), running, targets, true);
            }
        });
    }

    #[tauri::command]
    pub async fn list_problem_files(
        scanner: State<'_, Scanner>,
        folder_id: String,
    ) -> AppResult<Vec<super::ProblemFile>> {
        super::problem_files(&scanner.ctx.pool, &folder_id).await
    }

    #[tauri::command]
    pub async fn relink_media(
        scanner: State<'_, Scanner>,
        media_id: String,
        path: PathBuf,
    ) -> AppResult<()> {
        super::relink_media(&scanner.ctx, &media_id, &local_file(&path)?).await
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::{
        db::test_pool,
        error::AppError,
        library::{add_folder, exclude_folder, remove_folder, set_enabled},
        settings::{SCAN_ON_RETURN, SCAN_ON_START, set_setting},
        volume::{WindowsVolumes, local_dir, local_file},
    };

    pub(crate) struct Library {
        pub dir: tempfile::TempDir,
        pub ctx: ScanContext,
        pub folder_id: String,
        pub probed: Arc<Mutex<Vec<String>>>,
    }

    /// A library folder in a temp dir. The fake probe fails for names with "bad" in them.
    pub(crate) async fn library() -> Library {
        let pool = test_pool().await;
        let dir = tempfile::tempdir().unwrap();
        let root = local_dir(dir.path()).unwrap();
        let folder_id = add_folder(&pool, &WindowsVolumes, &root).await.unwrap();
        let probed = Arc::new(Mutex::new(Vec::new()));
        let log = probed.clone();
        let ctx = ScanContext {
            pool,
            volumes: Arc::new(WindowsVolumes),
            probe: Arc::new(move |path: PathBuf| {
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                log.lock().unwrap().push(name.clone());
                Box::pin(async move {
                    if name.contains("bad") {
                        return Err(AppError::Known {
                            code: "PROBE_FAILED",
                            message: "broken".into(),
                        });
                    }
                    Ok(ProbeInfo {
                        container: Some("mkv".into()),
                        duration_sec: Some(7200),
                        width: Some(1920),
                        height: Some(1080),
                        video_codec: Some("h264".into()),
                        audio_codec: Some("aac".into()),
                    })
                })
            }),
            paused: Arc::default(),
            cancel: Arc::default(),
            on_progress: Arc::new(|_| {}),
        };
        Library {
            dir,
            ctx,
            folder_id,
            probed,
        }
    }

    impl Library {
        /// Writes a file whose content is its own path, so every file has its own fingerprint.
        pub fn write(&self, rel: &str) {
            let path = self.dir.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, rel).unwrap();
        }

        pub async fn scan(&self) -> ScanSummary {
            scan_folder(&self.ctx, &self.folder_id).await.unwrap()
        }

        /// (rel_path, status, film title) of every file, sorted.
        async fn files(&self) -> Vec<(String, String, String)> {
            sqlx::query_as(
                "SELECT f.rel_path, f.status, m.title FROM media_file f JOIN movie m ON m.id = f.movie_id
                 ORDER BY f.rel_path",
            )
            .fetch_all(&self.ctx.pool)
            .await
            .unwrap()
        }

        async fn count(&self, table: &str) -> i64 {
            let sql = match table {
                "movie" => "SELECT count(*) FROM movie",
                _ => "SELECT count(*) FROM media_file",
            };
            sqlx::query_scalar(sql)
                .fetch_one(&self.ctx.pool)
                .await
                .unwrap()
        }
    }

    fn row(rel: &str, status: &str, title: &str) -> (String, String, String) {
        (rel.into(), status.into(), title.into())
    }

    #[tokio::test]
    async fn finds_videos_in_subfolders_and_ignores_other_files() {
        let lib = library().await;
        for rel in [
            "Dune (2021).mkv",
            "SciFi\\Alien (1979).MP4",
            "SciFi\\Old\\Heat.1995.avi",
        ] {
            lib.write(rel);
        }
        for rel in [
            "poster.jpg",
            "Dune (2021).srt",
            "notes.mkv.txt",
            "Part.mkv.part",
        ] {
            lib.write(rel);
        }
        let summary = lib.scan().await;
        assert_eq!(summary.added, 3);
        assert_eq!(
            lib.files().await,
            [
                row("Dune (2021).mkv", "available", "Dune"),
                row("SciFi\\Alien (1979).MP4", "available", "Alien"),
                row("SciFi\\Old\\Heat.1995.avi", "available", "Heat"),
            ]
        );
    }

    #[tokio::test]
    async fn skips_excluded_folders() {
        let lib = library().await;
        lib.write("Dune (2021).mkv");
        lib.write("Extras\\Making of (2021).mkv");
        let extras = lib.dir.path().join("Extras");
        exclude_folder(
            &lib.ctx.pool,
            &WindowsVolumes,
            &lib.folder_id,
            &local_dir(&extras).unwrap(),
        )
        .await
        .unwrap();
        lib.scan().await;
        assert_eq!(
            lib.files().await,
            [row("Dune (2021).mkv", "available", "Dune")]
        );
    }

    #[tokio::test]
    async fn skips_hidden_system_folders() {
        let lib = library().await;
        lib.write("$RECYCLE.BIN\\Deleted (2020).mkv");
        let status = std::process::Command::new("attrib")
            .args(["+h", "+s"])
            .arg(lib.dir.path().join("$RECYCLE.BIN"))
            .status()
            .unwrap();
        assert!(status.success());
        lib.scan().await;
        assert!(lib.files().await.is_empty());
    }

    #[tokio::test]
    async fn rescan_creates_no_duplicates() {
        let lib = library().await;
        lib.write("Dune (2021).mkv");
        lib.write("Alien (1979).mkv");
        lib.scan().await;
        let again = lib.scan().await;
        assert_eq!((again.added, again.unchanged), (0, 2));
        assert_eq!(
            (lib.count("movie").await, lib.count("media_file").await),
            (2, 2)
        );
    }

    #[tokio::test]
    async fn film_named_like_a_series_is_a_film_of_its_own() {
        let lib = library().await;
        lib.write("Fargo (2014) 720p.mkv");
        lib.scan().await;
        sqlx::query("UPDATE movie SET kind = 'series'")
            .execute(&lib.ctx.pool)
            .await
            .unwrap();
        lib.write("Fargo (2014) 1080p.mkv");
        lib.scan().await;
        assert_eq!(lib.count("movie").await, 2);
    }

    #[tokio::test]
    async fn unchanged_file_is_not_probed_again() {
        let lib = library().await;
        lib.write("Dune (2021).mkv");
        lib.scan().await;
        lib.scan().await;
        assert_eq!(*lib.probed.lock().unwrap(), ["Dune (2021).mkv"]);
    }

    #[tokio::test]
    async fn changed_file_is_probed_again() {
        let lib = library().await;
        lib.write("Dune (2021).mkv");
        lib.scan().await;
        std::fs::write(
            lib.dir.path().join("Dune (2021).mkv"),
            "a longer, re-encoded file",
        )
        .unwrap();
        let summary = lib.scan().await;
        assert_eq!(summary.updated, 1);
        assert_eq!(lib.probed.lock().unwrap().len(), 2);
        assert_eq!(lib.count("movie").await, 1);
    }

    #[tokio::test]
    async fn same_title_and_year_share_one_movie() {
        let lib = library().await;
        lib.write("Dune.2021.1080p.mkv");
        lib.write("4K\\Dune (2021).mkv");
        lib.scan().await;
        assert_eq!(
            (lib.count("movie").await, lib.count("media_file").await),
            (1, 2)
        );
    }

    #[tokio::test]
    async fn same_title_without_year_stays_separate() {
        let lib = library().await;
        lib.write("Dune.mkv");
        lib.write("Copy\\Dune.mkv");
        lib.write("Dune (1984).mkv");
        lib.scan().await;
        assert_eq!(lib.count("movie").await, 3);
    }

    #[tokio::test]
    async fn year_can_come_from_the_folder_name() {
        let lib = library().await;
        lib.write("Dune (2021)\\movie.mkv");
        lib.write("Dune (2021)\\Dune.mkv");
        lib.scan().await;
        let years: Vec<(String, Option<i64>)> =
            sqlx::query_as("SELECT title, release_year FROM movie ORDER BY title")
                .fetch_all(&lib.ctx.pool)
                .await
                .unwrap();
        // "movie" is no title, so the folder names the film. Both files are one film.
        assert_eq!(years, [("Dune".to_string(), Some(2021))]);
    }

    /// Every file as `Title (year) S1 E2 < rel_path`, sorted by path. A film shows as `film Title`.
    pub(crate) async fn placed(lib: &Library) -> Vec<String> {
        sqlx::query_scalar(
            "SELECT iif(m.kind = 'movie', 'film ', '') || m.title || coalesce(' (' || m.release_year || ')', '')
                || coalesce(' S' || f.season, '') || coalesce(' E' || f.episode, '')
                || coalesce('-' || f.episode_end, '') || ' < ' || f.rel_path
             FROM media_file f JOIN movie m ON m.id = f.movie_id ORDER BY f.rel_path",
        )
        .fetch_all(&lib.ctx.pool)
        .await
        .unwrap()
    }

    pub(crate) async fn change(lib: &Library, sql: &'static str) {
        sqlx::raw_sql(sql).execute(&lib.ctx.pool).await.unwrap();
    }

    #[tokio::test]
    async fn batch_becomes_one_series() {
        let lib = library().await;
        for n in 1..=3 {
            lib.write(&format!("Naruto\\Naruto - 0{n}.mkv"));
        }
        lib.write("Naruto\\Naruto - NCOP1.mkv");
        lib.write("Naruto\\Naruto S01E04-E05.mkv");
        lib.scan().await;
        assert_eq!(lib.count("movie").await, 1);
        assert_eq!(
            placed(&lib).await,
            [
                "Naruto S1 E1 < Naruto\\Naruto - 01.mkv",
                "Naruto S1 E2 < Naruto\\Naruto - 02.mkv",
                "Naruto S1 E3 < Naruto\\Naruto - 03.mkv",
                "Naruto < Naruto\\Naruto - NCOP1.mkv",
                "Naruto S1 E4-5 < Naruto\\Naruto S01E04-E05.mkv",
            ]
        );
        let found: i64 =
            sqlx::query_scalar("SELECT count(*) FROM movie_fts WHERE movie_fts MATCH 'naruto'")
                .fetch_one(&lib.ctx.pool)
                .await
                .unwrap();
        assert_eq!(found, 1);
    }

    #[tokio::test]
    async fn seasons_in_subfolders_share_one_series() {
        let lib = library().await;
        for season in 1..=2 {
            for n in 1..=3 {
                lib.write(&format!("Judul (2019)\\Season {season}\\0{n}.mkv"));
            }
        }
        lib.scan().await;
        assert_eq!(lib.count("movie").await, 1);
        let files = placed(&lib).await;
        assert_eq!(files.len(), 6);
        assert!(files[0].starts_with("Judul (2019) S1 E1 "), "{files:?}");
        assert!(files[5].starts_with("Judul (2019) S2 E3 "), "{files:?}");
    }

    #[tokio::test]
    async fn series_with_and_without_year_are_one() {
        let lib = library().await;
        lib.write("a\\Judul S01E01.mkv");
        lib.write("b\\Judul (2019) S01E02.mkv");
        lib.write("c\\judul S01E03.mkv");
        lib.scan().await;
        assert_eq!(lib.count("movie").await, 1);
        assert!(placed(&lib).await[0].starts_with("Judul (2019) S1 E1 "));
    }

    #[tokio::test]
    async fn two_series_of_different_years_stay_apart() {
        let lib = library().await;
        lib.write("a\\Judul S01E01.mkv");
        lib.write("b\\Judul (2003) S01E02.mkv");
        lib.write("c\\Judul (2019) S01E01.mkv");
        lib.scan().await;
        // The first one took the year of the second, so the third is another series.
        assert_eq!(lib.count("movie").await, 2);
    }

    #[tokio::test]
    async fn film_in_the_same_folder_stays_a_film() {
        let lib = library().await;
        lib.write("Judul S01E01.mkv");
        lib.write("Judul (2019).mkv");
        lib.scan().await;
        assert_eq!(
            placed(&lib).await,
            [
                "film Judul (2019) < Judul (2019).mkv",
                "Judul S1 E1 < Judul S01E01.mkv"
            ]
        );
    }

    #[tokio::test]
    async fn new_episode_finds_a_series_that_was_renamed() {
        let lib = library().await;
        lib.write("[Grup] Kimetsu - 01.mkv");
        lib.scan().await;
        change(&lib, "UPDATE movie SET title = 'Demon Slayer', original_title = '鬼滅の刃', release_year = 2019").await;
        lib.write("[Grup] Kimetsu - 02.mkv");
        lib.scan().await;
        assert_eq!(lib.count("movie").await, 1);
    }

    /// Scans three episodes, then puts them back to three films, as a version without series had them.
    async fn old_library() -> Library {
        let lib = library().await;
        for n in 1..=3 {
            lib.write(&format!("Judul - 0{n}.mkv"));
        }
        lib.scan().await;
        change(
            &lib,
            "INSERT INTO movie (id, title, created_at, updated_at)
             SELECT 'film ' || episode, 'Judul - 0' || episode, '2026-01-0' || episode || 'T00:00:00Z', '2026' FROM media_file;
             UPDATE media_file SET movie_id = 'film ' || episode;
             UPDATE media_file SET season = NULL, episode = NULL;
             DELETE FROM movie_fts;
             DELETE FROM movie WHERE kind = 'series'",
        )
        .await;
        lib
    }

    const ONE_SERIES: [&str; 3] = [
        "Judul S1 E1 < Judul - 01.mkv",
        "Judul S1 E2 < Judul - 02.mkv",
        "Judul S1 E3 < Judul - 03.mkv",
    ];

    #[tokio::test]
    async fn old_episode_films_move_into_a_series() {
        let lib = old_library().await;
        add_progress(&lib, "Judul - 02.mkv", 600).await;
        change(
            &lib,
            "UPDATE movie SET favorited_at = '2026-02-01' WHERE id = 'film 2'",
        )
        .await;
        lib.scan().await;
        assert_eq!(placed(&lib).await, ONE_SERIES);
        assert_eq!(
            progress_of(&lib.ctx.pool, "Judul - 02.mkv").await,
            Some(600)
        );
        let series: Vec<(Option<String>, String)> =
            sqlx::query_as("SELECT favorited_at, created_at FROM movie")
                .fetch_all(&lib.ctx.pool)
                .await
                .unwrap();
        let expected = (Some("2026-02-01".into()), "2026-01-01T00:00:00Z".into());
        assert_eq!(series, [expected]);
        lib.scan().await;
        assert_eq!(placed(&lib).await, ONE_SERIES, "nothing left to do");
    }

    #[tokio::test]
    async fn third_weekly_episode_pulls_in_the_first_two() {
        let lib = library().await;
        lib.write("Judul - 01.mkv");
        lib.write("Judul - 02.mkv");
        lib.scan().await;
        assert_eq!(placed(&lib).await[0], "film Judul - 01 < Judul - 01.mkv");
        lib.write("Judul - 03.mkv");
        lib.scan().await;
        assert_eq!(placed(&lib).await, ONE_SERIES);
        assert_eq!(lib.count("movie").await, 1);
    }

    #[tokio::test]
    async fn matched_or_edited_film_is_left_alone() {
        for sql in [
            "UPDATE movie SET match_state = 'matched' WHERE id = 'film 1'",
            "UPDATE movie SET match_state = 'manual' WHERE id = 'film 1'",
            "UPDATE movie SET locked_fields_json = '[\"rating\"]' WHERE id = 'film 1'",
            "UPDATE media_file SET placement_locked = 1 WHERE movie_id = 'film 1'",
        ] {
            let lib = old_library().await;
            change(&lib, sql).await;
            lib.scan().await;
            let files = placed(&lib).await;
            assert_eq!(files[0], "film Judul - 01 < Judul - 01.mkv", "{sql}");
            assert_eq!(files[1..], ONE_SERIES[1..], "{sql}");
        }
    }

    #[tokio::test]
    async fn film_that_merged_all_episodes_of_a_year_is_split_into_episodes() {
        let lib = library().await;
        for n in 1..=3 {
            lib.write(&format!("Judul.2019.S01E0{n}.mkv"));
        }
        lib.scan().await;
        change(
            &lib,
            "UPDATE movie SET kind = 'movie'; UPDATE media_file SET season = NULL, episode = NULL",
        )
        .await;
        lib.scan().await;
        assert_eq!(lib.count("movie").await, 1);
        assert!(placed(&lib).await[2].starts_with("Judul (2019) S1 E3 "));
    }

    #[tokio::test]
    async fn film_with_another_file_stays() {
        let lib = old_library().await;
        lib.write("Lain.mkv");
        lib.scan().await;
        change(
            &lib,
            "UPDATE movie SET kind = 'movie', favorited_at = '2026-02-01' WHERE kind = 'series';
             UPDATE media_file SET movie_id = (SELECT id FROM movie WHERE favorited_at IS NOT NULL);",
        )
        .await;
        lib.scan().await;
        let kinds: Vec<(String, bool)> =
            sqlx::query_as("SELECT kind, favorited_at IS NOT NULL FROM movie WHERE id IN (SELECT movie_id FROM media_file) ORDER BY kind")
                .fetch_all(&lib.ctx.pool)
                .await
                .unwrap();
        assert_eq!(kinds, [("movie".into(), true), ("series".into(), false)]);
    }

    #[tokio::test]
    async fn hidden_films_make_a_hidden_series() {
        for (sql, hidden) in [
            ("UPDATE movie SET hidden_at = '2026'", true),
            (
                "UPDATE movie SET hidden_at = '2026' WHERE id = 'film 1'",
                false,
            ),
        ] {
            let lib = old_library().await;
            change(&lib, sql).await;
            lib.scan().await;
            let found: Vec<bool> = sqlx::query_scalar("SELECT hidden_at IS NOT NULL FROM movie")
                .fetch_all(&lib.ctx.pool)
                .await
                .unwrap();
            assert_eq!(found, [hidden], "{sql}");
        }
    }

    /// Renames the one file of a new library and scans again. `sql` runs in between.
    async fn renamed(from: &str, sql: &'static str, to: &str) -> String {
        let lib = library().await;
        lib.write(from);
        lib.scan().await;
        add_progress(&lib, from, 600).await;
        change(&lib, sql).await;
        let to = lib.dir.path().join(to);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::rename(lib.dir.path().join(from), &to).unwrap();
        assert_eq!(lib.scan().await.moved, 1);
        let rel = to.strip_prefix(lib.dir.path()).unwrap().to_str().unwrap();
        assert_eq!(progress_of(&lib.ctx.pool, rel).await, Some(600));
        let file = placed(&lib).await.remove(0);
        file.split(" < ").next().unwrap().to_owned()
    }

    #[tokio::test]
    async fn renamed_episode_gets_its_new_number() {
        for (from, to, expected) in [
            ("Judul S01E01.mkv", "Judul S02E03-E04.mkv", "Judul S2 E3-4"),
            ("Judul S02E03-E04.mkv", "Judul S02E03.mkv", "Judul S2 E3"),
            // The new name says less. What it does not say stays.
            ("Judul S02E03.mkv", "Judul - 05.mkv", "Judul S2 E5"),
            ("Judul S02E03.mkv", "Judul.mkv", "Judul S2 E3"),
            ("Judul S02E03.mkv", "Judul - NCOP1.mkv", "Judul"),
        ] {
            assert_eq!(renamed(from, "", to).await, expected, "{to}");
        }
    }

    #[tokio::test]
    async fn moved_episode_keeps_its_progress() {
        // Numbered by hand or by TMDB. The place of a file does not change that.
        let sql = "UPDATE media_file SET season = 2, episode = 1";
        for to in [
            "Baru\\[Grup] Judul - 25.mkv",
            "[Lain] Judul - 25 [1080p].mkv",
        ] {
            assert_eq!(
                renamed("[Grup] Judul - 25.mkv", sql, to).await,
                "Judul S2 E1",
                "{to}"
            );
        }
        let to = "Judul\\Season 3\\[Grup] Judul - 25.mkv";
        assert_eq!(
            renamed("[Grup] Judul - 25.mkv", "", to).await,
            "Judul S3 E25"
        );
    }

    /// Scans, tells whether TMDB will be asked, and acts as if it answered.
    async fn asks_again(lib: &Library) -> bool {
        lib.scan().await;
        let queued: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM movie WHERE match_state = 'pending')")
                .fetch_one(&lib.ctx.pool)
                .await
                .unwrap();
        change(lib, "UPDATE movie SET match_state = 'matched'").await;
        queued
    }

    #[tokio::test]
    async fn new_episode_queues_the_series_once() {
        let lib = library().await;
        lib.write("Judul S01E01.mkv");
        assert!(asks_again(&lib).await);
        change(
            &lib,
            "INSERT INTO episode (movie_id, season, number) SELECT movie.id, 1, n.value FROM movie, json_each('[1, 2, 3]') n",
        )
        .await;
        assert!(!asks_again(&lib).await);
        // TMDB told about this one already.
        lib.write("Judul S01E02.mkv");
        assert!(!asks_again(&lib).await);
        // It does not have this one, and is not asked on every scan.
        lib.write("Judul S01E09.mkv");
        assert!(asks_again(&lib).await);
        assert!(!asks_again(&lib).await);
    }

    #[tokio::test]
    async fn renumbered_episode_queues_the_series() {
        let lib = library().await;
        lib.write("Judul S01E01.mkv");
        assert!(asks_again(&lib).await);
        change(
            &lib,
            "INSERT INTO episode (movie_id, season, number) SELECT id, 1, 1 FROM movie",
        )
        .await;
        let path = |name: &str| lib.dir.path().join(name);
        std::fs::rename(path("Judul S01E01.mkv"), path("Judul S02E01.mkv")).unwrap();
        assert!(asks_again(&lib).await);
    }

    #[tokio::test]
    async fn film_that_becomes_an_episode_queues_the_series() {
        let lib = library().await;
        lib.write("Judul S01E01.mkv");
        assert!(asks_again(&lib).await);
        change(
            &lib,
            "INSERT INTO episode (movie_id, season, number) SELECT id, 1, 1 FROM movie;
             INSERT INTO movie (id, title, created_at, updated_at) VALUES ('old', 'Judul S01E02', '', '')",
        )
        .await;
        lib.write("Judul S01E02.mkv");
        lib.scan().await;
        change(
            &lib,
            "UPDATE movie SET match_state = 'matched' WHERE kind = 'series';
             UPDATE media_file SET movie_id = 'old', season = NULL, episode = NULL WHERE file_name LIKE '%E02%'",
        )
        .await;
        assert!(asks_again(&lib).await);
        assert_eq!(lib.count("movie").await, 1);
    }

    #[tokio::test]
    async fn renamed_locked_episode_keeps_its_number() {
        let sql = "UPDATE media_file SET placement_locked = 1";
        assert_eq!(
            renamed("Judul S01E01.mkv", sql, "Judul S02E03.mkv").await,
            "Judul S1 E1"
        );
    }

    #[tokio::test]
    async fn renamed_film_gets_no_number() {
        let sql = "UPDATE movie SET match_state = 'matched'";
        assert_eq!(
            renamed("Judul.mkv", sql, "Judul S01E01.mkv").await,
            "film Judul"
        );
    }

    #[tokio::test]
    async fn new_movie_gets_details_from_the_probe() {
        let lib = library().await;
        lib.write("Dune (2021).mkv");
        lib.scan().await;
        let (runtime, state): (Option<i64>, String) =
            sqlx::query_as("SELECT runtime, match_state FROM movie")
                .fetch_one(&lib.ctx.pool)
                .await
                .unwrap();
        assert_eq!((runtime, state.as_str()), (Some(120), "pending"));
        let (width, fingerprint): (Option<i64>, Option<String>) =
            sqlx::query_as("SELECT width, fingerprint FROM media_file")
                .fetch_one(&lib.ctx.pool)
                .await
                .unwrap();
        assert_eq!(width, Some(1920));
        assert_eq!(fingerprint.map(|f| f.len()), Some(64));
    }

    #[tokio::test]
    async fn new_movie_is_searchable() {
        let lib = library().await;
        lib.write("Amélie (2001).mkv");
        lib.scan().await;
        let hits: i64 =
            sqlx::query_scalar("SELECT count(*) FROM movie_fts WHERE movie_fts MATCH 'amelie'")
                .fetch_one(&lib.ctx.pool)
                .await
                .unwrap();
        assert_eq!(hits, 1);
    }

    #[tokio::test]
    async fn source_files_are_untouched() {
        let lib = library().await;
        lib.write("Dune (2021).mkv");
        lib.write("bad (2020).mkv");
        let snapshot = |lib: &Library| {
            let mut files: Vec<_> = walkdir::WalkDir::new(lib.dir.path())
                .into_iter()
                .map(|e| {
                    let e = e.unwrap();
                    let meta = e.metadata().unwrap();
                    let content = if meta.is_file() {
                        std::fs::read(e.path()).unwrap()
                    } else {
                        vec![]
                    };
                    (
                        e.path().to_owned(),
                        meta.len(),
                        meta.modified().unwrap(),
                        content,
                    )
                })
                .collect();
            files.sort();
            files
        };
        let before = snapshot(&lib);
        lib.scan().await;
        lib.scan().await;
        assert_eq!(snapshot(&lib), before);
    }

    #[tokio::test]
    async fn reindex_covers_genres_directors_and_cast() {
        let pool = test_pool().await;
        for sql in [
            r#"INSERT INTO movie (id, title, release_year, directors_json, cast_json, created_at, updated_at)
               VALUES ('m', 'Dune', 2021, '["Denis Villeneuve"]', '[{"name": "Zendaya"}]', '', '')"#,
            "INSERT INTO genre (id, name) VALUES ('g', 'Science Fiction')",
            "INSERT INTO movie_genre (movie_id, genre_id) VALUES ('m', 'g')",
        ] {
            sqlx::query(sql).execute(&pool).await.unwrap();
        }
        let mut conn = pool.acquire().await.unwrap();
        reindex_movie(&mut conn, "m").await.unwrap();
        reindex_movie(&mut conn, "m").await.unwrap();
        for word in ["dune", "2021", "science", "villeneuve", "zendaya"] {
            let hits: Vec<String> =
                sqlx::query_scalar("SELECT movie_id FROM movie_fts WHERE movie_fts MATCH ?")
                    .bind(word)
                    .fetch_all(&mut *conn)
                    .await
                    .unwrap();
            assert_eq!(hits, ["m"], "{word}");
        }
    }

    async fn add_progress(lib: &Library, rel: &str, seconds: i64) {
        sqlx::query(
            "INSERT INTO watch_progress (media_file_id, position_sec, last_watched_at)
             SELECT id, ?, '2026-01-01T00:00:00Z' FROM media_file WHERE rel_path = ?",
        )
        .bind(seconds)
        .bind(rel)
        .execute(&lib.ctx.pool)
        .await
        .unwrap();
    }

    async fn progress_of(pool: &SqlitePool, rel: &str) -> Option<i64> {
        sqlx::query_scalar(
            "SELECT p.position_sec FROM watch_progress p JOIN media_file f ON f.id = p.media_file_id
             WHERE f.rel_path = ?",
        )
        .bind(rel)
        .fetch_optional(pool)
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn moved_file_keeps_id_and_progress() {
        let lib = library().await;
        lib.write("Dune (2021).mkv");
        lib.scan().await;
        add_progress(&lib, "Dune (2021).mkv", 600).await;
        std::fs::create_dir(lib.dir.path().join("SciFi")).unwrap();
        std::fs::rename(
            lib.dir.path().join("Dune (2021).mkv"),
            lib.dir.path().join("SciFi\\Dune 2021.mkv"),
        )
        .unwrap();

        let summary = lib.scan().await;

        assert_eq!((summary.moved, summary.added, summary.missing), (1, 0, 0));
        assert_eq!(
            lib.files().await,
            [row("SciFi\\Dune 2021.mkv", "available", "Dune")]
        );
        assert_eq!(
            progress_of(&lib.ctx.pool, "SciFi\\Dune 2021.mkv").await,
            Some(600)
        );
        assert_eq!(
            *lib.probed.lock().unwrap(),
            ["Dune (2021).mkv"],
            "a move needs no probe"
        );
    }

    #[tokio::test]
    async fn copy_of_a_file_is_a_second_file() {
        let lib = library().await;
        lib.write("Dune (2021).mkv");
        lib.scan().await;
        std::fs::copy(
            lib.dir.path().join("Dune (2021).mkv"),
            lib.dir.path().join("Copy.mkv"),
        )
        .unwrap();
        let summary = lib.scan().await;
        assert_eq!((summary.moved, summary.added), (0, 1));
    }

    #[tokio::test]
    async fn file_from_removed_folder_keeps_id_and_progress() {
        let lib = library().await;
        lib.write("SciFi\\Dune (2021).mkv");
        lib.scan().await;
        add_progress(&lib, "SciFi\\Dune (2021).mkv", 600).await;
        remove_folder(&lib.ctx.pool, &lib.folder_id).await.unwrap();
        let sub = local_dir(&lib.dir.path().join("SciFi")).unwrap();
        let sub_id = add_folder(&lib.ctx.pool, &WindowsVolumes, &sub)
            .await
            .unwrap();

        let summary = scan_folder(&lib.ctx, &sub_id).await.unwrap();

        assert_eq!((summary.moved, summary.added), (1, 0));
        assert_eq!(
            progress_of(&lib.ctx.pool, "Dune (2021).mkv").await,
            Some(600)
        );
        assert_eq!(lib.count("media_file").await, 1);
    }

    #[tokio::test]
    async fn deleted_file_becomes_missing_and_movie_stays() {
        let lib = library().await;
        lib.write("Dune (2021).mkv");
        lib.write("Alien (1979).mkv");
        lib.scan().await;
        add_progress(&lib, "Dune (2021).mkv", 600).await;
        std::fs::remove_file(lib.dir.path().join("Dune (2021).mkv")).unwrap();

        let summary = lib.scan().await;
        assert_eq!(summary.missing, 1);
        assert_eq!(
            lib.files().await,
            [
                row("Alien (1979).mkv", "available", "Alien"),
                row("Dune (2021).mkv", "missing", "Dune")
            ]
        );
        assert_eq!(
            progress_of(&lib.ctx.pool, "Dune (2021).mkv").await,
            Some(600)
        );
        assert_eq!(lib.scan().await.missing, 0, "counted once");

        lib.write("Dune (2021).mkv");
        lib.scan().await;
        assert_eq!(
            lib.files().await[1],
            row("Dune (2021).mkv", "available", "Dune")
        );
    }

    #[tokio::test]
    async fn deleted_library_folder_marks_its_files_missing() {
        let lib = library().await;
        let sub = lib.dir.path().join("Films");
        lib.write("Films\\Dune (2021).mkv");
        let sub_id = add_folder(&lib.ctx.pool, &WindowsVolumes, &local_dir(&sub).unwrap()).await;
        // The temp dir itself is already a library folder, so use it directly.
        assert!(sub_id.is_err());
        lib.scan().await;
        std::fs::remove_dir_all(lib.dir.path()).unwrap();
        let error = scan_folder(&lib.ctx, &lib.folder_id).await.unwrap_err();
        assert_eq!(error.code(), "FOLDER_MISSING");
        assert_eq!(lib.files().await[0].1, "missing");
    }

    /// The temp dir's real drive, which can be unplugged.
    struct Unpluggable(AtomicBool);

    impl Volumes for Unpluggable {
        fn id_of(&self, path: &Path) -> AppResult<String> {
            WindowsVolumes.id_of(path)
        }
        fn root_of(&self, volume_id: &str) -> Option<PathBuf> {
            if self.0.load(Ordering::Relaxed) {
                WindowsVolumes.root_of(volume_id)
            } else {
                None
            }
        }
    }

    #[tokio::test]
    async fn absent_drive_marks_files_offline() {
        let mut lib = library().await;
        lib.write("Dune (2021).mkv");
        lib.scan().await;
        lib.ctx.volumes = Arc::new(Unpluggable(AtomicBool::new(false)));
        let error = scan_folder(&lib.ctx, &lib.folder_id).await.unwrap_err();
        assert_eq!(error.code(), "DRIVE_OFFLINE");
        assert_eq!(lib.files().await[0].1, "offline");
    }

    #[tokio::test]
    async fn drive_removed_mid_scan_marks_offline_not_missing() {
        let mut lib = library().await;
        lib.write("Dune (2021).mkv");
        lib.write("Alien (1979).mkv");
        lib.scan().await;
        // Gone from the walk, as files are when the drive goes.
        std::fs::remove_file(lib.dir.path().join("Alien (1979).mkv")).unwrap();
        lib.write("Heat (1995).mkv");
        let drive = Arc::new(Unpluggable(AtomicBool::new(true)));
        lib.ctx.volumes = drive.clone();
        let probe = lib.ctx.probe.clone();
        lib.ctx.probe = Arc::new(move |path| {
            drive.0.store(false, Ordering::Relaxed);
            probe(path)
        });

        let error = scan_folder(&lib.ctx, &lib.folder_id).await.unwrap_err();

        assert_eq!(error.code(), "DRIVE_OFFLINE");
        let statuses: Vec<String> = lib.files().await.into_iter().map(|f| f.1).collect();
        assert!(statuses.iter().all(|s| s == "offline"), "{statuses:?}");
    }

    #[tokio::test]
    async fn drive_removed_mid_scan_does_not_brand_files_as_broken() {
        let mut lib = library().await;
        for n in 0..BATCH * 2 {
            lib.write(&format!("Film {n} (2001).mkv"));
        }
        let drive = Arc::new(Unpluggable(AtomicBool::new(true)));
        lib.ctx.volumes = drive.clone();
        let probe = lib.ctx.probe.clone();
        let probed = lib.probed.clone();
        let unplugged = drive.clone();
        lib.ctx.probe = Arc::new(move |_| {
            let unplugged = unplugged.clone();
            // Reading fails at once. Windows drops the drive letter a little later.
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(300));
                unplugged.0.store(false, Ordering::Relaxed);
            });
            probed.lock().unwrap().push(String::new());
            // What FFprobe says about a file it can no longer reach.
            Box::pin(async { Err(known("PROBE_FAILED", "No such file".into())) })
        });

        let error = scan_folder(&lib.ctx, &lib.folder_id).await.unwrap_err();
        assert_eq!(error.code(), "DRIVE_OFFLINE");
        assert_eq!(lib.probed.lock().unwrap().len(), BATCH, "stops right away");

        drive.0.store(true, Ordering::Relaxed);
        lib.ctx.probe = probe;
        lib.scan().await;
        let problems = problem_files(&lib.ctx.pool, &lib.folder_id).await.unwrap();
        assert_eq!(problems, []);
        assert_eq!(lib.count("media_file").await, BATCH as i64 * 2);
    }

    #[tokio::test]
    async fn unreadable_subfolder_leaves_status_unchanged() {
        let lib = library().await;
        lib.write("Locked\\Dune (2021).mkv");
        lib.write("Alien (1979).mkv");
        lib.scan().await;
        let locked = lib.dir.path().join("Locked");
        let icacls = |args: &[&str]| {
            let status = std::process::Command::new("icacls")
                .arg(&locked)
                .args(args)
                .output()
                .unwrap()
                .status;
            assert!(status.success());
        };
        // Everyone may not list this folder.
        icacls(&["/deny", "*S-1-1-0:(RD)"]);
        let summary = lib.scan().await;
        icacls(&["/remove:d", "*S-1-1-0"]);

        assert_eq!(summary.missing, 0);
        assert_eq!(
            lib.files().await[1],
            row("Locked\\Dune (2021).mkv", "available", "Dune")
        );
    }

    #[tokio::test]
    async fn one_bad_file_does_not_stop_scan() {
        let lib = library().await;
        lib.write("bad (2020).mkv");
        lib.write("Dune (2021).mkv");
        let summary = lib.scan().await;

        assert_eq!(summary.added, 2);
        assert_eq!(summary.errors.len(), 1);
        assert_eq!(summary.errors[0].code, "PROBE_FAILED");
        let probe_error: Option<String> = sqlx::query_scalar(
            "SELECT probe_error FROM media_file WHERE rel_path = 'bad (2020).mkv'",
        )
        .fetch_one(&lib.ctx.pool)
        .await
        .unwrap();
        assert_eq!(probe_error.as_deref(), Some("broken"));
    }

    #[tokio::test]
    async fn interrupted_scan_resumes() {
        let mut lib = library().await;
        lib.write("Old (2000).mkv");
        lib.scan().await;
        std::fs::remove_file(lib.dir.path().join("Old (2000).mkv")).unwrap();
        for n in 0..BATCH + 10 {
            lib.write(&format!("Film {n} (2001).mkv"));
        }
        let cancel = lib.ctx.cancel.clone();
        let probe = lib.ctx.probe.clone();
        lib.ctx.probe = Arc::new(move |path| {
            cancel.store(true, Ordering::Relaxed);
            probe(path)
        });

        let error = scan_folder(&lib.ctx, &lib.folder_id).await.unwrap_err();
        assert_eq!(error.code(), "SCAN_CANCELLED");
        assert_eq!(
            lib.count("media_file").await,
            1 + BATCH as i64,
            "the first batch is kept"
        );
        let old = lib
            .files()
            .await
            .into_iter()
            .find(|f| f.0 == "Old (2000).mkv")
            .unwrap();
        assert_eq!(
            old.1, "available",
            "a stopped scan does not judge what it did not see"
        );

        lib.ctx.cancel.store(false, Ordering::Relaxed);
        let summary = lib.scan().await;
        assert_eq!(
            (summary.added, summary.unchanged, summary.missing),
            (10, BATCH as u32, 1)
        );
    }

    #[tokio::test]
    async fn scan_waits_while_a_film_plays() {
        let lib = library().await;
        lib.write("Dune (2021).mkv");
        lib.ctx.paused.store(true, Ordering::Relaxed);
        let ctx = lib.ctx.clone();
        let id = lib.folder_id.clone();
        let scan = tokio::spawn(async move { scan_folder(&ctx, &id).await });
        tokio::time::sleep(Duration::from_millis(600)).await;
        assert!(lib.probed.lock().unwrap().is_empty());
        lib.ctx.paused.store(false, Ordering::Relaxed);
        assert_eq!(scan.await.unwrap().unwrap().added, 1);
    }

    #[tokio::test]
    async fn disabled_folder_is_not_scanned() {
        let lib = library().await;
        lib.write("Dune (2021).mkv");
        set_enabled(&lib.ctx.pool, &lib.folder_id, false)
            .await
            .unwrap();
        let error = scan_folder(&lib.ctx, &lib.folder_id).await.unwrap_err();
        assert_eq!(error.code(), "FOLDER_DISABLED");
        assert!(scan_library(&lib.ctx, None).await.unwrap().is_empty());
        assert_eq!(lib.count("media_file").await, 0);
    }

    #[tokio::test]
    async fn library_scan_covers_every_enabled_folder() {
        let lib = library().await;
        lib.write("Dune (2021).mkv");
        let other = tempfile::tempdir().unwrap();
        std::fs::write(other.path().join("Alien (1979).mkv"), "alien").unwrap();
        let other_id = add_folder(
            &lib.ctx.pool,
            &WindowsVolumes,
            &local_dir(other.path()).unwrap(),
        )
        .await
        .unwrap();
        let mut results = scan_library(&lib.ctx, None).await.unwrap();
        results.sort_by(|a, b| a.0.cmp(&b.0));
        let mut expected = vec![lib.folder_id.clone(), other_id.clone()];
        expected.sort();
        assert_eq!(
            results.iter().map(|r| r.0.clone()).collect::<Vec<_>>(),
            expected
        );
        assert!(
            results
                .iter()
                .all(|r| r.1.as_ref().is_ok_and(|s| s.added == 1))
        );
        assert_eq!(
            scan_library(&lib.ctx, Some(&other_id)).await.unwrap().len(),
            1
        );
    }

    #[tokio::test]
    async fn drive_coming_back_is_reported() {
        let mut lib = library().await;
        lib.write("Dune (2021).mkv");
        lib.scan().await;
        let drive = Arc::new(Unpluggable(AtomicBool::new(false)));
        lib.ctx.volumes = drive.clone();
        assert!(refresh_availability(&lib.ctx).await.unwrap().0.is_empty());
        assert_eq!(lib.files().await[0].1, "offline");

        drive.0.store(true, Ordering::Relaxed);
        assert_eq!(
            refresh_availability(&lib.ctx).await.unwrap().0,
            [lib.folder_id.clone()]
        );
        lib.scan().await;
        assert_eq!(lib.files().await[0].1, "available");
        assert!(
            refresh_availability(&lib.ctx).await.unwrap().0.is_empty(),
            "nothing left to bring back"
        );
    }

    #[tokio::test]
    async fn a_look_around_tells_whether_any_file_changed() {
        let mut lib = library().await;
        set_setting(&lib.ctx.pool, SCAN_ON_RETURN, &false)
            .await
            .unwrap();
        lib.write("Dune (2021).mkv");
        lib.scan().await;
        let drive = Arc::new(Unpluggable(AtomicBool::new(true)));
        lib.ctx.volumes = drive.clone();
        let changed = async || due_for_scan(&lib.ctx, false).await.unwrap().1;
        assert!(!changed().await, "nothing happened");
        drive.0.store(false, Ordering::Relaxed);
        assert!(changed().await, "the drive left");
        assert!(!changed().await, "it is still away");
        drive.0.store(true, Ordering::Relaxed);
        assert!(changed().await, "it came back");
        assert!(!changed().await, "it is still here");
    }

    #[tokio::test]
    async fn settings_say_which_folders_are_scanned_unasked() {
        let mut lib = library().await;
        lib.write("Dune (2021).mkv");
        lib.scan().await;
        let folder = [lib.folder_id.clone()];
        let drive = Arc::new(Unpluggable(AtomicBool::new(true)));
        lib.ctx.volumes = drive.clone();
        let set = async |key, on: bool| set_setting(&lib.ctx.pool, key, &on).await.unwrap();
        assert_eq!(due_for_scan(&lib.ctx, true).await.unwrap().0, folder);
        assert!(due_for_scan(&lib.ctx, false).await.unwrap().0.is_empty());

        set(SCAN_ON_START, false).await;
        assert!(due_for_scan(&lib.ctx, true).await.unwrap().0.is_empty());

        // A start without the drive is no reason for an error message.
        set(SCAN_ON_START, true).await;
        drive.0.store(false, Ordering::Relaxed);
        assert!(due_for_scan(&lib.ctx, true).await.unwrap().0.is_empty());
        assert_eq!(lib.files().await[0].1, "offline");
        drive.0.store(true, Ordering::Relaxed);
        assert_eq!(due_for_scan(&lib.ctx, false).await.unwrap().0, folder);

        // Without a scan, the films are still marked as back.
        set(SCAN_ON_RETURN, false).await;
        assert!(due_for_scan(&lib.ctx, false).await.unwrap().0.is_empty());
        assert_eq!(lib.files().await[0].1, "available");
    }

    async fn media_id(lib: &Library) -> String {
        sqlx::query_scalar("SELECT id FROM media_file")
            .fetch_one(&lib.ctx.pool)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn relink_brings_back_a_missing_file() {
        let lib = library().await;
        lib.write("Dune (2021).mkv");
        lib.scan().await;
        add_progress(&lib, "Dune (2021).mkv", 600).await;
        std::fs::remove_file(lib.dir.path().join("Dune (2021).mkv")).unwrap();
        lib.scan().await;
        // Not the same bytes, so only the user can say it is the same film.
        lib.write("Re-encoded\\Dune.mkv");
        let new_path = local_file(&lib.dir.path().join("Re-encoded\\Dune.mkv")).unwrap();

        relink_media(&lib.ctx, &media_id(&lib).await, &new_path)
            .await
            .unwrap();

        assert_eq!(
            lib.files().await,
            [row("Re-encoded\\Dune.mkv", "available", "Dune")]
        );
        assert_eq!(
            progress_of(&lib.ctx.pool, "Re-encoded\\Dune.mkv").await,
            Some(600)
        );
        assert_eq!(lib.scan().await.added, 0, "the next scan knows the file");
    }

    #[tokio::test]
    async fn relink_outside_library_is_rejected() {
        let lib = library().await;
        lib.write("Dune (2021).mkv");
        lib.scan().await;
        let outside = tempfile::tempdir().unwrap();
        let file = outside.path().join("Dune.mkv");
        std::fs::write(&file, "dune").unwrap();
        let error = relink_media(&lib.ctx, &media_id(&lib).await, &local_file(&file).unwrap())
            .await
            .unwrap_err();
        assert_eq!(error.code(), "NOT_IN_LIBRARY");
    }

    #[tokio::test]
    async fn relink_needs_a_free_video_path() {
        let lib = library().await;
        lib.write("Dune (2021).mkv");
        lib.write("Alien (1979).mkv");
        lib.write("notes.txt");
        lib.scan().await;
        let dune: String =
            sqlx::query_scalar("SELECT id FROM media_file WHERE rel_path = 'Dune (2021).mkv'")
                .fetch_one(&lib.ctx.pool)
                .await
                .unwrap();
        for (rel, code) in [
            ("Alien (1979).mkv", "MEDIA_PATH_TAKEN"),
            ("notes.txt", "NOT_A_VIDEO"),
        ] {
            let path = local_file(&lib.dir.path().join(rel)).unwrap();
            assert_eq!(
                relink_media(&lib.ctx, &dune, &path)
                    .await
                    .unwrap_err()
                    .code(),
                code
            );
        }
        let path = local_file(&lib.dir.path().join("Dune (2021).mkv")).unwrap();
        let error = relink_media(&lib.ctx, "no-such-id", &path)
            .await
            .unwrap_err();
        assert_eq!(error.code(), "MEDIA_UNKNOWN");
    }

    #[tokio::test]
    async fn one_scan_at_a_time() {
        let lib = library().await;
        let scanner = Scanner::new(lib.ctx.clone());
        let first = scanner.begin().unwrap();
        assert_eq!(scanner.begin().err().unwrap().code(), "SCAN_RUNNING");
        drop(first);
        assert!(scanner.begin().is_ok());
    }

    #[tokio::test]
    async fn stop_asked_before_a_scan_does_not_stop_it() {
        let lib = library().await;
        let scanner = Scanner::new(lib.ctx.clone());
        lib.ctx.cancel.store(true, Ordering::Relaxed);
        let running = scanner.begin().unwrap();
        assert!(!lib.ctx.cancel.load(Ordering::Relaxed));
        lib.ctx.cancel.store(true, Ordering::Relaxed);
        drop(running);
        assert!(
            !lib.ctx.cancel.load(Ordering::Relaxed),
            "the next scan starts clean"
        );
    }

    #[tokio::test]
    async fn run_adds_up_results_and_lists_failed_folders() {
        let lib = library().await;
        lib.write("Dune (2021).mkv");
        let other = tempfile::tempdir().unwrap();
        std::fs::write(other.path().join("Alien (1979).mkv"), "alien").unwrap();
        let other_id = add_folder(
            &lib.ctx.pool,
            &WindowsVolumes,
            &local_dir(other.path()).unwrap(),
        )
        .await
        .unwrap();
        std::fs::write(other.path().join("Heat (1995).mkv"), "heat").unwrap();
        let third = tempfile::tempdir().unwrap();
        let gone_id = add_folder(
            &lib.ctx.pool,
            &WindowsVolumes,
            &local_dir(third.path()).unwrap(),
        )
        .await
        .unwrap();
        drop(third);

        let (summary, errors) = run(&lib.ctx, vec![None, Some("nope".into())]).await;

        assert_eq!(summary.added, 3);
        let codes: Vec<_> = errors
            .iter()
            .map(|e| (e.folder_id.clone(), e.code.as_str()))
            .collect();
        assert_eq!(
            codes,
            [
                (Some(gone_id), "FOLDER_MISSING"),
                (Some("nope".into()), "LIBRARY_FOLDER_UNKNOWN")
            ]
        );
        assert_ne!(other_id, lib.folder_id);
    }

    #[tokio::test]
    async fn problem_files_lists_missing_and_unreadable_files() {
        let lib = library().await;
        lib.write("Dune (2021).mkv");
        lib.write("bad (2020).mkv");
        lib.write("Alien (1979).mkv");
        lib.scan().await;
        std::fs::remove_file(lib.dir.path().join("Dune (2021).mkv")).unwrap();
        lib.scan().await;

        let files = problem_files(&lib.ctx.pool, &lib.folder_id).await.unwrap();

        let rows: Vec<_> = files
            .iter()
            .map(|f| {
                (
                    f.rel_path.as_str(),
                    f.status.as_str(),
                    f.probe_error.as_deref(),
                    f.movie_title.as_str(),
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("bad (2020).mkv", "available", Some("broken"), "bad"),
                ("Dune (2021).mkv", "missing", None, "Dune"),
            ]
        );
    }

    #[tokio::test]
    async fn progress_shows_the_total_before_the_first_probe() {
        let mut lib = library().await;
        lib.write("Dune (2021).mkv");
        lib.write("Alien (1979).mkv");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let (log, probed) = (seen.clone(), lib.probed.clone());
        lib.ctx.on_progress = Arc::new(move |p| {
            log.lock()
                .unwrap()
                .push((p.done, p.total, probed.lock().unwrap().len()));
        });
        lib.scan().await;
        assert_eq!(seen.lock().unwrap().first(), Some(&(0, 2, 0)));
    }
}
