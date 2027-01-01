//! What is in a series, and which episode comes next.

use std::{collections::HashMap, ops::RangeInclusive};

use serde::{Deserialize, Serialize};
use sqlx::{SqlitePool, types::Json};

use crate::{
    db::begin_write,
    episode::read_known,
    error::{AppError, AppResult},
    metadata::{move_to_title, queue_if_unknown},
    movies::Kind,
    playback::PEEK_SEC,
    scanner::{add_title, film_of_file, find_series},
};

/// One episode with all its files, or one extra.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Episode {
    /// 0 holds the specials. `None` for most extras.
    pub season: Option<i64>,
    /// `None` for an extra.
    pub number: Option<i64>,
    /// The last one, when a file holds more than one.
    pub number_end: Option<i64>,
    pub title: Option<String>,
    pub synopsis: Option<String>,
    /// Best file first, as in `MovieDetail.files`.
    pub file_ids: Vec<String>,
    /// Of the best file.
    pub status: String,
    /// Of the file watched last. `None` when the episode was never played.
    pub position_sec: Option<i64>,
    pub duration_sec: Option<i64>,
    /// One finished file is enough.
    pub completed: bool,
    pub last_watched_at: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EpisodeNumber {
    /// 0 holds the specials.
    pub season: i64,
    pub number: i64,
    /// The last one, when a file holds more than one.
    pub number_end: Option<i64>,
}

impl Episode {
    /// `None` for an extra.
    pub fn place(&self) -> Option<EpisodeNumber> {
        Some(EpisodeNumber {
            season: self.season?,
            number: self.number?,
            number_end: self.number_end,
        })
    }

    /// No file of it is left, as far as the last scan could tell.
    pub fn is_missing(&self) -> bool {
        self.status == "missing"
    }

    /// Neither a special nor an extra.
    pub fn is_regular(&self) -> bool {
        self.season >= Some(1) && self.number.is_some()
    }
}

/// The episodes of these series, by series: seasons first, then specials, then extras by file
/// name. Files of removed folders are left out. `texts` asks for titles and synopses: many series
/// have a lot of them.
pub async fn episodes(
    pool: &SqlitePool,
    movie_ids: &[&str],
    texts: bool,
) -> AppResult<HashMap<String, Vec<Episode>>> {
    // Files of one episode come one after another, the best first, as in `MovieDetail.files`.
    // One row per series, its files as JSON: a row per file is slow on a full list.
    let found: Vec<(String, Json<Vec<EpisodeFile>>)> = sqlx::query_as(
        "SELECT m.id, json_group_array(json_array(
            f.id, f.season, f.episode, f.episode_end, e.title, e.synopsis, f.status, p.position_sec,
            coalesce(p.duration_sec, f.duration), json(iif(p.completed, 'true', 'false')), p.last_watched_at
         ) ORDER BY f.episode IS NULL, iif(f.episode IS NULL, f.file_name, NULL),
            f.season = 0, f.season, f.episode, f.episode_end,
            CASE f.status WHEN 'available' THEN 0 WHEN 'offline' THEN 1 ELSE 2 END,
            f.width * f.height DESC NULLS LAST, f.file_name)
         FROM movie m JOIN media_file f ON f.movie_id = m.id
         JOIN library_folder lf ON lf.id = f.library_folder_id
         LEFT JOIN episode e ON ?2 AND e.movie_id = m.id AND e.season = f.season AND e.number = f.episode
         LEFT JOIN watch_progress p ON p.media_file_id = f.id
         WHERE m.id IN (SELECT value FROM json_each(?1)) AND m.kind = 'series' AND lf.removed_at IS NULL
         GROUP BY m.id",
    )
    .bind(Json(movie_ids))
    .bind(texts)
    .fetch_all(pool)
    .await?;

    Ok(found
        .into_iter()
        .map(|(id, Json(files))| (id, by_episode(files)))
        .collect())
}

