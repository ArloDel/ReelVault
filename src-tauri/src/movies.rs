use std::collections::HashMap;

use chrono::{SecondsFormat, TimeDelta, Utc};
use futures_util::future::try_join;
use serde::{Deserialize, Serialize};
use sqlx::{SqlitePool, types::Json};

use crate::{
    error::{AppError, AppResult},
    library::text,
    series::{Episode, EpisodeNumber, episodes, next_up},
    volume::{Volumes, resolve},
};

/// What to list. Everything left out means no limit on it.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MovieQuery {
    /// Words to find in title, year, genre, director, and cast. Every word must match.
    pub text: String,
    /// Films with at least one of these genres.
    pub genre_ids: Vec<String>,
    pub year_min: Option<i64>,
    pub year_max: Option<i64>,
    pub rating_min: Option<f64>,
    /// Minutes.
    pub runtime_min: Option<i64>,
    pub runtime_max: Option<i64>,
    pub resolution: Option<Resolution>,
    pub favorites: bool,
    pub watchlist: bool,
    /// Films played at least once, however long ago.
    pub recently_watched: bool,
    /// Films added in the last 30 days.
    pub recently_added: bool,
    /// Films the lookup could not settle: several results fit, or none.
    pub needs_review: bool,
    /// Films or series only.
    pub kind: Option<Kind>,
    pub sort: Sort,
    /// `None` returns every film.
    pub limit: Option<i64>,
    pub offset: i64,
}

/// What a row in `movie` is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(rename_all = "lowercase")]
pub enum Kind {
    Movie,
    Series,
}

#[derive(Debug, Clone, Copy, Deserialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(rename_all = "lowercase")]
pub enum Resolution {
    Sd,
    Hd,
    Fhd,
    Uhd,
}

/// Films without the value come last. Ties go by title.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sort {
    #[default]
    TitleAsc,
    TitleDesc,
    AddedDesc,
    AddedAsc,
    YearDesc,
    RatingDesc,
    WatchedDesc,
}

/// `page!` lists the fields in this order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MovieCard {
    pub id: String,
    pub kind: Kind,
    pub title: String,
    pub release_year: Option<i64>,
    /// Minutes.
    pub runtime: Option<i64>,
    pub rating: Option<f64>,
    pub poster_path: Option<String>,
    /// Of the best file: `available`, else `offline`.
    pub status: String,
    /// Of the file watched last. `None` when the film was never played. For a series: of the episode
    /// that is next.
    pub position_sec: Option<i64>,
    pub duration_sec: Option<i64>,
    /// For a series: every regular episode is.
    pub completed: bool,
    pub favorite: bool,
    pub in_watchlist: bool,
    /// Without specials, extras and deleted ones. 0 for a film.
    #[serde(skip_deserializing)]
    pub episode_count: usize,
    #[serde(skip_deserializing)]
    pub watched_count: usize,
    /// An episode was watched to the end. It may be deleted by now.
    #[serde(skip)]
    pub finished_one: bool,
    /// `None` for a film, and for a series with nothing but extras.
    #[serde(skip_deserializing)]
    pub next_episode: Option<EpisodeNumber>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MoviePage {
    pub items: Vec<MovieCard>,
    /// All matches, not only this page.
    pub total: i64,
}

/// `$select`, then the films that match, then `$rest`. `live` holds the files of folders that are
/// still in the library; `best` ranks the best file of each film that has one left, `p` is the
/// progress of the file watched last, which may be deleted by now. Both are gathered once: looking
/// them up per film is slow on a full list.
macro_rules! matching_films {
    ($select:literal $(, $rest:literal)*) => {
        concat!(
            "WITH live AS NOT MATERIALIZED (
                SELECT f.* FROM media_file f JOIN library_folder lf ON lf.id = f.library_folder_id
                WHERE lf.removed_at IS NULL
             ),
             best AS MATERIALIZED (
                SELECT movie_id, min(status = 'offline') AS away
                FROM live WHERE status <> 'missing' GROUP BY movie_id
             ),
             -- SQLite takes the other columns from the row that has the max.
             last AS MATERIALIZED (
                SELECT f.movie_id, w.media_file_id, w.position_sec, coalesce(w.duration_sec, f.duration) AS duration_sec, w.completed,
                    max(w.last_watched_at) AS last_watched_at
                FROM watch_progress w CROSS JOIN live f ON f.id = w.media_file_id GROUP BY f.movie_id
             ) ",
            $select,
            " FROM movie m
             JOIN best ON best.movie_id = m.id
             LEFT JOIN last p ON p.movie_id = m.id
             WHERE (m.hidden_at IS NOT NULL) = ?13
                AND (?1 IS NULL OR m.rowid IN (SELECT rowid FROM movie_fts WHERE movie_fts MATCH ?1))
                AND (?2 = '[]' OR EXISTS (
                    SELECT 1 FROM movie_genre mg
                    WHERE mg.movie_id = m.id AND mg.genre_id IN (SELECT value FROM json_each(?2))
                ))
                AND (?3 IS NULL OR m.release_year >= ?3)
                AND (?4 IS NULL OR m.release_year <= ?4)
                AND (?5 IS NULL OR m.rating >= ?5)
                AND (?6 IS NULL OR m.runtime >= ?6)
                AND (?7 IS NULL OR m.runtime <= ?7)
                -- By the long side too: films are often stored without their black bars.
                AND (?8 IS NULL OR ?8 IN (
                    SELECT CASE
                        WHEN max(f.width, f.height) >= 3200 OR min(f.width, f.height) >= 1800 THEN 'uhd'
                        WHEN max(f.width, f.height) >= 1800 OR min(f.width, f.height) >= 1000 THEN 'fhd'
                        WHEN max(f.width, f.height) >= 1200 OR min(f.width, f.height) >= 700 THEN 'hd'
                        ELSE 'sd' END
                    FROM live f WHERE f.movie_id = m.id AND f.status <> 'missing' AND f.width > 0 AND f.height > 0
                ))
                AND (NOT ?9 OR m.favorited_at IS NOT NULL)
                AND (NOT ?10 OR m.watchlisted_at IS NOT NULL)
                AND (NOT ?11 OR p.media_file_id IS NOT NULL)
                AND (?12 IS NULL OR m.created_at >= ?12)
                AND (NOT ?14 OR m.match_state IN ('needs_review', 'not_found'))
                AND (?15 IS NULL OR m.kind = ?15) "
            $(, $rest)*
        )
    };
}

/// One page of cards, ordered by `$first` and then by title. An order picked inside the query is
/// slow on a full list, and so is a column per field.
macro_rules! page {
    ($first:literal) => {
        matching_films!(
            "SELECT json_array(m.id, m.kind, m.title, m.release_year, m.runtime, m.rating, m.poster_path,
                iif(best.away, 'offline', 'available'),
                p.position_sec, p.duration_sec,
                json(iif(p.completed, 'true', 'false')),
                json(iif(m.favorited_at IS NULL, 'false', 'true')),
                json(iif(m.watchlisted_at IS NULL, 'false', 'true')))",
            "ORDER BY ",
            $first,
            "m.title COLLATE NOCASE, m.release_year, m.id LIMIT ?16 OFFSET ?17"
        )
    };
}

