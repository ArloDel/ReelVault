use std::sync::atomic::Ordering;

use serde::Serialize;
use sqlx::SqlitePool;

use crate::{
    error::{AppError, AppResult},
    library::text,
    movies::{MovieCard, MovieQuery, Sort, get_movies, unknown_movie},
    scanner::{ScanContext, now},
    volume::resolve,
};

/// Under this many seconds is only a peek.
pub const PEEK_SEC: i64 = 30;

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

/// What the player needs to open a film.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackInfo {
    pub media_file_id: String,
    pub movie_id: String,
    pub title: String,
    pub path: String,
    pub start_sec: i64,
    /// `None` when neither FFprobe nor the player could tell.
    pub duration_sec: Option<i64>,
}

/// Finds the file to play and where to start, and makes a running scan wait until `end`.
///
/// Resuming takes the file watched last, playing takes the sharpest. When that one is not there,
/// another file of the film is used, unless the user asked for this very file.
pub async fn prepare(
    ctx: &ScanContext,
    movie_id: &str,
    media_id: Option<&str>,
    resume: bool,
) -> AppResult<PlaybackInfo> {
    // First of all: the player may close again before a sleeping drive has answered.
    ctx.paused.store(true, Ordering::Relaxed);
    let found = find_file(ctx, movie_id, media_id, resume).await;
    if found.is_err() {
        end(ctx);
    }
    found
}

/// The player closed. A waiting scan goes on.
pub fn end(ctx: &ScanContext) {
    ctx.paused.store(false, Ordering::Relaxed);
}

#[derive(sqlx::FromRow)]
struct Candidate {
    id: String,
    title: String,
    rel_path: String,
    volume_id: String,
    folder_path: String,
    position_sec: i64,
    completed: bool,
    duration_sec: Option<i64>,
}

async fn find_file(
    ctx: &ScanContext,
    movie_id: &str,
    media_id: Option<&str>,
    resume: bool,
) -> AppResult<PlaybackInfo> {
    let files: Vec<Candidate> = sqlx::query_as(
        "SELECT f.id, m.title, f.rel_path, lf.volume_id, lf.rel_path AS folder_path,
            coalesce(p.position_sec, 0) AS position_sec, coalesce(p.completed, 0) AS completed,
            coalesce(p.duration_sec, f.duration) AS duration_sec
         FROM media_file f JOIN movie m ON m.id = f.movie_id
         JOIN library_folder lf ON lf.id = f.library_folder_id
         LEFT JOIN watch_progress p ON p.media_file_id = f.id
         WHERE f.movie_id = ?1 AND lf.removed_at IS NULL AND (?2 IS NULL OR f.id = ?2)
         ORDER BY iif(?3, p.last_watched_at, NULL) DESC NULLS LAST,
            f.width * f.height DESC NULLS LAST, f.file_name",
    )
    .bind(movie_id)
    .bind(media_id)
    .bind(resume)
    .fetch_all(&ctx.pool)
    .await?;
    if files.is_empty() {
        return Err(match media_id {
            Some(_) => unknown_media(),
            None => unknown_movie(),
        });
    }

    let mut offline = false;
    for file in files {
        // The saved status can be old, so the drive itself is asked.
        let Some(folder) = resolve(&*ctx.volumes, &file.volume_id, &file.folder_path) else {
            offline = true;
            continue;
        };
        let path = folder.join(&file.rel_path);
        if path.is_file() {
            return Ok(PlaybackInfo {
                path: text(&path)?.to_owned(),
                start_sec: if resume && !file.completed {
                    file.position_sec
                } else {
                    0
                },
                media_file_id: file.id,
                movie_id: movie_id.to_owned(),
                title: file.title,
                duration_sec: file.duration_sec,
            });
        }
    }
    Err(if offline {
        AppError::Known {
            code: "DRIVE_OFFLINE",
            message: "The drive of this film is not connected".into(),
        }
    } else {
        AppError::Known {
            code: "FILE_MISSING",
            message: "The file of this film is no longer on its drive".into(),
        }
    })
}

/// Films that were started but not finished, the latest first. Under 30 seconds is only a peek.
pub async fn continue_watching(pool: &SqlitePool) -> AppResult<Vec<MovieCard>> {
    let watched = MovieQuery {
        recently_watched: true,
        sort: Sort::WatchedDesc,
        ..MovieQuery::default()
    };
    let mut films = get_movies(pool, &watched).await?.items;
    films.retain(|film| !film.completed && film.position_sec >= Some(30));
    Ok(films)
}

pub mod commands {
    use sqlx::SqlitePool;
    use tauri::State;