fn by_episode(files: Vec<EpisodeFile>) -> Vec<Episode> {
    let mut list = Vec::<Episode>::new();
    for file in files {
        let same = list.last_mut().filter(|last| {
            file.number.is_some()
                && (last.season, last.number, last.number_end)
                    == (file.season, file.number, file.number_end)
        });
        let Some(episode) = same else {
            list.push(Episode {
                season: file.season,
                number: file.number,
                number_end: file.number_end,
                title: file.title,
                synopsis: file.synopsis,
                file_ids: vec![file.id],
                status: file.status,
                position_sec: file.position_sec,
                duration_sec: file.duration_sec,
                completed: file.completed,
                last_watched_at: file.last_watched_at,
            });
            continue;
        };
        episode.file_ids.push(file.id);
        episode.completed |= file.completed;
        if file.last_watched_at > episode.last_watched_at {
            episode.position_sec = file.position_sec;
            episode.duration_sec = file.duration_sec;
            episode.last_watched_at = file.last_watched_at;
        }
    }
    list
}

/// Fields in the order of the JSON array.
#[derive(Deserialize)]
struct EpisodeFile {
    id: String,
    season: Option<i64>,
    number: Option<i64>,
    number_end: Option<i64>,
    title: Option<String>,
    synopsis: Option<String>,
    status: String,
    position_sec: Option<i64>,
    duration_sec: Option<i64>,
    completed: bool,
    last_watched_at: Option<String>,
}

/// The episodes before and after this one that can be played. Seasons follow each other; specials
/// and extras each keep to themselves.
pub fn neighbors(episodes: &[Episode], index: usize) -> (Option<&Episode>, Option<&Episode>) {
    let line = |episode: &Episode| (episode.is_regular(), episode.number.is_some());
    let fits =
        |episode: &&Episode| line(episode) == line(&episodes[index]) && !episode.is_missing();
    (
        episodes[..index].iter().rfind(fits),
        episodes[index + 1..].iter().find(fits),
    )
}

/// The episode that Play starts, as an index: the one watched last while it is not finished, else
/// the next one that is not. A peek does not count as watched. Takes episodes in order. Specials
/// and extras only count when nothing else is left, and a missing file is passed over.
pub fn next_up(episodes: &[Episode]) -> Option<usize> {
    let of = |wanted: fn(&Episode) -> bool| -> Vec<usize> {
        (0..episodes.len())
            .filter(|i| wanted(&episodes[*i]))
            .collect()
    };
    let playable = |i: &usize| !episodes[*i].is_missing();
    let line = [
        of(Episode::is_regular),
        of(|e| e.number.is_some()),
        of(|_| true),
    ]
    .into_iter()
    .find(|line| line.iter().any(playable))
    .unwrap_or_else(|| of(|_| true));
    let open = |i: &usize| playable(i) && !episodes[*i].completed;

    // The later episode wins when a whole season was marked at once.
    let last = (0..line.len())
        .filter(|at| {
            let episode = &episodes[line[*at]];
            episode.completed || episode.position_sec >= Some(PEEK_SEC)
        })
        .max_by_key(|at| &episodes[line[*at]].last_watched_at);
    let (before, after) = line.split_at(last.unwrap_or(0));
    after
        .iter()
        .chain(before)
        .find(|i| open(i))
        .or_else(|| line.iter().find(|i| playable(i)))
        .or(line.first())
        .copied()
}

/// Where the user puts files.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Target {
    SeriesId(String),
    NewTitle(String),
}

