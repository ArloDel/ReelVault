use sqlx::SqlitePool;

use crate::{
    error::{AppError, AppResult},
    scanner::now,
};

/// Whether a film counts as watched: 90% or more was played.
pub fn is_completed(position: i64, duration: i64) -> bool {
    duration > 0 && position.saturating_mul(10) >= duration.saturating_mul(9)
}

/// Stores how far a file was played, in seconds. A player that does not know the length sends none.
pub async fn save_progress(
    pool: &SqlitePool,
    media_id: &str,
    position: i64,
    duration: Option<i64>,
) -> AppResult<()> {
    let known: Option<i64> = sqlx::query_scalar(
        "SELECT coalesce(p.duration_sec, f.duration)
         FROM media_file f LEFT JOIN watch_progress p ON p.media_file_id = f.id WHERE f.id = ?",
    )
    .bind(media_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(unknown_media)?;
    let position = position.max(0);
    let duration = duration.filter(|length| *length > 0).or(known);
    sqlx::query(
        "INSERT INTO watch_progress (media_file_id, position_sec, duration_sec, completed, last_watched_at)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (media_file_id) DO UPDATE SET position_sec = ?2, duration_sec = ?3, completed = ?4,
            last_watched_at = ?5",
    )
    .bind(media_id)
    .bind(position)
    .bind(duration)
    .bind(is_completed(position, duration.unwrap_or(0)))
    .bind(now())
    .execute(pool)
    .await?;
    Ok(())
}

fn unknown_media() -> AppError {
    AppError::Known {
        code: "MEDIA_UNKNOWN",
        message: "This file is not in the library".into(),
    }
}

/// Forgets how far a file was played, as if it never was.
pub async fn reset_progress(pool: &SqlitePool, media_id: &str) -> AppResult<()> {
    sqlx::query("DELETE FROM watch_progress WHERE media_file_id = ?")
        .bind(media_id)
        .execute(pool)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scanner::tests::{Library, library};

    /// A library with these files, scanned. The scan reads every one as 7200 seconds long.
    async fn library_with(files: &[&str]) -> Library {
        let lib = library().await;
        for file in files {
            lib.write(file);
        }
        lib.scan().await;
        lib
    }

    async fn id_of(lib: &Library, rel_path: &str) -> String {
        sqlx::query_scalar("SELECT id FROM media_file WHERE rel_path = ?")
            .bind(rel_path)
            .fetch_one(&lib.ctx.pool)
            .await
            .unwrap()
    }

    async fn save(lib: &Library, rel_path: &str, position: i64, duration: Option<i64>) {
        save_progress(
            &lib.ctx.pool,
            &id_of(lib, rel_path).await,
            position,
            duration,
        )
        .await
        .unwrap();
    }

    /// Position, length, and whether the file was watched to the end.
    async fn progress(lib: &Library, rel_path: &str) -> Option<(i64, Option<i64>, bool)> {
        sqlx::query_as(
            "SELECT position_sec, duration_sec, completed FROM watch_progress WHERE media_file_id = ?",
        )
        .bind(id_of(lib, rel_path).await)
        .fetch_optional(&lib.ctx.pool)
        .await
        .unwrap()
    }

    #[test]
    fn film_is_completed_at_90_percent() {
        assert!(is_completed(90, 100));
        assert!(!is_completed(89, 100));
        // An unknown length says nothing about the end.
        assert!(!is_completed(50, 0));
    }

    #[tokio::test]
    async fn each_file_keeps_own_progress() {
        let lib = library_with(&["Dune (2021) 1080p.mkv", "Dune (2021) 4K.mkv"]).await;
        save(&lib, "Dune (2021) 1080p.mkv", 600, Some(7100)).await;
        save(&lib, "Dune (2021) 4K.mkv", 60, Some(7300)).await;
        save(&lib, "Dune (2021) 4K.mkv", 65, Some(7300)).await;
        assert_eq!(
            progress(&lib, "Dune (2021) 1080p.mkv").await,
            Some((600, Some(7100), false))
        );
        assert_eq!(
            progress(&lib, "Dune (2021) 4K.mkv").await,
            Some((65, Some(7300), false))
        );
    }

    #[tokio::test]
    async fn unknown_duration_does_not_erase_known_duration() {
        let lib = library_with(&["Dune.mkv"]).await;
        save(&lib, "Dune.mkv", 10, Some(100)).await;
        for unknown in [None, Some(0)] {
            save(&lib, "Dune.mkv", 95, unknown).await;
            assert_eq!(
                progress(&lib, "Dune.mkv").await,
                Some((95, Some(100), true))
            );
        }
    }

    #[tokio::test]
    async fn length_from_the_scan_is_used_until_the_player_knows_it() {
        let lib = library_with(&["Dune.mkv"]).await;
        save(&lib, "Dune.mkv", 7000, None).await;
        assert_eq!(
            progress(&lib, "Dune.mkv").await,
            Some((7000, Some(7200), true))
        );
    }

    #[tokio::test]
    async fn watching_again_makes_a_film_unfinished() {
        let lib = library_with(&["Dune.mkv"]).await;
        save(&lib, "Dune.mkv", 95, Some(100)).await;
        // Players report a little less than zero at the very start.
        save(&lib, "Dune.mkv", -1, Some(100)).await;
        assert_eq!(
            progress(&lib, "Dune.mkv").await,
            Some((0, Some(100), false))
        );
    }

    #[tokio::test]
    async fn progress_of_an_unknown_file_is_an_error() {
        let lib = library_with(&[]).await;
        let error = save_progress(&lib.ctx.pool, "nope", 1, None)
            .await
            .unwrap_err();
        assert_eq!(error.code(), "MEDIA_UNKNOWN");
    }

    #[tokio::test]
    async fn reset_forgets_one_file() {
        let lib = library_with(&["Dune.mkv", "Heat.mkv"]).await;
        save(&lib, "Dune.mkv", 600, None).await;
        save(&lib, "Heat.mkv", 700, None).await;
        reset_progress(&lib.ctx.pool, &id_of(&lib, "Dune.mkv").await)
            .await
            .unwrap();
        assert_eq!(progress(&lib, "Dune.mkv").await, None);
        assert!(progress(&lib, "Heat.mkv").await.is_some());
    }
}
