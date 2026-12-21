use std::path::{Path, PathBuf};

use chrono::{DateTime, NaiveDateTime, TimeDelta, Utc};
use sqlx::SqlitePool;

use crate::error::AppResult;

const NAME_FORMAT: &str = "reelvault-%Y%m%dT%H%M%SZ.db";
const KEEP: usize = 3;

/// Writes a backup when the newest one is a day old. Returns its path.
pub async fn backup_if_due(pool: &SqlitePool, dir: &Path, now: DateTime<Utc>) -> AppResult<Option<PathBuf>> {
    std::fs::create_dir_all(dir)?;
    // Backups dated in the future mean the clock was set back. They must not block new ones.
    let is_recent = |time: &DateTime<Utc>| *time <= now && now - *time < TimeDelta::days(1);
    if list(dir)?.iter().any(|(time, _)| is_recent(time)) {
        return Ok(None);
    }

    // Write under another name first, so a half-written file never counts as a backup.
    let tmp = dir.join("backup.tmp");
    if tmp.exists() {
        std::fs::remove_file(&tmp)?;
    }
    sqlx::query("VACUUM INTO ?").bind(tmp.to_string_lossy()).execute(pool).await?;
    let path = dir.join(now.format(NAME_FORMAT).to_string());
    std::fs::rename(&tmp, &path)?;

    for (_, old) in list(dir)?.into_iter().skip(KEEP) {
        std::fs::remove_file(old)?;
    }
    Ok(Some(path))
}

/// Backups in `dir`, newest first. Other files are ignored.
fn list(dir: &Path) -> AppResult<Vec<(DateTime<Utc>, PathBuf)>> {
    let mut backups = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if let Ok(time) = NaiveDateTime::parse_from_str(&entry.file_name().to_string_lossy(), NAME_FORMAT) {
            backups.push((time.and_utc(), entry.path()));
        }
    }
    backups.sort_by(|a, b| b.cmp(a));
    Ok(backups)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    async fn add_movie(pool: &SqlitePool, title: &str) {
        sqlx::query("INSERT INTO movie (id, title, created_at, updated_at) VALUES (?1, ?1, '', '')")
            .bind(title)
            .execute(pool)
            .await
            .unwrap();
    }

    async fn titles(pool: &SqlitePool) -> Vec<String> {
        sqlx::query_scalar("SELECT title FROM movie ORDER BY title").fetch_all(pool).await.unwrap()
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<_> =
            std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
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

        let first = backup_if_due(&pool, &backups, day(0)).await.unwrap().unwrap();
        assert_eq!(titles(&db::open(&first).await.unwrap()).await, ["Dune"]);
        assert!(backup_if_due(&pool, &backups, day(1) - TimeDelta::seconds(1)).await.unwrap().is_none());

        for n in 1..5 {
            assert!(backup_if_due(&pool, &backups, day(n)).await.unwrap().is_some());
        }
        let kept: Vec<_> = names(&backups).into_iter().filter(|n| n.ends_with(".db")).collect();
        assert_eq!(kept, ["reelvault-20260103T080000Z.db", "reelvault-20260104T080000Z.db", "reelvault-20260105T080000Z.db"]);
    }

    #[tokio::test]
    async fn clock_set_back_does_not_stop_backups() {
        let dir = tempfile::tempdir().unwrap();
        let pool = db::open(&dir.path().join("reelvault.db")).await.unwrap();
        backup_if_due(&pool, dir.path(), day(400)).await.unwrap().unwrap();
        assert!(backup_if_due(&pool, dir.path(), day(0)).await.unwrap().is_some());
    }

    #[tokio::test]
    async fn interrupted_backup_is_not_kept() {
        let dir = tempfile::tempdir().unwrap();
        let backups = dir.path().join("backups");
        std::fs::create_dir(&backups).unwrap();
        std::fs::write(backups.join("backup.tmp"), "half written").unwrap();
        let pool = db::open(&dir.path().join("reelvault.db")).await.unwrap();
        backup_if_due(&pool, &backups, day(0)).await.unwrap().unwrap();
        assert_eq!(names(&backups), ["reelvault-20260101T080000Z.db"]);
    }
}