/// Puts files into a series, numbered from `first` in the order given, and keeps scans and lookups
/// from moving them. Files that are one episode now stay one. Returns the series, and the pictures
/// nothing shows any more.
pub async fn place_episodes(
    pool: &SqlitePool,
    media_ids: &[String],
    target: Target,
    season: i64,
    first: i64,
) -> AppResult<(String, Vec<String>)> {
    if !PLACES.contains(&season) || !PLACES.contains(&first) {
        return Err(refused("This season or number cannot be right"));
    }
    let mut tx = begin_write(pool).await?;
    let files: Vec<PlacedFile> = sqlx::query_as(
        "SELECT f.id, f.movie_id, m.kind, f.rel_path, f.season, f.episode, f.episode_end
         FROM json_each(?) wanted JOIN media_file f ON f.id = wanted.value JOIN movie m ON m.id = f.movie_id
         ORDER BY wanted.key",
    )
    .bind(Json(media_ids))
    .fetch_all(&mut *tx)
    .await?;
    if files.is_empty() || files.len() != media_ids.len() {
        return Err(refused("These files are not in the library"));
    }
    let series = match target {
        Target::SeriesId(id) => {
            sqlx::query_scalar("SELECT id FROM movie WHERE id = ? AND kind = 'series'")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or_else(|| refused("This series is not in the library"))?
        }
        Target::NewTitle(title) => {
            let title = title.trim();
            if title.is_empty() {
                return Err(refused("The title is empty"));
            }
            match find_series(&mut tx, title, None).await? {
                Some(id) => id,
                None => add_title(&mut tx, Kind::Series, title, None, None).await?,
            }
        }
    };
    let mut numbers = HashMap::new();
    for file in files {
        let next = first + numbers.len() as i64;
        let number = *numbers.entry(file.episode()).or_insert(next);
        sqlx::query(
            "UPDATE media_file SET season = ?, episode = ?, episode_end = NULL, placement_locked = 1
             WHERE id = ?",
        )
        .bind(season)
        .bind(number)
        .bind(file.id)
        .execute(&mut *tx)
        .await?;
    }
    let unused = move_to_title(&mut tx, media_ids, &series).await?;
    queue_if_unknown(&mut tx, &series).await?;
    tx.commit().await?;
    Ok((series, unused))
}

/// Takes a file out of its series, as a film named after the file. Scans leave it there. Returns
/// the film, and the pictures nothing shows any more.
pub async fn make_film(pool: &SqlitePool, media_id: &str) -> AppResult<(String, Vec<String>)> {
    let mut tx = begin_write(pool).await?;
    let (current, kind, rel_path, duration): (String, Kind, String, Option<i64>) = sqlx::query_as(
        "SELECT f.movie_id, m.kind, f.rel_path, f.duration FROM media_file f JOIN movie m ON m.id = f.movie_id
         WHERE f.id = ?",
    )
    .bind(media_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| refused("This file is not in the library"))?;
    if kind == Kind::Movie {
        return Ok((current, vec![]));
    }
    sqlx::query(
        "UPDATE media_file SET season = NULL, episode = NULL, episode_end = NULL, placement_locked = 1
         WHERE id = ?",
    )
    .bind(media_id)
    .execute(&mut *tx)
    .await?;
    let film = film_of_file(&mut tx, &rel_path, duration).await?;
    let unused = move_to_title(&mut tx, &[media_id.to_owned()], &film).await?;
    tx.commit().await?;
    Ok((film, unused))
}

/// Seasons and numbers a user can mean. Leaves room to count on.
pub(crate) const PLACES: RangeInclusive<i64> = 0..=99_999;

#[derive(sqlx::FromRow)]
struct PlacedFile {
    id: String,
    movie_id: String,
    kind: Kind,
    rel_path: String,
    season: Option<i64>,
    episode: Option<i64>,
    episode_end: Option<i64>,
}

impl PlacedFile {
    /// The same for files that are one episode, or versions of one film. Every extra is its own.
    fn episode(&self) -> (String, [Option<i64>; 3]) {
        let title = self.movie_id.clone();
        match self.kind {
            Kind::Series if self.episode.is_none() => (self.id.clone(), [None; 3]),
            Kind::Series => (title, [self.season, self.episode, self.episode_end]),
            // Episodes with a year in their name can sit in one film.
            Kind::Movie => {
                let name = read_known(&self.rel_path);
                let number = name.map(|name| [name.season, name.episode, name.episode_end]);
                (title, number.unwrap_or_default())
            }
        }
    }
}

fn refused(message: &str) -> AppError {
    AppError::Known {
        code: "PLACEMENT_INVALID",
        message: message.into(),
    }
}

pub mod commands {
    use tauri::{AppHandle, State};

    use super::Target;
    use crate::{
        error::AppResult,
        metadata::{self, Metadata},
    };