    use super::PlaybackInfo;
    use crate::{error::AppResult, movies::MovieCard, scanner::Scanner};

    #[tauri::command]
    pub async fn prepare_playback(
        scanner: State<'_, Scanner>,
        movie_id: String,
        media_id: Option<String>,
        resume: bool,
    ) -> AppResult<PlaybackInfo> {
        super::prepare(&scanner.ctx, &movie_id, media_id.as_deref(), resume).await
    }

    #[tauri::command]
    pub async fn save_watch_progress(
        pool: State<'_, SqlitePool>,
        media_id: String,
        position_sec: i64,
        duration_sec: Option<i64>,
    ) -> AppResult<()> {
        super::save_progress(&pool, &media_id, position_sec, duration_sec).await
    }

    #[tauri::command]
    pub fn end_playback(scanner: State<Scanner>) {
        super::end(&scanner.ctx);
    }

    #[tauri::command]
    pub async fn reset_progress(pool: State<'_, SqlitePool>, media_id: String) -> AppResult<()> {
        super::reset_progress(&pool, &media_id).await
    }

    #[tauri::command]
    pub async fn get_continue_watching(pool: State<'_, SqlitePool>) -> AppResult<Vec<MovieCard>> {
        super::continue_watching(&pool).await
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::Arc, time::Duration};

    use super::*;
    use crate::{
        library::remove_folder,
        scanner::{
            scan_folder,
            tests::{Library, library},
        },
        volume::FakeVolumes,
    };

