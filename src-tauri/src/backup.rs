use std::path::{Path, PathBuf};

use chrono::{DateTime, NaiveDateTime, TimeDelta, Utc};
use serde::Serialize;
use sqlx::{ConnectOptions, Connection, SqlitePool, sqlite::SqliteConnectOptions};

use crate::{db, error::AppResult};

const NAME_FORMAT: &str = "reelvault-%Y%m%dT%H%M%SZ.db";
const KEEP: usize = 3;

/// Writes a backup when the newest one is a day old. Returns its path.
pub async fn backup_if_due(
    pool: &SqlitePool,
    dir: &Path,
    now: DateTime<Utc>,
) -> AppResult<Option<PathBuf>> {
    std::fs::create_dir_all(dir)?;
    // Backups dated in the future mean the clock was set back. They must not block new ones.
    let is_recent = |time: &DateTime<Utc>| *time <= now && now - *time < TimeDelta::days(1);
    if list(dir)?.iter().any(|(time, _)| is_recent(time)) {
        return Ok(None);
    }

    let path = write(pool, dir, &now.format(NAME_FORMAT).to_string()).await?;
    for (_, old) in list(dir)?.into_iter().skip(KEEP) {
        std::fs::remove_file(old)?;
    }
    Ok(Some(path))
}

async fn write(pool: &SqlitePool, dir: &Path, name: &str) -> AppResult<PathBuf> {
    std::fs::create_dir_all(dir)?;
    // Write under another name first, so a half-written file never counts as a backup.
    let tmp = dir.join("backup.tmp");
    if tmp.exists() {
        std::fs::remove_file(&tmp)?;
    }
    sqlx::query("VACUUM INTO ?")
        .bind(tmp.to_string_lossy())
        .execute(pool)
        .await?;
    let path = dir.join(name);
    std::fs::rename(&tmp, &path)?;
    Ok(path)
}

/// Opens a database of this or an older app version. An older one is copied before it changes,
/// because the older app cannot read it afterwards. Without that copy nothing changes.
async fn open_and_upgrade(db: &Path, backups: &Path) -> AppResult<SqlitePool> {
    let pool = db::connect(db).await?;
    if let Some(version) = db::pending_migration(&pool).await? {
        // Not named like the daily ones, so it is never thrown away for a newer one.
        write(&pool, backups, &format!("before-migration-{version}.db")).await?;
    }
    db::migrate(&pool).await?;
    Ok(pool)
}

/// How the database came up at launch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Startup {
    Normal,
    /// The database was damaged. The newest good backup took its place.
    Restored,
    /// The database was damaged and there was no good backup. The library starts empty.
    Reset,
}