/// Fills `?1` to `?15` of `matching_films!`.
macro_rules! bind_filters {
    ($sql:expr, $query:expr, $hidden:expr) => {
        $sql.bind(search_words(&$query.text))
            .bind(serde_json::json!($query.genre_ids).to_string())
            .bind($query.year_min)
            .bind($query.year_max)
            .bind($query.rating_min)
            .bind($query.runtime_min)
            .bind($query.runtime_max)
            .bind($query.resolution)
            .bind($query.favorites)
            .bind($query.watchlist)
            .bind($query.recently_watched)
            .bind($query.recently_added.then(|| days_ago(30)))
            .bind($hidden)
            .bind($query.needs_review)
            .bind($query.kind)
    };
}

pub async fn get_movies(pool: &SqlitePool, query: &MovieQuery) -> AppResult<MoviePage> {
    find(pool, query, false).await
}

/// Hidden films by title. Those of a removed folder come back with the folder.
pub async fn list_hidden(pool: &SqlitePool) -> AppResult<Vec<MovieCard>> {
    Ok(find(pool, &MovieQuery::default(), true).await?.items)
}

async fn find(pool: &SqlitePool, query: &MovieQuery, hidden: bool) -> AppResult<MoviePage> {
    let page = sqlx::query_scalar(match query.sort {
        Sort::TitleAsc => page!(""),
        Sort::TitleDesc => page!("m.title COLLATE NOCASE DESC, "),
        Sort::AddedDesc => page!("m.created_at DESC, "),
        Sort::AddedAsc => page!("m.created_at, "),
        Sort::YearDesc => page!("m.release_year DESC NULLS LAST, "),
        Sort::RatingDesc => page!("m.rating DESC NULLS LAST, "),
        Sort::WatchedDesc => page!("p.last_watched_at DESC NULLS LAST, "),
    });
    let page = async {
        let cards: Vec<Json<MovieCard>> = bind_filters!(page, query, hidden)
            // SQLite reads a negative limit as none.
            .bind(query.limit.unwrap_or(-1))
            .bind(query.offset)
            .fetch_all(pool)
            .await?;
        Ok(cards.into_iter().map(|Json(card)| card).collect::<Vec<_>>())
    };
    // A full list needs most episodes. Reading them at the same time as the cards is faster than
    // waiting to know which.
    let full = query.limit.is_none() && query.kind != Some(Kind::Movie);
    let (mut items, mut series) = if full {
        try_join(page, every_episode(pool)).await?
    } else {
        (page.await?, HashMap::new())
    };
    let total = if query.limit.is_none() && query.offset == 0 {
        // Nothing was cut off. Counting would find every film a second time.
        items.len() as i64
    } else {
        let count = sqlx::query_scalar(matching_films!("SELECT count(*)"));
        bind_filters!(count, query, hidden).fetch_one(pool).await?
    };
    let shown: Vec<&str> = items
        .iter()
        .filter(|card| card.kind == Kind::Series)
        .map(|card| &*card.id)
        .collect();
    if !full && !shown.is_empty() {
        series = episodes(pool, &shown, false).await?;
    }
    for card in &mut items {
        if let Some(episodes) = series.remove(&card.id) {
            card.show_episodes(&episodes);
        }
    }
    Ok(MoviePage { items, total })
}

/// Of every series, without texts.
async fn every_episode(pool: &SqlitePool) -> AppResult<HashMap<String, Vec<Episode>>> {
    let ids: Vec<String> = sqlx::query_scalar("SELECT id FROM movie WHERE kind = 'series'")
        .fetch_all(pool)
        .await?;
    let ids: Vec<&str> = ids.iter().map(|id| &**id).collect();
    episodes(pool, &ids, false).await
}