    /// Two files of one film. By name, the first one goes first.
    const TWO: [&str; 2] = ["Dune (2021) 1080p.mkv", "Dune (2021) 4K.mkv"];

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
        // Saved times have milliseconds, so the next save is later for sure.
        tokio::time::sleep(Duration::from_millis(2)).await;
    }

    /// Opens the film of the first file. `file` asks for one of its files.
    async fn open(lib: &Library, file: Option<&str>, resume: bool) -> AppResult<PlaybackInfo> {
        let movie_id: String =
            sqlx::query_scalar("SELECT movie_id FROM media_file ORDER BY rel_path")
                .fetch_one(&lib.ctx.pool)
                .await
                .unwrap();
        let media_id = match file {
            Some(rel_path) => Some(id_of(lib, rel_path).await),
            None => None,
        };
        prepare(&lib.ctx, &movie_id, media_id.as_deref(), resume).await
    }

    fn delete(lib: &Library, rel_path: &str) {
        std::fs::remove_file(lib.dir.path().join(rel_path)).unwrap();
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

    #[tokio::test]
    async fn player_gets_all_it_needs() {
        let lib = library_with(&["Sci-Fi/Dune (2021).mkv"]).await;
        let info = open(&lib, None, false).await.unwrap();
        assert_eq!(
            info.media_file_id,
            id_of(&lib, "Sci-Fi\\Dune (2021).mkv").await
        );
        assert_eq!((&*info.title, info.duration_sec), ("Dune", Some(7200)));
        assert_eq!(
            std::fs::read_to_string(&info.path).unwrap(),
            "Sci-Fi/Dune (2021).mkv"
        );
    }

    #[tokio::test]
    async fn resume_uses_last_watched_file() {
        let lib = library_with(&TWO).await;
        save(&lib, TWO[0], 600, None).await;
        save(&lib, TWO[1], 60, Some(7300)).await;
        let info = open(&lib, None, true).await.unwrap();
        assert_eq!(info.media_file_id, id_of(&lib, TWO[1]).await);
        assert_eq!((info.start_sec, info.duration_sec), (60, Some(7300)));
        // A file the user picked goes on from its own place.
        let info = open(&lib, Some(TWO[0]), true).await.unwrap();
        assert_eq!(info.media_file_id, id_of(&lib, TWO[0]).await);
        assert_eq!(info.start_sec, 600);
    }

    #[tokio::test]
    async fn play_uses_the_sharpest_file() {
        let lib = library_with(&TWO).await;
        save(&lib, TWO[0], 600, None).await;
        sqlx::query("UPDATE media_file SET width = 3840, height = 2160 WHERE rel_path = ?")
            .bind(TWO[1])
            .execute(&lib.ctx.pool)
            .await
            .unwrap();
        let info = open(&lib, None, false).await.unwrap();
        assert_eq!(info.media_file_id, id_of(&lib, TWO[1]).await);
    }

    #[tokio::test]
    async fn play_starts_at_zero() {
        let lib = library_with(&["Dune.mkv"]).await;
        save(&lib, "Dune.mkv", 600, None).await;
        assert_eq!(open(&lib, None, false).await.unwrap().start_sec, 0);
    }

    #[tokio::test]
    async fn resume_completed_movie_starts_at_zero() {
        let lib = library_with(&["Dune.mkv"]).await;
        save(&lib, "Dune.mkv", 7100, None).await;
        assert_eq!(open(&lib, None, true).await.unwrap().start_sec, 0);
    }

    #[tokio::test]
    #[allow(non_snake_case)]
    async fn offline_file_returns_DRIVE_OFFLINE() {
        let mut lib = library_with(&["Dune.mkv"]).await;
        lib.ctx.volumes = Arc::new(FakeVolumes(vec![]));
        for resume in [true, false] {
            let error = open(&lib, None, resume).await.unwrap_err();
            assert_eq!(error.code(), "DRIVE_OFFLINE");
        }
    }

    #[tokio::test]
    #[allow(non_snake_case)]
    async fn missing_file_returns_FILE_MISSING() {
        let lib = library_with(&["Dune.mkv"]).await;
        delete(&lib, "Dune.mkv");
        let error = open(&lib, None, true).await.unwrap_err();
        assert_eq!(error.code(), "FILE_MISSING");
    }

    #[tokio::test]
    async fn falls_back_to_other_available_file() {
        let lib = library_with(&TWO).await;
        save(&lib, TWO[0], 600, None).await;
        delete(&lib, TWO[0]);
        let info = open(&lib, None, true).await.unwrap();
        assert_eq!(info.media_file_id, id_of(&lib, TWO[1]).await);
        assert_eq!(info.start_sec, 0);
        // A file the user picked is never swapped for another.
        let error = open(&lib, Some(TWO[0]), true).await.unwrap_err();
        assert_eq!(error.code(), "FILE_MISSING");
    }

    #[tokio::test]
    async fn drive_is_asked_for_when_it_would_help() {
        let lib = library_with(&TWO).await;
        sqlx::raw_sql(
            "INSERT INTO library_folder (id, name, volume_id, rel_path, last_known_path)
                VALUES ('away', 'Away', 'no-drive', 'Away', 'X:\\Away');
             UPDATE media_file SET library_folder_id = 'away' WHERE rel_path LIKE '%1080p%'",
        )
        .execute(&lib.ctx.pool)
        .await
        .unwrap();
        delete(&lib, TWO[1]);
        let error = open(&lib, None, false).await.unwrap_err();
        assert_eq!(error.code(), "DRIVE_OFFLINE");
    }

    #[tokio::test]
    async fn only_films_and_files_of_the_library_open() {
        let lib = library_with(&["Dune.mkv", "Heat.mkv"]).await;
        let error = open(&lib, Some("Heat.mkv"), false).await.unwrap_err();
        assert_eq!(error.code(), "MEDIA_UNKNOWN");
        remove_folder(&lib.ctx.pool, &lib.folder_id).await.unwrap();
        let error = open(&lib, None, false).await.unwrap_err();
        assert_eq!(error.code(), "MOVIE_UNKNOWN");
    }

    #[tokio::test]
    async fn scan_pauses_while_playing_and_resumes_after_end() {
        let lib = library_with(&["Dune.mkv"]).await;
        open(&lib, None, false).await.unwrap();
        lib.write("Heat.mkv");
        let (ctx, folder) = (lib.ctx.clone(), lib.folder_id.clone());
        let scan = tokio::spawn(async move { scan_folder(&ctx, &folder).await });
        tokio::time::sleep(Duration::from_millis(600)).await;
        assert_eq!(lib.probed.lock().unwrap().len(), 1);
        end(&lib.ctx);
        assert_eq!(scan.await.unwrap().unwrap().added, 1);
    }

    #[tokio::test]
    async fn film_that_cannot_open_does_not_pause_the_scan() {
        let lib = library_with(&["Dune.mkv"]).await;
        delete(&lib, "Dune.mkv");
        open(&lib, None, false).await.unwrap_err();
        assert!(!lib.ctx.paused.load(Ordering::Relaxed));
    }

    #[tokio::test]
    async fn continue_watching_excludes_completed_and_under_30_seconds() {
        let lib = library_with(&["A.mkv", "B.mkv", "C.mkv", "D.mkv", "E.mkv"]).await;
        save(&lib, "A.mkv", 30, None).await;
        save(&lib, "B.mkv", 29, None).await;
        save(&lib, "C.mkv", 7100, None).await;
        save(&lib, "D.mkv", 600, None).await;
        let films = continue_watching(&lib.ctx.pool).await.unwrap();
        let titles: Vec<_> = films.iter().map(|film| &*film.title).collect();
        // The latest first.
        assert_eq!(titles, ["D", "A"]);
    }
}