/// Opens the database. A damaged one is kept as `*.corrupt-<time>` and replaced.
/// Any other failure (disk full, newer app version) is returned and the file is left alone.
pub async fn open_or_recover(db: &Path, backups: &Path) -> AppResult<(SqlitePool, Startup)> {
    let exists = db.exists();
    if exists && !is_damaged(db).await? {
        return Ok((open_and_upgrade(db, backups).await?, Startup::Normal));
    }
    let candidates = if backups.exists() {
        list(backups)?
    } else {
        Vec::new()
    };
    // Gone but backed up means a recovery was cut short, or the file was lost.
    if !exists && candidates.is_empty() {
        return Ok((db::open(db).await?, Startup::Normal));
    }

    let stamp = Utc::now().format("%Y%m%dT%H%M%SZ");
    // The WAL belongs to the damaged file. Replaying it would damage the backup too.
    for suffix in ["", "-wal", "-shm"] {
        let from = with_suffix(db, suffix);
        if from.exists() {
            std::fs::rename(&from, with_suffix(db, &format!(".corrupt-{stamp}{suffix}")))?;
        }
    }
    for (_, backup) in candidates {
        if !is_damaged(&backup).await.unwrap_or(true) {
            let tmp = with_suffix(db, ".restoring");
            std::fs::copy(&backup, &tmp)?;
            std::fs::rename(&tmp, db)?;
            return Ok((db::open(db).await?, Startup::Restored));
        }
    }
    Ok((db::open(db).await?, Startup::Reset))
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

async fn is_damaged(path: &Path) -> AppResult<bool> {
    // SQLite takes an empty file for a new database.
    if std::fs::metadata(path)?.len() == 0 {
        return Ok(true);
    }
    match quick_check(path).await {
        Ok(result) => Ok(result != "ok"),
        Err(sqlx::Error::Database(error)) if is_corruption_code(error.code().as_deref()) => {
            Ok(true)
        }
        Err(error) => Err(error.into()),
    }
}

async fn quick_check(path: &Path) -> sqlx::Result<String> {
    let mut connection = SqliteConnectOptions::new().filename(path).connect().await?;
    let result = sqlx::query_scalar("PRAGMA quick_check(1)")
        .fetch_one(&mut connection)
        .await;
    connection.close().await?; // Windows cannot rename a file that is still open.
    result
}

/// SQLITE_CORRUPT (11) or SQLITE_NOTADB (26). The low byte of an extended code is the primary one.
fn is_corruption_code(code: Option<&str>) -> bool {
    code.and_then(|c| c.parse::<u32>().ok())
        .is_some_and(|c| matches!(c & 0xff, 11 | 26))
}

/// When the newest backup was made.
pub fn latest(dir: &Path) -> AppResult<Option<DateTime<Utc>>> {
    if !dir.exists() {
        return Ok(None);
    }
    Ok(list(dir)?.first().map(|(time, _)| *time))
}

/// Backups in `dir`, newest first. Other files are ignored.
fn list(dir: &Path) -> AppResult<Vec<(DateTime<Utc>, PathBuf)>> {
    let mut backups = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if let Ok(time) =
            NaiveDateTime::parse_from_str(&entry.file_name().to_string_lossy(), NAME_FORMAT)
        {
            backups.push((time.and_utc(), entry.path()));
        }
    }
    backups.sort_by(|a, b| b.cmp(a));
    Ok(backups)
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn add_movie(pool: &SqlitePool, title: &str) {
        sqlx::query(
            "INSERT INTO movie (id, title, created_at, updated_at) VALUES (?1, ?1, '', '')",
        )
        .bind(title)
        .execute(pool)
        .await
        .unwrap();
    }

    async fn titles(pool: &SqlitePool) -> Vec<String> {
        sqlx::query_scalar("SELECT title FROM movie ORDER BY title")
            .fetch_all(pool)
            .await
            .unwrap()
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn day(n: i64) -> DateTime<Utc> {
        "2026-01-01T08:00:00Z".parse::<DateTime<Utc>>().unwrap() + TimeDelta::days(n)
    }

    #[tokio::test]
    async fn backup_runs_once_per_day_and_keeps_three() {
        let dir = tempfile::tempdir().unwrap();
        let backups = dir.path().join("backups");
        let pool = db::open(&dir.path().join("reelvault.db")).await.unwrap();
        add_movie(&pool, "Dune").await;

        let first = backup_if_due(&pool, &backups, day(0))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(titles(&db::open(&first).await.unwrap()).await, ["Dune"]);
        assert!(
            backup_if_due(&pool, &backups, day(1) - TimeDelta::seconds(1))
                .await
                .unwrap()
                .is_none()
        );

        for n in 1..5 {
            assert!(
                backup_if_due(&pool, &backups, day(n))
                    .await
                    .unwrap()
                    .is_some()
            );
        }
        let kept: Vec<_> = names(&backups)
            .into_iter()
            .filter(|n| n.ends_with(".db"))
            .collect();
        assert_eq!(
            kept,
            [
                "reelvault-20260103T080000Z.db",
                "reelvault-20260104T080000Z.db",
                "reelvault-20260105T080000Z.db"
            ]
        );
    }

    #[tokio::test]
    async fn clock_set_back_does_not_stop_backups() {
        let dir = tempfile::tempdir().unwrap();
        let pool = db::open(&dir.path().join("reelvault.db")).await.unwrap();
        backup_if_due(&pool, dir.path(), day(400))
            .await
            .unwrap()
            .unwrap();
        assert!(
            backup_if_due(&pool, dir.path(), day(0))
                .await
                .unwrap()
                .is_some()
        );
    }

    #[tokio::test]
    async fn interrupted_backup_is_not_kept() {
        let dir = tempfile::tempdir().unwrap();
        let backups = dir.path().join("backups");
        std::fs::create_dir(&backups).unwrap();
        std::fs::write(backups.join("backup.tmp"), "half written").unwrap();
        let pool = db::open(&dir.path().join("reelvault.db")).await.unwrap();
        backup_if_due(&pool, &backups, day(0))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(names(&backups), ["reelvault-20260101T080000Z.db"]);
    }

    /// A database holding "Old" in two backups and "New" only in the live file.
    async fn library() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let (path, backups) = (dir.path().join("reelvault.db"), dir.path().join("backups"));
        let pool = db::open(&path).await.unwrap();
        add_movie(&pool, "Oldest").await;
        backup_if_due(&pool, &backups, day(0))
            .await
            .unwrap()
            .unwrap();
        add_movie(&pool, "Old").await;
        backup_if_due(&pool, &backups, day(1))
            .await
            .unwrap()
            .unwrap();
        add_movie(&pool, "New").await;
        pool.close().await;
        (dir, path, backups)
    }

    fn quarantined(dir: &Path) -> Vec<String> {
        names(dir)
            .into_iter()
            .filter(|n| n.starts_with("reelvault.db.corrupt-"))
            .collect()
    }

    fn damage(path: &Path, from: usize) {
        let mut bytes = std::fs::read(path).unwrap();
        bytes[from..].fill(0xAA);
        std::fs::write(path, bytes).unwrap();
    }

    #[tokio::test]
    async fn healthy_db_opens_as_is() {
        let (dir, path, backups) = library().await;
        let (pool, startup) = open_or_recover(&path, &backups).await.unwrap();
        assert_eq!(startup, Startup::Normal);
        assert_eq!(titles(&pool).await, ["New", "Old", "Oldest"]);
        assert!(quarantined(dir.path()).is_empty());
    }

    async fn newest_migration(db: &Path) -> i64 {
        let pool = db::connect(db).await.unwrap();
        let version = sqlx::query_scalar("SELECT max(version) FROM _sqlx_migrations")
            .fetch_one(&pool)
            .await
            .unwrap();
        pool.close().await;
        version
    }

    #[tokio::test]
    async fn migration_is_preceded_by_a_backup() {
        let dir = tempfile::tempdir().unwrap();
        let (path, backups) = (dir.path().join("reelvault.db"), dir.path().join("backups"));
        let (pool, newest) = db::open_outdated(&path).await;
        add_movie(&pool, "Dune").await;
        pool.close().await;

        let (pool, startup) = open_or_recover(&path, &backups).await.unwrap();
        assert_eq!(startup, Startup::Normal);
        assert_eq!(titles(&pool).await, ["Dune"]);
        pool.close().await;
        assert_eq!(newest_migration(&path).await, newest);

        let backup = backups.join(format!("before-migration-{newest}.db"));
        assert!(newest_migration(&backup).await < newest);
        assert_eq!(titles(&db::connect(&backup).await.unwrap()).await, ["Dune"]);

        // The daily ones do not push it out.
        let pool = db::open(&path).await.unwrap();
        for n in 0..5 {
            backup_if_due(&pool, &backups, day(n)).await.unwrap();
        }
        assert!(backup.exists());
    }

    #[tokio::test]
    async fn failed_backup_stops_the_migration() {
        let dir = tempfile::tempdir().unwrap();
        let (path, backups) = (dir.path().join("reelvault.db"), dir.path().join("backups"));
        let (pool, newest) = db::open_outdated(&path).await;
        pool.close().await;
        std::fs::write(&backups, "a file, not a folder").unwrap();
        assert!(open_or_recover(&path, &backups).await.is_err());
        assert!(newest_migration(&path).await < newest);
    }

    #[tokio::test]
    async fn new_and_current_databases_need_no_backup() {
        let dir = tempfile::tempdir().unwrap();
        let (path, backups) = (dir.path().join("reelvault.db"), dir.path().join("backups"));
        for _ in 0..2 {
            let (pool, _) = open_or_recover(&path, &backups).await.unwrap();
            pool.close().await;
            assert!(!backups.exists());
        }
    }

    #[tokio::test]
    async fn healthy_db_does_not_need_the_backup_folder() {
        let (_dir, path, backups) = library().await;
        std::fs::remove_dir_all(&backups).unwrap();
        std::fs::write(&backups, "a file, not a folder").unwrap();
        let (_, startup) = open_or_recover(&path, &backups).await.unwrap();
        assert_eq!(startup, Startup::Normal);
    }

    #[tokio::test]
    async fn first_launch_is_normal() {
        let dir = tempfile::tempdir().unwrap();
        let (_, startup) = open_or_recover(
            &dir.path().join("reelvault.db"),
            &dir.path().join("backups"),
        )
        .await
        .unwrap();
        assert_eq!(startup, Startup::Normal);
    }

    #[tokio::test]
    async fn missing_db_with_backups_is_restored() {
        let (_dir, path, backups) = library().await;
        std::fs::remove_file(&path).unwrap();
        let (pool, startup) = open_or_recover(&path, &backups).await.unwrap();
        assert_eq!(startup, Startup::Restored);
        assert_eq!(titles(&pool).await, ["Old", "Oldest"]);
    }

    #[tokio::test]
    async fn corrupt_db_is_restored_from_latest_backup() {
        // Broken header, broken pages behind a good header, and a file cut to nothing by a power loss.
        for damage_it in [
            (|p: &Path| damage(p, 0)) as fn(&Path),
            |p| damage(p, 4096),
            |p| std::fs::write(p, "").unwrap(),
        ] {
            let (dir, path, backups) = library().await;
            damage_it(&path);
            let (pool, startup) = open_or_recover(&path, &backups).await.unwrap();
            assert_eq!(startup, Startup::Restored);
            assert_eq!(titles(&pool).await, ["Old", "Oldest"]);
            assert_eq!(quarantined(dir.path()).len(), 1);
            assert_eq!(names(&backups).len(), 2, "backups stay");
        }
    }

    #[tokio::test]
    async fn leftover_wal_is_not_replayed_onto_the_backup() {
        let (dir, path, backups) = library().await;
        damage(&path, 0);
        std::fs::write(dir.path().join("reelvault.db-wal"), "stale").unwrap();
        let (pool, _) = open_or_recover(&path, &backups).await.unwrap();
        assert_eq!(titles(&pool).await, ["Old", "Oldest"]);
    }

    #[tokio::test]
    async fn damaged_backup_is_skipped() {
        let (_dir, path, backups) = library().await;
        damage(&path, 0);
        damage(&list(&backups).unwrap()[0].1, 0);
        let (pool, startup) = open_or_recover(&path, &backups).await.unwrap();
        assert_eq!(startup, Startup::Restored);
        assert_eq!(titles(&pool).await, ["Oldest"]);
    }

    #[tokio::test]
    async fn corrupt_db_without_backup_starts_empty() {
        let (dir, path, backups) = library().await;
        damage(&path, 0);
        std::fs::remove_dir_all(&backups).unwrap();
        let (pool, startup) = open_or_recover(&path, &backups).await.unwrap();
        assert_eq!(startup, Startup::Reset);
        assert!(titles(&pool).await.is_empty());
        assert_eq!(quarantined(dir.path()).len(), 1);
    }

    #[tokio::test]
    async fn db_from_a_newer_version_is_left_alone() {
        let (dir, path, backups) = library().await;
        let pool = db::open(&path).await.unwrap();
        sqlx::query("INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time) VALUES (9999, 'future', 1, x'00', 0)")
            .execute(&pool)
            .await
            .unwrap();
        pool.close().await;
        assert!(open_or_recover(&path, &backups).await.is_err());
        assert!(quarantined(dir.path()).is_empty());
    }
}