    /// Deletes the pictures nothing shows any more, and has TMDB asked about the title.
    fn done(
        app: &AppHandle,
        metadata: &Metadata,
        (title, unused): (String, Vec<String>),
    ) -> String {
        for picture in unused {
            metadata.artwork.remove_custom(&picture);
        }
        metadata::commands::wake(app);
        title
    }

    #[tauri::command]
    pub async fn place_episodes(
        app: AppHandle,
        metadata: State<'_, Metadata>,
        media_ids: Vec<String>,
        target: Target,
        season: i64,
        first: i64,
    ) -> AppResult<String> {
        let placed =
            super::place_episodes(&metadata.pool, &media_ids, target, season, first).await?;
        Ok(done(&app, &metadata, placed))
    }

    #[tauri::command]
    pub async fn make_film(
        app: AppHandle,
        metadata: State<'_, Metadata>,
        media_id: String,
    ) -> AppResult<String> {
        let made = super::make_film(&metadata.pool, &media_id).await?;
        Ok(done(&app, &metadata, made))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        db::test_pool,
        scanner::tests::{Library, change, library as scan_library, placed},
    };

    /// Series `s` and `t` and film `film`, in folder `f`. Folder `gone` was removed. A file is
    /// `id movie folder season episode end status width`.
    async fn library(files: &[&str]) -> SqlitePool {
        let pool = test_pool().await;
        sqlx::raw_sql(
            "INSERT INTO library_folder (id, name, volume_id, rel_path, last_known_path, removed_at) VALUES
                ('f', 'Series', 'AAAA0001', 'Series', 'E:\\Series', NULL),
                ('gone', 'Old', 'AAAA0001', 'Old', 'E:\\Old', '2026-01-01T00:00:00.000Z');
             INSERT INTO movie (id, title, kind, created_at, updated_at) VALUES
                ('s', 'S', 'series', '', ''), ('t', 'T', 'series', '', ''), ('film', 'Film', 'movie', '', '')",
        )
        .execute(&pool)
        .await
        .unwrap();
        for file in files {
            let part: Vec<_> = file.split(' ').collect();
            let number = |at: usize| part[at].parse::<i64>().ok();
            sqlx::query(
                "INSERT INTO media_file (id, movie_id, library_folder_id, rel_path, file_name, file_size, modified_at,
                    season, episode, episode_end, status, width, height, duration)
                 VALUES (?1, ?2, ?3, ?1, ?1, 1, '', ?4, ?5, ?6, ?7, ?8, 1000, 1400)",
            )
            .bind(part[0])
            .bind(part[1])
            .bind(part[2])
            .bind(number(3))
            .bind(number(4))
            .bind(number(5))
            .bind(part[6])
            .bind(number(7))
            .execute(&pool)
            .await
            .unwrap();
        }
        pool
    }

    async fn of_s(pool: &SqlitePool) -> Vec<Episode> {
        episodes(pool, &["s"], true)
            .await
            .unwrap()
            .remove("s")
            .unwrap()
    }

    #[tokio::test]
    async fn episodes_are_in_order() {
        let pool = library(&[
            "song-b s f - - - available 1920",
            "ova s f 0 - - available 1920",
            "special s f 0 1 - available 1920",
            "e10 s f 1 10 - available 1920",
            "e2 s f 1 2 3 available 1920",
            "next s f 2 1 - available 1920",
            "song-a s f - - - available 1920",
            "other t f 1 1 - available 1920",
            "film film f - - - available 1920",
        ])
        .await;
        let ids: Vec<_> = of_s(&pool)
            .await
            .into_iter()
            .flat_map(|e| e.file_ids)
            .collect();
        assert_eq!(
            ids,
            ["e2", "e10", "next", "special", "ova", "song-a", "song-b"]
        );

        let both = episodes(&pool, &["s", "t", "film"], true).await.unwrap();
        assert_eq!((both.len(), both["s"].len(), both["t"].len()), (2, 7, 1));
        assert!(episodes(&pool, &["film"], true).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn two_qualities_are_one_episode() {
        let pool = library(&[
            "hd s f 1 1 - available 1280",
            "4k-away s f 1 1 - offline 3840",
            "fhd s f 1 1 - available 1920",
        ])
        .await;
        sqlx::raw_sql(
            "INSERT INTO episode VALUES ('s', 1, 1, 'Awal', 'Cerita');
             INSERT INTO watch_progress (media_file_id, position_sec, duration_sec, completed, last_watched_at)
             VALUES ('4k-away', 1390, 1400, 1, '2026-01-01'), ('hd', 60, 1380, 0, '2026-01-02')",
        )
        .execute(&pool)
        .await
        .unwrap();
        let expected = Episode {
            season: Some(1),
            number: Some(1),
            number_end: None,
            title: Some("Awal".into()),
            synopsis: Some("Cerita".into()),
            file_ids: vec!["fhd".into(), "hd".into(), "4k-away".into()],
            status: "available".into(),
            position_sec: Some(60),
            duration_sec: Some(1380),
            completed: true,
            last_watched_at: Some("2026-01-02".into()),
        };
        assert_eq!(of_s(&pool).await, [expected]);
    }

    #[tokio::test]
    async fn files_of_removed_folders_are_left_out() {
        let pool = library(&[
            "here s f 1 1 - offline 1920",
            "copy s gone 1 1 - available 1920",
            "only s gone 1 2 - available 1920",
        ])
        .await;
        let found = of_s(&pool).await;
        assert_eq!(found.len(), 1);
        assert_eq!(
            (&*found[0].status, &*found[0].file_ids),
            ("offline", &["here".to_owned()][..])
        );
        // Never played, so the length is that of the file.
        assert_eq!(
            (found[0].position_sec, found[0].duration_sec),
            (None, Some(1400))
        );
    }

    /// A scanned library with these files.
    async fn scanned(files: &[&str]) -> Library {
        let lib = scan_library().await;
        for file in files {
            lib.write(&format!("{file}.mkv"));
        }
        lib.scan().await;
        lib
    }

    /// The ids of these files, in this order.
    async fn ids(lib: &Library, files: &[&str]) -> Vec<String> {
        let mut ids = Vec::new();
        for file in files {
            let id = sqlx::query_scalar("SELECT id FROM media_file WHERE rel_path = ? || '.mkv'");
            ids.push(id.bind(file).fetch_one(&lib.ctx.pool).await.unwrap());
        }
        ids
    }

    async fn series_called(lib: &Library, title: &str) -> Target {
        let id = sqlx::query_scalar("SELECT id FROM movie WHERE title = ? AND kind = 'series'");
        Target::SeriesId(id.bind(title).fetch_one(&lib.ctx.pool).await.unwrap())
    }

    /// Places files and tells where everything is. A scan right after must not change it.
    async fn place(
        lib: &Library,
        files: &[&str],
        target: Target,
        season: i64,
        first: i64,
    ) -> Vec<String> {
        let files = ids(lib, files).await;
        place_episodes(&lib.ctx.pool, &files, target, season, first)
            .await
            .unwrap();
        let after = placed(lib).await;
        lib.scan().await;
        assert_eq!(placed(lib).await, after, "changed by a scan");
        after
    }

    #[tokio::test]
    async fn shifts_a_run_of_episodes() {
        let names: Vec<_> = (23..=36).map(|n| format!("Judul - {n}")).collect();
        let names: Vec<_> = names.iter().map(|name| &**name).collect();
        let lib = scanned(&names).await;
        let judul = series_called(&lib, "Judul").await;
        let expected: Vec<_> = (23..=36)
            .map(|n| match n {
                ..25 => format!("Judul S1 E{n} < Judul - {n}.mkv"),
                _ => format!("Judul S2 E{} < Judul - {n}.mkv", n - 24),
            })
            .collect();
        assert_eq!(place(&lib, &names[2..], judul, 2, 1).await, expected);
        let locked: i64 =
            sqlx::query_scalar("SELECT count(*) FROM media_file WHERE placement_locked")
                .fetch_one(&lib.ctx.pool)
                .await
                .unwrap();
        assert_eq!(locked, 12);
    }

    #[tokio::test]
    async fn two_qualities_keep_one_number() {
        let files = [
            "Judul S01E01 720p",
            "Judul S01E02-E03",
            "Judul S01E01 1080p",
            "Judul - NCOP1",
            "Judul - NCOP2",
        ];
        let lib = scanned(&files).await;
        let judul = series_called(&lib, "Judul").await;
        assert_eq!(
            place(&lib, &files, judul, 0, 5).await,
            [
                "Judul S0 E7 < Judul - NCOP1.mkv",
                "Judul S0 E8 < Judul - NCOP2.mkv",
                "Judul S0 E5 < Judul S01E01 1080p.mkv",
                "Judul S0 E5 < Judul S01E01 720p.mkv",
                "Judul S0 E6 < Judul S01E02-E03.mkv",
            ]
        );
    }

    #[tokio::test]
    async fn versions_of_a_film_keep_one_number() {
        let files = ["Laut (2019) 1080p", "Laut (2019) 720p"];
        let lib = scanned(&files).await;
        let new = Target::NewTitle("Laut".into());
        assert_eq!(
            place(&lib, &files, new, 1, 1).await,
            [
                "Laut S1 E1 < Laut (2019) 1080p.mkv",
                "Laut S1 E1 < Laut (2019) 720p.mkv"
            ]
        );
    }

    #[tokio::test]
    async fn episodes_that_merged_into_a_film_get_their_own_numbers() {
        let files = ["Judul.2019.S01E01", "Judul.2019.S01E02"];
        let lib = scanned(&files).await;
        change(
            &lib,
            "UPDATE movie SET kind = 'movie', match_state = 'matched';
             UPDATE media_file SET season = NULL, episode = NULL",
        )
        .await;
        let new = Target::NewTitle("Judul".into());
        assert_eq!(
            place(&lib, &files, new, 1, 1).await,
            [
                "Judul S1 E1 < Judul.2019.S01E01.mkv",
                "Judul S1 E2 < Judul.2019.S01E02.mkv"
            ]
        );
    }

    #[tokio::test]
    async fn film_joins_a_series() {
        let lib = scanned(&["Judul S01E01", "Judul Istimewa"]).await;
        change(
            &lib,
            "UPDATE movie SET favorited_at = '2026', poster_path = 'mine.jpg', match_state = 'matched'
             WHERE kind = 'movie';
             UPDATE movie SET match_state = 'matched' WHERE kind = 'series';
             INSERT INTO watch_progress (media_file_id, position_sec, last_watched_at)
             SELECT f.id, 600, '2026' FROM media_file f JOIN movie m ON m.id = f.movie_id WHERE m.kind = 'movie'",
        )
        .await;
        let judul = series_called(&lib, "Judul").await;
        let files = ids(&lib, &["Judul Istimewa"]).await;
        let (series, unused) = place_episodes(&lib.ctx.pool, &files, judul, 0, 1)
            .await
            .unwrap();
        assert_eq!(unused, ["mine.jpg"]);
        assert_eq!(
            placed(&lib).await,
            [
                "Judul S0 E1 < Judul Istimewa.mkv",
                "Judul S1 E1 < Judul S01E01.mkv"
            ]
        );
        // The film is gone, and TMDB is asked about its place in the series.
        let titles: Vec<(String, Option<String>, String)> =
            sqlx::query_as("SELECT id, favorited_at, match_state FROM movie")
                .fetch_all(&lib.ctx.pool)
                .await
                .unwrap();
        assert_eq!(
            titles,
            [(series.clone(), Some("2026".into()), "pending".into())]
        );
        let special = &episodes(&lib.ctx.pool, &[&series], true).await.unwrap()[&series][1];
        assert_eq!(special.position_sec, Some(600));
    }

    #[tokio::test]
    async fn new_series_from_a_title() {
        let lib = scanned(&["Satu", "Dua", "Tiga"]).await;
        let new = |title: &str| Target::NewTitle(title.into());
        place(&lib, &["Satu", "Dua"], new("  Kota Hujan "), 1, 1).await;
        // The same title again is the same series.
        assert_eq!(
            place(&lib, &["Tiga"], new("kota hujan"), 2, 1).await,
            [
                "Kota Hujan S1 E2 < Dua.mkv",
                "Kota Hujan S1 E1 < Satu.mkv",
                "Kota Hujan S2 E1 < Tiga.mkv"
            ]
        );
        let found: (i64, String) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM movie_fts WHERE movie_fts MATCH 'hujan'), match_state FROM movie",
        )
        .fetch_one(&lib.ctx.pool)
        .await
        .unwrap();
        assert_eq!(found, (1, "pending".into()));
    }

    #[tokio::test]
    async fn episode_becomes_a_film() {
        let lib = scanned(&["Judul - 01", "Judul - 02", "Judul - 03"]).await;
        change(
            &lib,
            "UPDATE movie SET favorited_at = '2026';
             INSERT INTO watch_progress (media_file_id, position_sec, last_watched_at) SELECT id, 600, '2026' FROM media_file",
        )
        .await;
        let id = &ids(&lib, &["Judul - 03"]).await[0];
        let (film, _) = make_film(&lib.ctx.pool, id).await.unwrap();
        let expected = [
            "Judul S1 E1 < Judul - 01.mkv",
            "Judul S1 E2 < Judul - 02.mkv",
            "film Judul - 03 < Judul - 03.mkv",
        ];
        assert_eq!(placed(&lib).await, expected);
        // Not pulled back in, also not by the next episode.
        lib.write("Judul - 04.mkv");
        lib.scan().await;
        assert_eq!(placed(&lib).await[..3], expected);
        // The series is still the favorite, and the film is looked up as one.
        let found: (Option<String>, String, Option<i64>, i64) = sqlx::query_as(
            "SELECT m.favorited_at, m.match_state, m.runtime, p.position_sec
             FROM movie m JOIN media_file f ON f.movie_id = m.id JOIN watch_progress p ON p.media_file_id = f.id
             WHERE m.id = ?",
        )
        .bind(&film)
        .fetch_one(&lib.ctx.pool)
        .await
        .unwrap();
        assert_eq!(found, (None, "pending".into(), Some(120), 600));
        // Asked twice, it is the same film.
        assert_eq!(make_film(&lib.ctx.pool, id).await.unwrap(), (film, vec![]));
    }

    #[tokio::test]
    async fn last_episode_leaves_no_empty_series() {
        let lib = scanned(&["Judul S01E01"]).await;
        change(
            &lib,
            "UPDATE movie SET watchlisted_at = '2026', poster_path = 'mine.jpg'",
        )
        .await;
        let id = &ids(&lib, &["Judul S01E01"]).await[0];
        let (film, unused) = make_film(&lib.ctx.pool, id).await.unwrap();
        assert_eq!(unused, ["mine.jpg"]);
        let titles: Vec<(String, String, Option<String>)> =
            sqlx::query_as("SELECT id, kind, watchlisted_at FROM movie")
                .fetch_all(&lib.ctx.pool)
                .await
                .unwrap();
        assert_eq!(titles, [(film, "movie".into(), Some("2026".into()))]);
    }

    #[tokio::test]
    async fn bad_placement_is_refused() {
        let lib = scanned(&["Judul S01E01", "Film"]).await;
        let film: String = sqlx::query_scalar("SELECT id FROM movie WHERE kind = 'movie'")
            .fetch_one(&lib.ctx.pool)
            .await
            .unwrap();
        let judul = series_called(&lib, "Judul").await;
        let new = Target::NewTitle("Baru".into());
        let before = placed(&lib).await;
        let good = ids(&lib, &["Film", "Judul S01E01"]).await;
        let unknown = vec![good[0].clone(), "unknown".into()];
        for (case, files, target, season, first) in [
            ("empty title", &good, Target::NewTitle(" ".into()), 1, 1),
            ("season below 0", &good, judul.clone(), -1, 1),
            ("number below 0", &good, judul.clone(), 1, -1),
            ("huge number", &good, judul.clone(), 1, i64::MAX),
            ("unknown file", &unknown, new.clone(), 1, 1),
            ("no files", &vec![], new, 1, 1),
            ("unknown series", &good, Target::SeriesId("x".into()), 1, 1),
            ("a film", &good, Target::SeriesId(film), 1, 1),
        ] {
            let error = place_episodes(&lib.ctx.pool, files, target, season, first)
                .await
                .unwrap_err();
            assert_eq!(error.code(), "PLACEMENT_INVALID", "{case}");
            assert_eq!(placed(&lib).await, before, "{case}");
        }
        let error = make_film(&lib.ctx.pool, "unknown").await.unwrap_err();
        assert_eq!(error.code(), "PLACEMENT_INVALID");
        let titles: i64 = sqlx::query_scalar("SELECT count(*) FROM movie")
            .fetch_one(&lib.ctx.pool)
            .await
            .unwrap();
        assert_eq!(titles, 2);
    }

    /// `1x02` with marks behind it: `w` watched, `p` only a peek, `d` done, `m` missing, `o` offline.
    /// A digit after `w`, `p` or `d` tells when. `x` alone is an extra.
    fn episode(text: &str) -> Episode {
        let mut parts = text.split(' ');
        let name = parts.next().unwrap();
        let (season, number) = name.split_once('x').unwrap();
        let mut episode = Episode {
            season: season.parse().ok(),
            number: number.parse().ok(),
            status: "available".into(),
            ..Episode::default()
        };
        for mark in parts {
            match &mark[..1] {
                "m" => episode.status = "missing".into(),
                "o" => episode.status = "offline".into(),
                kind => {
                    episode.completed = kind == "d";
                    episode.position_sec = Some(if kind == "p" { 29 } else { 600 });
                    episode.last_watched_at = Some(mark[1..].into());
                }
            }
        }
        episode
    }

    #[test]
    fn next_up_follows_what_was_watched() {
        for (case, episodes, expected) in [
            ("nothing watched", vec!["1x1", "1x2", "0x1"], Some("1x1")),
            (
                "started",
                vec!["1x1 d1", "1x2", "1x3 w2", "1x4"],
                Some("1x3"),
            ),
            ("finished", vec!["1x1", "1x2", "1x3 d1", "1x4"], Some("1x4")),
            (
                "season finished",
                vec!["1x11", "1x12 d1", "2x1", "0x1"],
                Some("2x1"),
            ),
            (
                "next one is done already",
                vec!["1x3 d2", "1x4 d1", "1x5"],
                Some("1x5"),
            ),
            (
                "special watched last",
                vec!["1x1", "1x2 d1", "1x3", "0x1 w2"],
                Some("1x3"),
            ),
            (
                "next one is missing",
                vec!["1x3 d1", "1x4 m", "1x5"],
                Some("1x5"),
            ),
            (
                "next one is offline",
                vec!["1x3 d1", "1x4 o", "1x5"],
                Some("1x4"),
            ),
            (
                "started one is missing",
                vec!["1x1", "1x2 w1 m", "1x3"],
                Some("1x3"),
            ),
            ("all done", vec!["1x1 d1", "1x2 d2", "0x1"], Some("1x1")),
            (
                "last one done, first ones not",
                vec!["1x1 d1", "1x2", "1x3 d2"],
                Some("1x2"),
            ),
            (
                "marked at the same time",
                vec!["1x1 d1", "1x2 d1", "1x3"],
                Some("1x3"),
            ),
            ("only extras", vec!["x", "x"], Some("x")),
            ("only specials", vec!["0x1 d1", "0x2", "x"], Some("0x2")),
            (
                "peek at another one",
                vec!["1x1 p2", "1x2", "1x3 w1"],
                Some("1x3"),
            ),
            ("only a peek", vec!["1x1", "1x2", "1x3 p1"], Some("1x1")),
            ("only specials left", vec!["1x1 m", "0x1"], Some("0x1")),
            ("all missing", vec!["1x1 m", "1x2 m"], Some("1x1")),
            ("empty", vec![], None),
        ] {
            let list: Vec<_> = episodes.iter().map(|text| episode(text)).collect();
            let found = next_up(&list).map(|index| episodes[index].split(' ').next().unwrap());
            assert_eq!(found, expected, "{case}");
        }
    }
}
