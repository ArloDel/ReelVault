use std::sync::atomic::Ordering;

use serde::Serialize;
use sqlx::{SqlitePool, types::Json};

use crate::{
    error::{AppError, AppResult},
    library::text,
    movies::{Kind, MovieCard, MovieQuery, Sort, get_movies, unknown_movie},
    scanner::{ScanContext, now},
    series::{Episode, EpisodeNumber, episodes, neighbors, next_up},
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

/// Marks files as watched to the end, or as never played.
pub async fn set_watched(pool: &SqlitePool, media_ids: &[String], watched: bool) -> AppResult<()> {
    let query = if watched {
        "INSERT INTO watch_progress (media_file_id, position_sec, duration_sec, completed, last_watched_at)
         SELECT f.id, coalesce(p.duration_sec, f.duration, 0), coalesce(p.duration_sec, f.duration), 1, ?2
         FROM media_file f LEFT JOIN watch_progress p ON p.media_file_id = f.id
         WHERE f.id IN (SELECT value FROM json_each(?1))
         ON CONFLICT (media_file_id) DO UPDATE SET position_sec = excluded.position_sec,
            duration_sec = excluded.duration_sec, completed = 1, last_watched_at = excluded.last_watched_at"
    } else {
        "DELETE FROM watch_progress WHERE media_file_id IN (SELECT value FROM json_each(?1))"
    };
    let query = sqlx::query(query).bind(Json(media_ids));
    let query = if watched { query.bind(now()) } else { query };
    query.execute(pool).await?;
    Ok(())
}

/// What the player needs to open a film.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackInfo {
    pub media_file_id: String,
    pub movie_id: String,
    pub kind: Kind,
    pub title: String,
    pub path: String,
    pub start_sec: i64,
    /// `None` when neither FFprobe nor the player could tell.
    pub duration_sec: Option<i64>,
    /// `None` for a film, and for an extra of a series.
    pub episode: Option<PlayingEpisode>,
    /// Files of the episodes around this one.
    pub previous: Option<String>,
    pub next: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PlayingEpisode {
    #[serde(flatten)]
    pub place: EpisodeNumber,
    pub title: Option<String>,
}

/// Finds the file to play and where to start, and makes a running scan wait until `end`.
///
/// Of a series, the episode that is next is played. Resuming takes the file watched last, playing takes
/// the sharpest. When that one is not there,
/// another file of the film or episode is used, unless the user asked for this very file.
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
    kind: Kind,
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
    // Empty for a film.
    let episodes = episodes(&ctx.pool, &[movie_id], true)
        .await?
        .remove(movie_id)
        .unwrap_or_default();
    let wanted: Option<Vec<&str>> = match media_id {
        Some(id) => Some(vec![id]),
        None => next_up(&episodes)
            .map(|index| episodes[index].file_ids.iter().map(|id| &**id).collect()),
    };
    let files: Vec<Candidate> = sqlx::query_as(
        "SELECT f.id, m.kind, m.title, f.rel_path, lf.volume_id, lf.rel_path AS folder_path,
            coalesce(p.position_sec, 0) AS position_sec, coalesce(p.completed, 0) AS completed,
            coalesce(p.duration_sec, f.duration) AS duration_sec
         FROM media_file f JOIN movie m ON m.id = f.movie_id
         JOIN library_folder lf ON lf.id = f.library_folder_id
         LEFT JOIN watch_progress p ON p.media_file_id = f.id
         WHERE f.movie_id = ?1 AND lf.removed_at IS NULL AND (?2 IS NULL OR f.id IN (SELECT value FROM json_each(?2)))
         ORDER BY iif(?3, p.last_watched_at, NULL) DESC NULLS LAST,
            f.width * f.height DESC NULLS LAST, f.file_name",
    )
    .bind(movie_id)
    .bind(wanted.map(Json))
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
            let index = episodes.iter().position(|e| e.file_ids.contains(&file.id));
            let (previous, next) = index
                .map(|index| neighbors(&episodes, index))
                .unwrap_or_default();
            let best_file = |episode: &Episode| episode.file_ids[0].clone();
            return Ok(PlaybackInfo {
                path: text(&path)?.to_owned(),
                start_sec: if resume && !file.completed {
                    file.position_sec
                } else {
                    0
                },
                media_file_id: file.id,
                movie_id: movie_id.to_owned(),
                kind: file.kind,
                title: file.title,
                duration_sec: file.duration_sec,
                episode: index.and_then(|index| {
                    Some(PlayingEpisode {
                        place: episodes[index].place()?,
                        title: episodes[index].title.clone(),
                    })
                }),
                previous: previous.map(best_file),
                next: next.map(best_file),
            });
        }
        // Lists leave it out from now on. A scan that finds it again brings it back.
        if folder.is_dir() && matches!(path.try_exists(), Ok(false)) {
            sqlx::query("UPDATE media_file SET status = 'missing' WHERE id = ?")
                .bind(&file.id)
                .execute(&ctx.pool)
                .await?;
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

/// Films that were started but not finished, the latest first. A series stays while an episode is left.
pub async fn continue_watching(pool: &SqlitePool) -> AppResult<Vec<MovieCard>> {
    let watched = MovieQuery {
        recently_watched: true,
        sort: Sort::WatchedDesc,
        ..MovieQuery::default()
    };
    let mut films = get_movies(pool, &watched).await?.items;
    films.retain(|film| {
        let position = film.position_sec.unwrap_or(0);
        // The next episode of a series is a finished one when the others are missing.
        let finished = film.completed || is_completed(position, film.duration_sec.unwrap_or(0));
        !finished && (position >= PEEK_SEC || film.finished_one)
    });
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
    pub async fn set_watched(
        pool: State<'_, SqlitePool>,
        media_ids: Vec<String>,
        watched: bool,
    ) -> AppResult<()> {
        super::set_watched(&pool, &media_ids, watched).await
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

    const SERIES: [&str; 6] = [
        "Naruto/Naruto S01E01.mkv",
        "Naruto/Naruto S01E02.mkv",
        "Naruto/Naruto S02E01.mkv",
        "Naruto/Naruto S02E02.mkv",
        "Naruto/Naruto S00E01.mkv",
        "Naruto/Naruto S00E02.mkv",
    ];

    fn code(info: &PlaybackInfo) -> String {
        let name = info.path.rsplit('\\').next().unwrap();
        name["Naruto ".len()..].trim_end_matches(".mkv").to_owned()
    }

    /// The path of an episode as the scan stores it.
    fn stored(code: &str) -> String {
        format!("Naruto\\Naruto {code}.mkv")
    }

    /// Codes of the episodes before and after this one.
    async fn around(lib: &Library, code: &str) -> (Option<String>, Option<String>) {
        let info = open(lib, Some(&stored(code)), true).await.unwrap();
        let mut found = [None, None];
        for (id, found) in [info.previous, info.next].into_iter().zip(&mut found) {
            let Some(id) = id else { continue };
            let path: String = sqlx::query_scalar("SELECT rel_path FROM media_file WHERE id = ?")
                .bind(id)
                .fetch_one(&lib.ctx.pool)
                .await
                .unwrap();
            *found = Some(
                path["Naruto\\Naruto ".len()..]
                    .trim_end_matches(".mkv")
                    .to_owned(),
            );
        }
        found.into()
    }

    fn codes(before: Option<&str>, after: Option<&str>) -> (Option<String>, Option<String>) {
        (before.map(Into::into), after.map(Into::into))
    }

    async fn change(lib: &Library, sql: &'static str) {
        sqlx::raw_sql(sql).execute(&lib.ctx.pool).await.unwrap();
    }

    #[tokio::test]
    async fn series_plays_the_next_episode() {
        let lib = library_with(&SERIES).await;
        let info = open(&lib, None, true).await.unwrap();
        assert_eq!((code(&info), info.start_sec), ("S01E01".into(), 0));
        save(&lib, &stored("S01E01"), 7100, None).await;
        save(&lib, &stored("S01E02"), 600, None).await;
        let info = open(&lib, None, true).await.unwrap();
        assert_eq!((code(&info), info.start_sec), ("S01E02".into(), 600));
        save(&lib, &stored("S01E02"), 7100, None).await;
        change(
            &lib,
            "INSERT INTO episode SELECT id, 2, 1, 'Pulang', NULL FROM movie",
        )
        .await;
        let info = open(&lib, None, true).await.unwrap();
        assert_eq!((&*info.title, code(&info)), ("Naruto", "S02E01".into()));
        let place = EpisodeNumber {
            season: 2,
            number: 1,
            number_end: None,
        };
        let title = Some("Pulang".into());
        assert_eq!(info.kind, Kind::Series);
        assert_eq!(info.episode, Some(PlayingEpisode { place, title }));
    }

    #[tokio::test]
    async fn one_episode_in_two_files_opens_like_a_film() {
        let lib = library_with(&["Naruto/Naruto S01E01.mkv", "Naruto/Naruto S01E01 4K.mkv"]).await;
        change(
            &lib,
            "UPDATE media_file SET width = 3840, height = 2160 WHERE rel_path LIKE '%4K%'",
        )
        .await;
        assert_eq!(code(&open(&lib, None, true).await.unwrap()), "S01E01 4K");
        save(&lib, &stored("S01E01"), 600, None).await;
        assert_eq!(code(&open(&lib, None, true).await.unwrap()), "S01E01");
        assert_eq!(code(&open(&lib, None, false).await.unwrap()), "S01E01 4K");
        delete(&lib, &stored("S01E01"));
        assert_eq!(code(&open(&lib, None, true).await.unwrap()), "S01E01 4K");
    }

    #[tokio::test]
    async fn asked_file_wins() {
        let lib = library_with(&SERIES).await;
        save(&lib, &stored("S01E01"), 600, None).await;
        let info = open(&lib, Some(&stored("S02E02")), true).await.unwrap();
        assert_eq!(code(&info), "S02E02");
        let place = info.episode.unwrap().place;
        assert_eq!((place.season, place.number), (2, 2));
    }

    #[tokio::test]
    async fn neighbors_cross_seasons() {
        let lib = library_with(&SERIES).await;
        assert_eq!(around(&lib, "S01E01").await, codes(None, Some("S01E02")));
        assert_eq!(
            around(&lib, "S01E02").await,
            codes(Some("S01E01"), Some("S02E01"))
        );
        assert_eq!(
            around(&lib, "S02E01").await,
            codes(Some("S01E02"), Some("S02E02"))
        );
    }

    #[tokio::test]
    async fn neighbors_skip_missing_episodes() {
        let lib = library_with(&SERIES).await;
        change(
            &lib,
            "UPDATE media_file SET status = 'missing' WHERE rel_path LIKE '%S01E02%';
             UPDATE media_file SET status = 'offline' WHERE rel_path LIKE '%S02E02%'",
        )
        .await;
        assert_eq!(around(&lib, "S01E01").await, codes(None, Some("S02E01")));
        // An offline drive can be connected, so that episode is not passed over.
        assert_eq!(
            around(&lib, "S02E01").await,
            codes(Some("S01E01"), Some("S02E02"))
        );
    }

    #[tokio::test]
    async fn specials_only_lead_to_specials() {
        let lib = library_with(&SERIES).await;
        assert_eq!(around(&lib, "S02E02").await, codes(Some("S02E01"), None));
        assert_eq!(around(&lib, "S00E01").await, codes(None, Some("S00E02")));
        assert_eq!(around(&lib, "S00E02").await, codes(Some("S00E01"), None));
    }

    #[tokio::test]
    async fn film_has_no_neighbors() {
        let lib = library_with(&TWO).await;
        let info = open(&lib, None, true).await.unwrap();
        assert_eq!(info.kind, Kind::Movie);
        assert_eq!((info.episode, info.previous, info.next), (None, None, None));
    }

    #[tokio::test]
    async fn neighbor_is_the_sharpest_available_file() {
        let lib = library_with(&[
            "Naruto/Naruto S01E01.mkv",
            "Naruto/Naruto S01E02 720p.mkv",
            "Naruto/Naruto S01E02 1080p.mkv",
            "Naruto/Naruto S01E02 4K.mkv",
        ])
        .await;
        change(
            &lib,
            "UPDATE media_file SET width = 1280, height = 720 WHERE rel_path LIKE '%720p%';
             UPDATE media_file SET width = 1920, height = 1080 WHERE rel_path LIKE '%1080p%';
             UPDATE media_file SET width = 3840, height = 2160, status = 'offline' WHERE rel_path LIKE '%4K%'",
        )
        .await;
        assert_eq!(
            around(&lib, "S01E01").await,
            codes(None, Some("S01E02 1080p"))
        );
        assert_eq!(
            around(&lib, "S01E02 720p").await,
            codes(Some("S01E01"), None)
        );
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
    async fn file_that_is_gone_is_marked_at_once() {
        let lib = library_with(&TWO).await;
        let gone = async || -> i64 {
            sqlx::query_scalar("SELECT count(*) FROM media_file WHERE status = 'missing'")
                .fetch_one(&lib.ctx.pool)
                .await
                .unwrap()
        };
        delete(&lib, TWO[0]);
        open(&lib, Some(TWO[0]), false).await.unwrap_err();
        assert_eq!(gone().await, 1);
        // Without the whole folder it may be a drive that is going away, so only a scan decides.
        std::fs::remove_dir_all(lib.dir.path()).unwrap();
        let error = open(&lib, None, false).await.unwrap_err();
        assert_eq!(error.code(), "FILE_MISSING");
        assert_eq!(gone().await, 1);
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

    /// Titles in Continue watching, with the code of the episode on the card.
    async fn started(lib: &Library) -> Vec<String> {
        let cards = continue_watching(&lib.ctx.pool).await.unwrap();
        cards
            .into_iter()
            .map(|card| match card.next_episode {
                Some(next) => format!("{} {}x{}", card.title, next.season, next.number),
                None => card.title,
            })
            .collect()
    }

    #[tokio::test]
    async fn continue_watching_shows_a_series_once() {
        let lib = library_with(&[&SERIES[..], &["Dune.mkv", "Heat.mkv"]].concat()).await;
        save(&lib, "Dune.mkv", 600, None).await;
        save(&lib, &stored("S01E01"), 600, None).await;
        save(&lib, &stored("S01E02"), 600, None).await;
        save(&lib, "Heat.mkv", 600, None).await;
        // The latest first.
        assert_eq!(started(&lib).await, ["Heat", "Naruto 1x2", "Dune"]);
    }

    #[tokio::test]
    async fn finished_episode_keeps_the_series_while_one_is_left() {
        let lib = library_with(&SERIES).await;
        save(&lib, &stored("S01E01"), 7100, None).await;
        assert_eq!(started(&lib).await, ["Naruto 1x2"]);
        // Nothing left to play, also when the last ones are gone.
        change(
            &lib,
            "UPDATE media_file SET status = 'missing' WHERE rel_path NOT LIKE '%S01E01%'",
        )
        .await;
        assert!(started(&lib).await.is_empty());
    }

    #[tokio::test]
    async fn deleting_a_watched_episode_keeps_the_series() {
        let lib = library_with(&SERIES).await;
        save(&lib, &stored("S01E01"), 7100, None).await;
        save(&lib, &stored("S01E02"), 7100, None).await;
        delete(&lib, &stored("S01E02"));
        lib.scan().await;
        // Goes on after the deleted one, not with the first one left.
        assert_eq!(started(&lib).await, ["Naruto 2x1"]);
        delete(&lib, &stored("S01E01"));
        lib.scan().await;
        assert_eq!(started(&lib).await, ["Naruto 2x1"]);
    }

    #[tokio::test]
    async fn finished_series_leaves() {
        let lib = library_with(&SERIES).await;
        for code in ["S01E01", "S01E02", "S02E01", "S02E02"] {
            save(&lib, &stored(code), 7100, None).await;
        }
        assert!(started(&lib).await.is_empty());
    }

    #[tokio::test]
    async fn peek_under_30_seconds_does_not_count() {
        let lib = library_with(&SERIES).await;
        save(&lib, &stored("S01E02"), 29, None).await;
        assert!(started(&lib).await.is_empty());
        save(&lib, &stored("S01E02"), 30, None).await;
        save(&lib, &stored("S01E01"), 29, None).await;
        assert_eq!(started(&lib).await, ["Naruto 1x2"]);
    }

    #[tokio::test]
    async fn set_watched_marks_and_forgets() {
        let lib = library_with(&["A.mkv", "B.mkv", "C.mkv", "D.mkv"]).await;
        save(&lib, "B.mkv", 60, Some(7300)).await;
        save(&lib, "C.mkv", 60, None).await;
        change(
            &lib,
            "UPDATE media_file SET duration = NULL WHERE rel_path = 'D.mkv'",
        )
        .await;
        let mut ids = vec!["unknown".to_owned()];
        for file in ["A.mkv", "B.mkv", "D.mkv"] {
            ids.push(id_of(&lib, file).await);
        }
        set_watched(&lib.ctx.pool, &ids, true).await.unwrap();
        assert_eq!(
            progress(&lib, "A.mkv").await,
            Some((7200, Some(7200), true))
        );
        assert_eq!(
            progress(&lib, "B.mkv").await,
            Some((7300, Some(7300), true))
        );
        assert_eq!(progress(&lib, "C.mkv").await, Some((60, Some(7200), false)));
        assert_eq!(progress(&lib, "D.mkv").await, Some((0, None, true)));

        set_watched(&lib.ctx.pool, &ids, false).await.unwrap();
        for file in ["A.mkv", "B.mkv", "D.mkv"] {
            assert_eq!(progress(&lib, file).await, None);
        }
        assert!(progress(&lib, "C.mkv").await.is_some());
    }

    #[tokio::test]
    async fn marking_twelve_leads_to_thirteen() {
        let files: Vec<_> = (1..=14)
            .map(|n| format!("Naruto/Naruto S01E{n:02}.mkv"))
            .collect();
        let lib = library_with(&files.iter().map(|file| &**file).collect::<Vec<_>>()).await;
        let mut ids = vec![];
        for n in 1..=12 {
            ids.push(id_of(&lib, &stored(&format!("S01E{n:02}"))).await);
        }
        set_watched(&lib.ctx.pool, &ids, true).await.unwrap();
        assert_eq!(code(&open(&lib, None, true).await.unwrap()), "S01E13");
        assert_eq!(started(&lib).await, ["Naruto 1x13"]);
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