impl MovieCard {
    fn show_episodes(&mut self, episodes: &[Episode]) {
        self.finished_one = episodes.iter().any(|e| e.completed);
        let left = || episodes.iter().filter(|e| !e.is_missing());
        let regular: Vec<_> = left().filter(|e| e.is_regular()).collect();
        self.episode_count = regular.len();
        self.watched_count = regular.iter().filter(|e| e.completed).count();
        self.completed = if regular.is_empty() {
            left().all(|e| e.completed)
        } else {
            self.watched_count == self.episode_count
        };
        if let Some(next) = next_up(episodes).map(|index| &episodes[index]) {
            self.position_sec = next.position_sec;
            self.duration_sec = next.duration_sec;
            self.next_episode = next.place();
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct GenreCount {
    pub id: String,
    pub name: String,
    pub movie_count: i64,
}

/// Genres that have a film to show, by name.
pub async fn list_genres(pool: &SqlitePool) -> AppResult<Vec<GenreCount>> {
    Ok(sqlx::query_as(
        // Films first, each checked once. Starting from genres reads them all in random order.
        "WITH shown AS MATERIALIZED (
            SELECT m.id FROM movie m WHERE m.hidden_at IS NULL AND EXISTS (
                SELECT 1 FROM media_file f JOIN library_folder lf ON lf.id = f.library_folder_id
                WHERE f.movie_id = m.id AND lf.removed_at IS NULL AND f.status <> 'missing'
            )
         )
         SELECT g.id, g.name, count(*) AS movie_count
         FROM shown CROSS JOIN movie_genre mg ON mg.movie_id = shown.id JOIN genre g ON g.id = mg.genre_id
         GROUP BY g.id ORDER BY g.name",
    )
    .fetch_all(pool)
    .await?)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Genre {
    pub id: String,
    pub name: String,
}

/// Everything known about one film.
#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct MovieDetail {
    pub id: String,
    pub kind: Kind,
    pub title: String,
    pub original_title: Option<String>,
    pub release_year: Option<i64>,
    pub synopsis: Option<String>,
    /// Minutes.
    pub runtime: Option<i64>,
    pub rating: Option<f64>,
    #[sqlx(json)]
    pub genres: Vec<Genre>,
    #[sqlx(json)]
    pub directors: Vec<String>,
    #[sqlx(json)]
    pub cast: Vec<String>,
    pub poster_path: Option<String>,
    pub backdrop_path: Option<String>,
    pub tmdb_id: Option<String>,
    pub match_state: String,
    /// Fields the user edited, which metadata lookups leave alone.
    #[sqlx(json)]
    pub locked_fields: Vec<String>,
    pub favorite: bool,
    pub in_watchlist: bool,
    pub hidden: bool,
    pub added_at: String,
    /// Playable files first, then the sharpest. Files of removed folders are left out.
    #[sqlx(skip)]
    pub files: Vec<MovieFile>,
    /// Empty for a film.
    #[sqlx(skip)]
    pub episodes: Vec<Episode>,
    /// The one that Play starts.
    #[sqlx(skip)]
    pub next_episode_index: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct MovieFile {
    pub id: String,
    pub folder_id: String,
    /// Current place, or the last known one while the drive is away.
    pub path: String,
    pub file_name: String,
    pub file_size: i64,
    pub modified_at: String,
    pub container: Option<String>,
    pub duration_sec: Option<i64>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub status: String,
    pub probe_error: Option<String>,
    /// `None` when this file was never played.
    pub position_sec: Option<i64>,
    pub completed: bool,
    pub last_watched_at: Option<String>,
}

pub async fn get_detail(
    pool: &SqlitePool,
    volumes: &dyn Volumes,
    movie_id: &str,
) -> AppResult<MovieDetail> {
    // A person is stored as a name, or as an object with a name.
    let mut film: MovieDetail = sqlx::query_as(
        "SELECT m.id, m.kind, m.title, m.original_title, m.release_year, m.synopsis, m.runtime, m.rating,
            (SELECT json_group_array(json_object('id', g.id, 'name', g.name) ORDER BY g.name)
             FROM movie_genre mg JOIN genre g ON g.id = mg.genre_id WHERE mg.movie_id = m.id) AS genres,
            (SELECT json_group_array(CASE j.type WHEN 'object' THEN j.value ->> 'name' ELSE j.value END ORDER BY j.key)
             FROM json_each(m.directors_json) j) AS directors,
            (SELECT json_group_array(CASE j.type WHEN 'object' THEN j.value ->> 'name' ELSE j.value END ORDER BY j.key)
             FROM json_each(m.cast_json) j) AS \"cast\",
            m.poster_path, m.backdrop_path, m.tmdb_id, m.match_state, m.locked_fields_json AS locked_fields,
            m.favorited_at IS NOT NULL AS favorite, m.watchlisted_at IS NOT NULL AS in_watchlist,
            m.hidden_at IS NOT NULL AS hidden, m.created_at AS added_at
         FROM movie m WHERE m.id = ?",
    )
    .bind(movie_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(unknown_movie)?;

    let files: Vec<PlacedFile> = sqlx::query_as(
        "SELECT f.id, f.library_folder_id AS folder_id, f.rel_path AS path, f.file_name, f.file_size, f.modified_at,
            f.container, f.duration AS duration_sec, f.width, f.height, f.video_codec, f.audio_codec, f.status,
            f.probe_error, p.position_sec, coalesce(p.completed, 0) AS completed, p.last_watched_at,
            lf.volume_id, lf.rel_path AS folder_path, lf.last_known_path
         FROM media_file f JOIN library_folder lf ON lf.id = f.library_folder_id
         LEFT JOIN watch_progress p ON p.media_file_id = f.id
         WHERE f.movie_id = ? AND lf.removed_at IS NULL
         ORDER BY CASE f.status WHEN 'available' THEN 0 WHEN 'offline' THEN 1 ELSE 2 END,
            f.width * f.height DESC NULLS LAST, f.file_name",
    )
    .bind(movie_id)
    .fetch_all(pool)
    .await?;
    for PlacedFile {
        mut file,
        volume_id,
        folder_path,
        last_known_path,
    } in files
    {
        let folder = resolve(volumes, &volume_id, &folder_path).unwrap_or(last_known_path.into());
        file.path = text(&folder.join(&file.path))?.to_owned();
        film.files.push(file);
    }
    // The best come first, so a deleted file in front means that nothing is left.
    if film.files.first().is_some_and(|f| f.status != "missing") {
        film.files.retain(|f| f.status != "missing");
    }
    film.episodes = episodes(pool, &[movie_id], true)
        .await?
        .remove(movie_id)
        .unwrap_or_default();
    film.next_episode_index = next_up(&film.episodes);
    // What was watched tells which one is next, so deleted ones only go now.
    if film.episodes.iter().any(|e| !e.is_missing()) {
        film.next_episode_index = film.next_episode_index.map(|next| {
            film.episodes[..next]
                .iter()
                .filter(|e| !e.is_missing())
                .count()
        });
        film.episodes.retain(|e| !e.is_missing());
    }
    Ok(film)
}

/// A file with what is needed to find its folder. Its `path` is still relative to that folder.
#[derive(sqlx::FromRow)]
struct PlacedFile {
    #[sqlx(flatten)]
    file: MovieFile,
    volume_id: String,
    folder_path: String,
    last_known_path: String,
}

pub async fn set_favorite(pool: &SqlitePool, movie_id: &str, value: bool) -> AppResult<()> {
    mark(
        pool,
        "UPDATE movie SET favorited_at = iif(?2, coalesce(favorited_at, ?3), NULL) WHERE id = ?1",
        movie_id,
        value,
    )
    .await
}

pub async fn set_watchlist(pool: &SqlitePool, movie_id: &str, value: bool) -> AppResult<()> {
    mark(pool, "UPDATE movie SET watchlisted_at = iif(?2, coalesce(watchlisted_at, ?3), NULL) WHERE id = ?1", movie_id, value).await
}

/// A hidden film leaves every list. Its files and watch progress stay.
pub async fn set_hidden(pool: &SqlitePool, movie_id: &str, value: bool) -> AppResult<()> {
    mark(
        pool,
        "UPDATE movie SET hidden_at = iif(?2, coalesce(hidden_at, ?3), NULL) WHERE id = ?1",
        movie_id,
        value,
    )
    .await
}

/// Runs an update that takes film, value, and the time now. Marking twice keeps the first time.
async fn mark(pool: &SqlitePool, sql: &'static str, movie_id: &str, value: bool) -> AppResult<()> {
    let result = sqlx::query(sql)
        .bind(movie_id)
        .bind(value)
        .bind(days_ago(0))
        .execute(pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(unknown_movie());
    }
    Ok(())
}

pub(crate) fn unknown_movie() -> AppError {
    AppError::Known {
        code: "MOVIE_UNKNOWN",
        message: "This film is not in the library".into(),
    }
}

fn days_ago(days: i64) -> String {
    (Utc::now() - TimeDelta::days(days)).to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// Each word becomes a quoted prefix, so nothing the user types is read as FTS5 syntax.
/// `None` when there is nothing to look for, e.g. a lone `"`.
fn search_words(text: &str) -> Option<String> {
    let words: Vec<_> = text
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| word.contains(char::is_alphanumeric))
        .map(|word| format!("\"{}\"*", word.replace('"', "\"\"")))
        .collect();
    (!words.is_empty()).then(|| words.join(" "))
}

pub mod commands {
    use sqlx::SqlitePool;
    use tauri::State;

    use super::{GenreCount, MovieCard, MovieDetail, MoviePage, MovieQuery};
    use crate::{error::AppResult, volume::WindowsVolumes};

    type Pool<'a> = State<'a, SqlitePool>;

    #[tauri::command]
    pub async fn get_movies(pool: Pool<'_>, query: MovieQuery) -> AppResult<MoviePage> {
        super::get_movies(&pool, &query).await
    }

    #[tauri::command]
    pub async fn get_movie_detail(pool: Pool<'_>, movie_id: String) -> AppResult<MovieDetail> {
        super::get_detail(&pool, &WindowsVolumes, &movie_id).await
    }

    #[tauri::command]
    pub async fn list_genres(pool: Pool<'_>) -> AppResult<Vec<GenreCount>> {
        super::list_genres(&pool).await
    }

    #[tauri::command]
    pub async fn set_favorite(pool: Pool<'_>, movie_id: String, value: bool) -> AppResult<()> {
        super::set_favorite(&pool, &movie_id, value).await
    }

    #[tauri::command]
    pub async fn set_watchlist(pool: Pool<'_>, movie_id: String, value: bool) -> AppResult<()> {
        super::set_watchlist(&pool, &movie_id, value).await
    }

    #[tauri::command]
    pub async fn hide_movie(pool: Pool<'_>, movie_id: String) -> AppResult<()> {
        super::set_hidden(&pool, &movie_id, true).await
    }

    #[tauri::command]
    pub async fn unhide_movie(pool: Pool<'_>, movie_id: String) -> AppResult<()> {
        super::set_hidden(&pool, &movie_id, false).await
    }

    #[tauri::command]
    pub async fn list_hidden_movies(pool: Pool<'_>) -> AppResult<Vec<MovieCard>> {
        super::list_hidden(&pool).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{db::test_pool, scanner::reindex_movie, volume::FakeVolumes};

    async fn run(pool: &SqlitePool, sql: &'static str) {
        sqlx::raw_sql(sql).execute(pool).await.unwrap();
    }

    /// Folder `f`, plus `gone`, which the user removed.
    async fn library() -> SqlitePool {
        let pool = test_pool().await;
        run(
            &pool,
            "INSERT INTO library_folder (id, name, volume_id, rel_path, last_known_path, removed_at) VALUES
                ('f', 'Movies', 'AAAA0001', 'Movies', 'E:\\Movies', NULL),
                ('gone', 'Old', 'AAAA0001', 'Old', 'E:\\Old', '2026-01-01T00:00:00.000Z')",
        )
        .await;
        pool
    }

    async fn list(pool: &SqlitePool, query: MovieQuery) -> Vec<String> {
        let page = get_movies(pool, &query).await.unwrap();
        assert_eq!(page.total, page.items.len() as i64);
        page.items.into_iter().map(|m| m.id).collect()
    }

    async fn search(pool: &SqlitePool, text: &str) -> Vec<String> {
        let text = text.to_owned();
        list(
            pool,
            MovieQuery {
                text,
                ..MovieQuery::default()
            },
        )
        .await
    }

    async fn index(pool: &SqlitePool, movie: &str) {
        let mut conn = pool.acquire().await.unwrap();
        reindex_movie(&mut conn, movie).await.unwrap();
    }

    /// A film whose id is its title, without a file.
    async fn film(pool: &SqlitePool, title: &str, year: Option<i64>) {
        sqlx::query("INSERT INTO movie (id, title, release_year, created_at, updated_at) VALUES (?1, ?1, ?2, '2020-01-01T00:00:00.000Z', '')")
            .bind(title)
            .bind(year)
            .execute(pool)
            .await
            .unwrap();
        index(pool, title).await;
    }

    /// A file whose id and path are `id`.
    async fn file(pool: &SqlitePool, id: &str, movie: &str, folder: &str, status: &str) {
        sqlx::query(
            "INSERT INTO media_file (id, movie_id, library_folder_id, rel_path, file_name, file_size, modified_at, status, duration)
             VALUES (?1, ?2, ?3, ?1, ?1, 1, '', ?4, 6000)",
        )
        .bind(id)
        .bind(movie)
        .bind(folder)
        .bind(status)
        .execute(pool)
        .await
        .unwrap();
    }

    /// Films with one available file each.
    async fn films(titles: &[&str]) -> SqlitePool {
        let pool = library().await;
        for title in titles {
            film(&pool, title, None).await;
            file(&pool, title, title, "f", "available").await;
        }
        pool
    }

    async fn only(pool: &SqlitePool) -> MovieCard {
        let mut page = get_movies(pool, &MovieQuery::default()).await.unwrap();
        assert_eq!(page.items.len(), 1);
        page.items.remove(0)
    }

    #[tokio::test]
    async fn offline_movie_is_still_listed() {
        let pool = library().await;
        film(&pool, "Dune", Some(2021)).await;
        file(&pool, "a", "Dune", "f", "missing").await;
        file(&pool, "b", "Dune", "f", "offline").await;
        assert_eq!(only(&pool).await.status, "offline");
        file(&pool, "c", "Dune", "f", "available").await;
        let card = only(&pool).await;
        assert_eq!(card.status, "available");
        assert_eq!(card.release_year, Some(2021));
        run(&pool, "UPDATE movie SET runtime = 155").await;
        assert_eq!(only(&pool).await.runtime, Some(155));
    }

    #[tokio::test]
    async fn film_without_any_file_left_is_not_listed() {
        let pool = films(&["Dune"]).await;
        run(&pool, "UPDATE media_file SET status = 'missing'").await;
        assert!(list(&pool, MovieQuery::default()).await.is_empty());
        assert!(search(&pool, "dune").await.is_empty());
        // The file is found again.
        run(&pool, "UPDATE media_file SET status = 'available'").await;
        assert_eq!(only(&pool).await.id, "Dune");
    }

    #[tokio::test]
    async fn resolution_of_a_deleted_file_does_not_count() {
        let pool = films(&["Dune"]).await;
        file(&pool, "4k", "Dune", "f", "missing").await;
        run(
            &pool,
            "UPDATE media_file SET width = 1920, height = 1080 WHERE id = 'Dune';
             UPDATE media_file SET width = 3840, height = 2160 WHERE id = '4k'",
        )
        .await;
        let with = async |resolution| {
            let query = MovieQuery {
                resolution: Some(resolution),
                ..MovieQuery::default()
            };
            list(&pool, query).await.len()
        };
        assert_eq!(with(Resolution::Fhd).await, 1);
        assert_eq!(with(Resolution::Uhd).await, 0);
    }

    #[tokio::test]
    async fn hidden_movies_and_removed_folders_are_excluded() {
        let pool = films(&["Dune", "Hidden"]).await;
        run(
            &pool,
            "UPDATE movie SET hidden_at = '2026-01-01T00:00:00.000Z' WHERE id = 'Hidden'",
        )
        .await;
        film(&pool, "Removed", None).await;
        file(&pool, "r", "Removed", "gone", "available").await;
        // One copy in a removed folder says nothing about the copy that is left.
        run(
            &pool,
            "UPDATE media_file SET status = 'offline' WHERE id = 'Dune'",
        )
        .await;
        file(&pool, "d", "Dune", "gone", "available").await;

        let page = get_movies(&pool, &MovieQuery::default()).await.unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].id, "Dune");
        assert_eq!(page.items[0].status, "offline");
    }

    #[tokio::test]
    async fn page_keeps_the_total() {
        let pool = films(&["C", "A", "B"]).await;
        let page = |limit, offset| {
            let query = MovieQuery {
                limit,
                offset,
                ..MovieQuery::default()
            };
            let pool = &pool;
            async move {
                let page = get_movies(pool, &query).await.unwrap();
                let ids: Vec<_> = page.items.into_iter().map(|m| m.id).collect();
                (ids.concat(), page.total)
            }
        };
        assert_eq!(page(None, 0).await, ("ABC".into(), 3));
        assert_eq!(page(Some(2), 0).await, ("AB".into(), 3));
        assert_eq!(page(Some(2), 2).await, ("C".into(), 3));
        assert_eq!(page(Some(2), 9).await, (String::new(), 3));
    }

    /// Films `Dune`, and series `Naruto` with episodes 1x1 to 1x3, special 0x1 and a song.
    async fn film_and_series() -> SqlitePool {
        let pool = films(&["Dune", "Naruto"]).await;
        for id in ["n2", "n3", "special", "song"] {
            file(&pool, id, "Naruto", "f", "available").await;
        }
        run(
            &pool,
            "UPDATE movie SET kind = 'series' WHERE id = 'Naruto';
             UPDATE media_file SET season = 1, episode = 1 WHERE id = 'Naruto';
             UPDATE media_file SET season = 1, episode = 2 WHERE id = 'n2';
             UPDATE media_file SET season = 1, episode = 3, episode_end = 4 WHERE id = 'n3';
             UPDATE media_file SET season = 0, episode = 1 WHERE id = 'special';
             INSERT INTO watch_progress (media_file_id, position_sec, completed, last_watched_at)
             VALUES ('Naruto', 5900, 1, '2026-01-01'), ('special', 5900, 1, '2026-01-02')",
        )
        .await;
        pool
    }

    async fn card(pool: &SqlitePool, id: &str) -> MovieCard {
        let page = get_movies(pool, &MovieQuery::default()).await.unwrap();
        page.items.into_iter().find(|card| card.id == id).unwrap()
    }

    #[tokio::test]
    async fn kind_filter() {
        let pool = film_and_series().await;
        for (kind, expected) in [
            (None, vec!["Dune", "Naruto"]),
            (Some(Kind::Movie), vec!["Dune"]),
            (Some(Kind::Series), vec!["Naruto"]),
        ] {
            let query = |limit| MovieQuery {
                kind,
                limit,
                ..MovieQuery::default()
            };
            assert_eq!(list(&pool, query(None)).await, expected);
            let page = get_movies(&pool, &query(Some(1))).await.unwrap();
            assert_eq!(page.total, expected.len() as i64);
        }
    }

    #[tokio::test]
    async fn card_counts_regular_episodes_only() {
        let pool = film_and_series().await;
        let naruto = card(&pool, "Naruto").await;
        assert_eq!(
            (
                naruto.kind,
                naruto.episode_count,
                naruto.watched_count,
                naruto.completed
            ),
            (Kind::Series, 3, 1, false)
        );
        let dune = card(&pool, "Dune").await;
        assert_eq!(
            (
                dune.kind,
                dune.episode_count,
                dune.watched_count,
                dune.next_episode
            ),
            (Kind::Movie, 0, 0, None)
        );
        run(
            &pool,
            "INSERT INTO watch_progress (media_file_id, position_sec, completed, last_watched_at)
             VALUES ('n2', 5900, 1, '2026-01-03'), ('n3', 5900, 1, '2026-01-04')",
        )
        .await;
        let naruto = card(&pool, "Naruto").await;
        assert_eq!((naruto.watched_count, naruto.completed), (3, true));
    }

    #[tokio::test]
    async fn card_does_not_count_deleted_episodes() {
        let pool = film_and_series().await;
        let shown = async || {
            let naruto = card(&pool, "Naruto").await;
            (
                naruto.episode_count,
                naruto.watched_count,
                naruto.completed,
                naruto.next_episode.unwrap().number,
            )
        };
        // The first one was watched, then deleted.
        run(
            &pool,
            "UPDATE media_file SET status = 'missing' WHERE id = 'Naruto'",
        )
        .await;
        assert_eq!(shown().await, (2, 0, false, 2));
        run(
            &pool,
            "UPDATE media_file SET status = iif(id IN ('n2', 'n3'), 'missing', 'available')",
        )
        .await;
        assert_eq!(shown().await, (1, 1, true, 1));
    }

    #[tokio::test]
    async fn card_shows_the_next_episode() {
        let pool = film_and_series().await;
        let naruto = card(&pool, "Naruto").await;
        // Not the progress of the special, which was watched last.
        assert_eq!(
            (naruto.position_sec, naruto.duration_sec),
            (None, Some(6000))
        );
        assert_eq!(
            naruto.next_episode,
            Some(EpisodeNumber {
                season: 1,
                number: 2,
                number_end: None
            })
        );
        run(
            &pool,
            "INSERT INTO watch_progress (media_file_id, position_sec, duration_sec, last_watched_at)
             VALUES ('n3', 60, 5000, '2026-01-03')",
        )
        .await;
        let naruto = card(&pool, "Naruto").await;
        assert_eq!(
            (naruto.position_sec, naruto.duration_sec),
            (Some(60), Some(5000))
        );
        assert_eq!(
            naruto.next_episode,
            Some(EpisodeNumber {
                season: 1,
                number: 3,
                number_end: Some(4)
            })
        );
        run(
            &pool,
            "UPDATE movie SET hidden_at = '2026' WHERE id = 'Naruto'",
        )
        .await;
        assert_eq!(list_hidden(&pool).await.unwrap(), [naruto]);
    }

    #[tokio::test]
    async fn detail_of_a_series_has_its_episodes() {
        let pool = film_and_series().await;
        let volumes = FakeVolumes(vec![]);
        let naruto = get_detail(&pool, &volumes, "Naruto").await.unwrap();
        assert_eq!((naruto.kind, naruto.files.len()), (Kind::Series, 5));
        assert_eq!(naruto.episodes.len(), 5);
        assert_eq!(naruto.next_episode_index, Some(1));
        let dune = get_detail(&pool, &volumes, "Dune").await.unwrap();
        assert_eq!(
            (dune.kind, dune.episodes, dune.next_episode_index),
            (Kind::Movie, vec![], None)
        );
    }

    #[tokio::test]
    async fn detail_leaves_out_deleted_episodes() {
        let pool = film_and_series().await;
        let naruto = async || {
            let found = get_detail(&pool, &FakeVolumes(vec![]), "Naruto")
                .await
                .unwrap();
            (found.episodes.len(), found.next_episode_index)
        };
        run(
            &pool,
            "UPDATE media_file SET status = 'missing' WHERE id = 'Naruto'",
        )
        .await;
        assert_eq!(naruto().await, (4, Some(0)));
        // With nothing left, the page still tells what was here.
        run(&pool, "UPDATE media_file SET status = 'missing'").await;
        assert_eq!(naruto().await, (5, Some(0)));
    }

    #[tokio::test]
    async fn card_shows_progress_of_the_last_watched_file() {
        let pool = films(&["Dune"]).await;
        assert_eq!(only(&pool).await.position_sec, None);
        file(&pool, "b", "Dune", "f", "available").await;
        run(
            &pool,
            "INSERT INTO watch_progress (media_file_id, position_sec, duration_sec, completed, last_watched_at) VALUES
                ('Dune', 5900, 6100, 1, '2026-01-01T00:00:00.000Z'),
                ('b', 60, NULL, 0, '2026-02-01T00:00:00.000Z')",
        )
        .await;
        let card = only(&pool).await;
        // No duration was saved, so the one FFprobe read is used.
        assert_eq!(
            (card.position_sec, card.duration_sec, card.completed),
            (Some(60), Some(6000), false)
        );
        run(
            &pool,
            "DELETE FROM watch_progress WHERE media_file_id = 'b'",
        )
        .await;
        let card = only(&pool).await;
        assert_eq!(
            (card.position_sec, card.duration_sec, card.completed),
            (Some(5900), Some(6100), true)
        );
    }

    #[tokio::test]
    async fn search_matches_title_year_genre_director_cast() {
        let pool = films(&["Heat"]).await;
        run(
            &pool,
            r#"INSERT INTO movie (id, title, original_title, release_year, directors_json, cast_json, created_at, updated_at)
                VALUES ('d', 'Dune', 'Dune: Part One', 2021, '["Denis Villeneuve"]', '["Zendaya"]', '', '');
               INSERT INTO genre (id, name) VALUES ('g', 'Science Fiction');
               INSERT INTO movie_genre (movie_id, genre_id) VALUES ('d', 'g')"#,
        )
        .await;
        index(&pool, "d").await;
        file(&pool, "d", "d", "f", "available").await;
        for text in [
            "dune",
            "PART one",
            "2021",
            "fiction",
            "Villeneuve",
            "zendaya",
            "zendaya 2021 dune",
        ] {
            assert_eq!(search(&pool, text).await, ["d"], "{text}");
        }
        // Every word has to match.
        assert!(search(&pool, "dune 1995").await.is_empty());
    }

    #[tokio::test]
    async fn search_matches_word_prefix() {
        let pool = films(&["Interstellar", "Amélie"]).await;
        assert_eq!(search(&pool, "inter").await, ["Interstellar"]);
        assert_eq!(search(&pool, "amel").await, ["Amélie"]);
        assert!(search(&pool, "stellar").await.is_empty());
        assert_eq!(search(&pool, "  ").await.len(), 2);
    }

    #[tokio::test]
    async fn search_special_characters_do_not_error() {
        let pool = films(&[
            "Spider-Man",
            "Schindler's List",
            "Say \"Yes\"",
            "Pride AND Prejudice",
        ])
        .await;
        assert_eq!(search(&pool, "spider-man").await, ["Spider-Man"]);
        assert_eq!(search(&pool, "spider - man").await, ["Spider-Man"]);
        assert_eq!(search(&pool, "schindler's").await, ["Schindler's List"]);
        assert_eq!(search(&pool, "\"yes\"").await, ["Say \"Yes\""]);
        assert_eq!(
            search(&pool, "pride AND prej").await,
            ["Pride AND Prejudice"]
        );
        for text in [
            "\"", "*", "-", "'", "AND", "OR", "NOT", "NEAR(", "title:", "(", "^", "a\0b", "%",
            "\"\"\"",
        ] {
            search(&pool, text).await;
        }
        // Nothing to look for yet, so nothing is filtered out while the user types.
        assert_eq!(search(&pool, "\"").await.len(), 4);
    }

    #[tokio::test]
    async fn range_filters_include_their_ends_and_skip_unknown_values() {
        let pool = films(&["A", "B", "C", "Unknown"]).await;
        run(
            &pool,
            "UPDATE movie SET release_year = 1990, rating = 6.0, runtime = 90 WHERE id = 'A';
             UPDATE movie SET release_year = 2000, rating = 7.5, runtime = 120 WHERE id = 'B';
             UPDATE movie SET release_year = 2010, rating = 9.0, runtime = 150 WHERE id = 'C'",
        )
        .await;
        let all = MovieQuery::default;
        let cases = [
            (
                MovieQuery {
                    year_min: Some(2000),
                    ..all()
                },
                "BC",
            ),
            (
                MovieQuery {
                    year_max: Some(2000),
                    ..all()
                },
                "AB",
            ),
            (
                MovieQuery {
                    rating_min: Some(7.5),
                    ..all()
                },
                "BC",
            ),
            (
                MovieQuery {
                    runtime_min: Some(120),
                    ..all()
                },
                "BC",
            ),
            (
                MovieQuery {
                    runtime_max: Some(120),
                    ..all()
                },
                "AB",
            ),
        ];
        for (query, expected) in cases {
            let label = format!("{query:?}");
            assert_eq!(list(&pool, query).await.concat(), expected, "{label}");
        }
    }

    #[tokio::test]
    async fn resolution_ignores_black_bars_that_were_cut_off() {
        let sizes = [
            ("Dvd", 720, 576, Resolution::Sd),
            ("Wide 720p", 1280, 534, Resolution::Hd),
            ("Wide 1080p", 1920, 800, Resolution::Fhd),
            ("Square 1080p", 1440, 1080, Resolution::Fhd),
            ("Upright 1080p", 1080, 1920, Resolution::Fhd),
            ("Wide 4K", 3840, 1600, Resolution::Uhd),
        ];
        let pool = films(&["Not probed"]).await;
        for (title, width, height, _) in sizes {
            film(&pool, title, None).await;
            file(&pool, title, title, "f", "available").await;
            sqlx::query("UPDATE media_file SET width = ?, height = ? WHERE id = ?")
                .bind(width)
                .bind(height)
                .bind(title)
                .execute(&pool)
                .await
                .unwrap();
        }
        for (title, _, _, resolution) in sizes {
            let found = list(
                &pool,
                MovieQuery {
                    resolution: Some(resolution),
                    ..MovieQuery::default()
                },
            )
            .await;
            assert!(found.contains(&title.to_owned()), "{title}: {found:?}");
            assert_eq!(
                found.len(),
                if matches!(resolution, Resolution::Fhd) {
                    3
                } else {
                    1
                }
            );
        }
    }

    #[tokio::test]
    async fn genre_filter_takes_any_of_the_genres() {
        let pool = films(&["A", "B", "C"]).await;
        run(
            &pool,
            "INSERT INTO genre (id, name) VALUES ('g1', 'Drama'), ('g2', 'Crime'), ('g3', 'Horror');
             INSERT INTO movie_genre (movie_id, genre_id) VALUES ('A', 'g1'), ('A', 'g2'), ('B', 'g2'), ('C', 'g3')",
        )
        .await;
        let genres = |ids: &[&str]| MovieQuery {
            genre_ids: ids.iter().map(|id| id.to_string()).collect(),
            ..MovieQuery::default()
        };
        assert_eq!(list(&pool, genres(&["g1"])).await, ["A"]);
        assert_eq!(list(&pool, genres(&["g1", "g2"])).await, ["A", "B"]);
    }

    #[tokio::test]
    async fn needs_review_means_several_results_or_none() {
        let pool = films(&["Manual", "Matched", "None", "Pending", "Several"]).await;
        run(
            &pool,
            "UPDATE movie SET match_state = 'manual' WHERE id = 'Manual';
             UPDATE movie SET match_state = 'matched' WHERE id = 'Matched';
             UPDATE movie SET match_state = 'not_found' WHERE id = 'None';
             UPDATE movie SET match_state = 'needs_review' WHERE id = 'Several'",
        )
        .await;
        let query = MovieQuery {
            needs_review: true,
            ..MovieQuery::default()
        };
        assert_eq!(list(&pool, query).await, ["None", "Several"]);
    }

    #[tokio::test]
    async fn recently_added_means_last_30_days() {
        let pool = films(&["New", "Old"]).await;
        for (title, days) in [("New", 29), ("Old", 31)] {
            sqlx::query("UPDATE movie SET created_at = ? WHERE id = ?")
                .bind(days_ago(days))
                .bind(title)
                .execute(&pool)
                .await
                .unwrap();
        }
        let query = MovieQuery {
            recently_added: true,
            ..MovieQuery::default()
        };
        assert_eq!(list(&pool, query).await, ["New"]);
    }

    #[tokio::test]
    async fn filters_combine_with_and() {
        let pool = films(&["Dune", "Dune Two", "Heat"]).await;
        run(
            &pool,
            "UPDATE movie SET favorited_at = '2026-01-01T00:00:00.000Z' WHERE id IN ('Dune', 'Heat');
             UPDATE movie SET watchlisted_at = '2026-01-01T00:00:00.000Z' WHERE id IN ('Dune Two', 'Heat');
             INSERT INTO watch_progress (media_file_id, position_sec, last_watched_at)
                VALUES ('Dune', 60, '2020-01-01T00:00:00.000Z'), ('Dune Two', 60, '2020-01-01T00:00:00.000Z')",
        )
        .await;
        let all = MovieQuery::default;
        let dune = || "dune".to_owned();
        let cases: [(MovieQuery, &[&str]); 6] = [
            (
                MovieQuery {
                    favorites: true,
                    ..all()
                },
                &["Dune", "Heat"],
            ),
            (
                MovieQuery {
                    watchlist: true,
                    ..all()
                },
                &["Dune Two", "Heat"],
            ),
            (
                MovieQuery {
                    recently_watched: true,
                    ..all()
                },
                &["Dune", "Dune Two"],
            ),
            (
                MovieQuery {
                    text: dune(),
                    favorites: true,
                    ..all()
                },
                &["Dune"],
            ),
            (
                MovieQuery {
                    favorites: true,
                    watchlist: true,
                    ..all()
                },
                &["Heat"],
            ),
            (
                MovieQuery {
                    text: dune(),
                    favorites: true,
                    watchlist: true,
                    ..all()
                },
                &[],
            ),
        ];
        for (query, expected) in cases {
            let label = format!("{query:?}");
            assert_eq!(list(&pool, query).await, expected, "{label}");
        }
    }

    /// Values differ per column, so no two sorts give the same order. `Empty` has none.
    async fn sorted(sort: Sort) -> Vec<String> {
        let pool = films(&["Gamma", "Empty", "alpha", "Beta"]).await;
        run(
            &pool,
            "UPDATE movie SET created_at = '2026-01-01T00:00:00.000Z', release_year = 2000, rating = 9.0 WHERE id = 'alpha';
             UPDATE movie SET created_at = '2026-03-01T00:00:00.000Z', release_year = 1990, rating = 6.0 WHERE id = 'Beta';
             UPDATE movie SET created_at = '2026-02-01T00:00:00.000Z', release_year = 2010, rating = 7.5 WHERE id = 'Gamma';
             INSERT INTO watch_progress (media_file_id, position_sec, last_watched_at)
                VALUES ('alpha', 60, '2026-01-01T00:00:00.000Z'), ('Beta', 60, '2026-02-01T00:00:00.000Z')",
        )
        .await;
        list(
            &pool,
            MovieQuery {
                sort,
                ..MovieQuery::default()
            },
        )
        .await
    }

    #[tokio::test]
    async fn sort_title_asc() {
        assert_eq!(
            sorted(Sort::TitleAsc).await,
            ["alpha", "Beta", "Empty", "Gamma"]
        );
    }

    #[tokio::test]
    async fn sort_title_desc() {
        assert_eq!(
            sorted(Sort::TitleDesc).await,
            ["Gamma", "Empty", "Beta", "alpha"]
        );
    }

    #[tokio::test]
    async fn sort_added_desc() {
        assert_eq!(
            sorted(Sort::AddedDesc).await,
            ["Beta", "Gamma", "alpha", "Empty"]
        );
    }

    #[tokio::test]
    async fn sort_added_asc() {
        assert_eq!(
            sorted(Sort::AddedAsc).await,
            ["Empty", "alpha", "Gamma", "Beta"]
        );
    }

    #[tokio::test]
    async fn sort_year_desc() {
        assert_eq!(
            sorted(Sort::YearDesc).await,
            ["Gamma", "alpha", "Beta", "Empty"]
        );
    }

    #[tokio::test]
    async fn sort_rating_desc() {
        assert_eq!(
            sorted(Sort::RatingDesc).await,
            ["alpha", "Gamma", "Beta", "Empty"]
        );
    }

    #[tokio::test]
    async fn sort_watched_desc() {
        assert_eq!(
            sorted(Sort::WatchedDesc).await,
            ["Beta", "alpha", "Empty", "Gamma"]
        );
    }

    #[tokio::test]
    async fn favorite_and_watchlist_can_be_set_and_cleared() {
        let pool = films(&["Dune"]).await;
        let flags = async || {
            let card = only(&pool).await;
            (card.favorite, card.in_watchlist)
        };
        assert_eq!(flags().await, (false, false));
        set_favorite(&pool, "Dune", true).await.unwrap();
        assert_eq!(flags().await, (true, false));
        set_watchlist(&pool, "Dune", true).await.unwrap();
        set_favorite(&pool, "Dune", false).await.unwrap();
        assert_eq!(flags().await, (false, true));
        set_watchlist(&pool, "Dune", false).await.unwrap();
        assert_eq!(flags().await, (false, false));
    }

    #[tokio::test]
    async fn marking_an_unknown_film_is_an_error() {
        let pool = library().await;
        for result in [
            set_favorite(&pool, "nope", true).await,
            set_watchlist(&pool, "nope", true).await,
        ] {
            assert_eq!(result.unwrap_err().code(), "MOVIE_UNKNOWN");
        }
    }

    #[tokio::test]
    async fn hidden_film_can_be_listed_and_brought_back() {
        let pool = films(&["Dune", "Heat"]).await;
        let hidden = async || -> Vec<String> {
            let cards = list_hidden(&pool).await.unwrap();
            cards.into_iter().map(|m| m.id).collect()
        };
        assert!(hidden().await.is_empty());
        set_hidden(&pool, "Dune", true).await.unwrap();
        assert_eq!(hidden().await, ["Dune"]);
        assert_eq!(list(&pool, MovieQuery::default()).await, ["Heat"]);
        set_hidden(&pool, "Dune", false).await.unwrap();
        assert!(hidden().await.is_empty());
        assert_eq!(list(&pool, MovieQuery::default()).await, ["Dune", "Heat"]);
        assert_eq!(
            set_hidden(&pool, "nope", true).await.unwrap_err().code(),
            "MOVIE_UNKNOWN"
        );
    }

    #[tokio::test]
    async fn genres_count_only_films_that_are_shown() {
        let pool = films(&["A", "B", "Hidden"]).await;
        film(&pool, "Removed", None).await;
        file(&pool, "r", "Removed", "gone", "available").await;
        run(
            &pool,
            "UPDATE movie SET hidden_at = '2026-01-01T00:00:00.000Z' WHERE id = 'Hidden';
             INSERT INTO genre (id, name) VALUES ('g1', 'Drama'), ('g2', 'crime'), ('g3', 'Horror'), ('g4', 'Western');
             INSERT INTO movie_genre (movie_id, genre_id) VALUES
                ('A', 'g1'), ('B', 'g1'), ('A', 'g2'), ('Hidden', 'g1'), ('Hidden', 'g3'), ('Removed', 'g4')",
        )
        .await;
        film(&pool, "Deleted", None).await;
        file(&pool, "d", "Deleted", "f", "missing").await;
        run(
            &pool,
            "INSERT INTO movie_genre (movie_id, genre_id) VALUES ('Deleted', 'g1'), ('Deleted', 'g4')",
        )
        .await;
        // Two files of one film are still one film.
        file(&pool, "a2", "A", "f", "available").await;
        let genres = list_genres(&pool).await.unwrap();
        let genres: Vec<_> = genres
            .iter()
            .map(|g| (g.name.as_str(), g.movie_count))
            .collect();
        assert_eq!(genres, [("crime", 1), ("Drama", 2)]);
    }

    async fn detail(pool: &SqlitePool, volumes: FakeVolumes, id: &str) -> AppResult<MovieDetail> {
        get_detail(pool, &volumes, id).await
    }

    #[tokio::test]
    async fn detail_has_metadata() {
        let pool = library().await;
        run(
            &pool,
            r#"INSERT INTO movie (id, title, original_title, release_year, synopsis, runtime, rating, directors_json,
                    cast_json, locked_fields_json, favorited_at, created_at, updated_at)
                VALUES ('d', 'Dune', 'Dune: Part One', 2021, 'Sand.', 155, 7.8, '["Denis Villeneuve"]',
                    '[{"name": "Zendaya", "character": "Chani"}, "Timothée Chalamet"]', '["title"]',
                    '2026-01-01T00:00:00.000Z', '2025-01-01T00:00:00.000Z', '');
               INSERT INTO genre (id, name) VALUES ('g1', 'Sci-Fi'), ('g2', 'Adventure');
               INSERT INTO movie_genre (movie_id, genre_id) VALUES ('d', 'g1'), ('d', 'g2')"#,
        )
        .await;
        let film = detail(&pool, FakeVolumes(vec![]), "d").await.unwrap();
        assert_eq!(film.original_title.as_deref(), Some("Dune: Part One"));
        assert_eq!(
            (film.release_year, film.runtime, film.rating),
            (Some(2021), Some(155), Some(7.8))
        );
        assert_eq!(film.directors, ["Denis Villeneuve"]);
        assert_eq!(film.cast, ["Zendaya", "Timothée Chalamet"]);
        assert_eq!(
            film.genres
                .iter()
                .map(|g| g.name.as_str())
                .collect::<Vec<_>>(),
            ["Adventure", "Sci-Fi"]
        );
        assert_eq!(film.locked_fields, ["title"]);
        assert_eq!(
            (film.favorite, film.in_watchlist, film.hidden),
            (true, false, false)
        );
        assert_eq!(film.match_state, "pending");
        assert!(film.files.is_empty());
        let error = detail(&pool, FakeVolumes(vec![]), "nope")
            .await
            .unwrap_err();
        assert_eq!(error.code(), "MOVIE_UNKNOWN");
    }

    #[tokio::test]
    async fn detail_lists_playable_files_first_then_the_sharpest() {
        let pool = films(&["Dune"]).await;
        file(&pool, "4k away", "Dune", "f", "offline").await;
        file(&pool, "1080p", "Dune", "f", "available").await;
        file(&pool, "removed", "Dune", "gone", "available").await;
        run(
            &pool,
            "UPDATE media_file SET width = 1280, height = 720 WHERE id = 'Dune';
             UPDATE media_file SET width = 1920, height = 1080 WHERE id = '1080p';
             UPDATE media_file SET width = 3840, height = 2160 WHERE id = '4k away';
             INSERT INTO watch_progress (media_file_id, position_sec, last_watched_at)
                VALUES ('Dune', 60, '2026-01-01T00:00:00.000Z')",
        )
        .await;
        let files = detail(&pool, FakeVolumes(vec![]), "Dune")
            .await
            .unwrap()
            .files;
        let order: Vec<_> = files.iter().map(|f| f.id.as_str()).collect();
        assert_eq!(order, ["1080p", "Dune", "4k away"]);
        assert_eq!(
            (files[0].position_sec, files[1].position_sec),
            (None, Some(60))
        );
        assert_eq!(files[0].duration_sec, Some(6000));
    }

    #[tokio::test]
    async fn detail_leaves_out_deleted_files() {
        let pool = films(&["Dune"]).await;
        file(&pool, "deleted", "Dune", "f", "missing").await;
        let ids = async || {
            let film = detail(&pool, FakeVolumes(vec![]), "Dune").await.unwrap();
            film.files.into_iter().map(|f| f.id).collect::<Vec<_>>()
        };
        assert_eq!(ids().await, ["Dune"]);
        // With nothing left, the page still tells where the file was.
        run(&pool, "UPDATE media_file SET status = 'missing'").await;
        assert_eq!(ids().await.len(), 2);
    }

    #[tokio::test]
    async fn detail_follows_the_drive_letter() {
        let pool = films(&["Dune.mkv"]).await;
        let path = async |volumes| {
            detail(&pool, volumes, "Dune.mkv").await.unwrap().files[0]
                .path
                .clone()
        };
        assert_eq!(
            path(FakeVolumes(vec![("AAAA0001", "G:\\")])).await,
            "G:\\Movies\\Dune.mkv"
        );
        // The drive is away.
        assert_eq!(path(FakeVolumes(vec![])).await, "E:\\Movies\\Dune.mkv");
    }

    #[test]
    fn query_reads_what_the_window_sends() {
        let query: MovieQuery = serde_json::from_str(
            r#"{ "text": "dune", "genreIds": ["g"], "yearMin": 2000, "ratingMin": 7, "resolution": "uhd",
                "recentlyWatched": true, "sort": "watched_desc", "limit": 20 }"#,
        )
        .unwrap();
        assert_eq!(
            (query.year_min, query.rating_min, query.limit),
            (Some(2000), Some(7.0), Some(20))
        );
        assert!(matches!(query.resolution, Some(Resolution::Uhd)));
        assert!(matches!(query.sort, Sort::WatchedDesc));
        assert!(query.recently_watched && !query.favorites);
        assert!(serde_json::from_str::<MovieQuery>("{}").is_ok());
    }
}
