use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

use crate::error::AppResult;

/// What to list. Everything left out means no limit on it.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MovieQuery {
    /// `None` returns every film.
    pub limit: Option<i64>,
    pub offset: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct MovieCard {
    pub id: String,
    pub title: String,
    pub release_year: Option<i64>,
    pub rating: Option<f64>,
    pub poster_path: Option<String>,
    /// Of the best file: `available`, else `offline`, else `missing`.
    pub status: String,
    /// Of the file watched last. `None` when the film was never played.
    pub position_sec: Option<i64>,
    pub duration_sec: Option<i64>,
    pub completed: bool,
    pub favorite: bool,
    pub in_watchlist: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MoviePage {
    pub items: Vec<MovieCard>,
    /// All matches, not only this page.
    pub total: i64,
}

/// `$select`, then the films that match, then `$rest`. `live` holds the files of folders that are
/// still in the library; `p` is the progress of the file watched last.
macro_rules! matching_films {
    ($select:literal, $rest:literal) => {
        concat!(
            "WITH live AS NOT MATERIALIZED (
                SELECT f.* FROM media_file f JOIN library_folder lf ON lf.id = f.library_folder_id
                WHERE lf.removed_at IS NULL
             ) ",
            $select,
            " FROM movie m
             LEFT JOIN watch_progress p ON p.media_file_id = (
                SELECT f.id FROM live f JOIN watch_progress w ON w.media_file_id = f.id
                WHERE f.movie_id = m.id ORDER BY w.last_watched_at DESC LIMIT 1
             )
             WHERE m.hidden_at IS NULL
                AND EXISTS (SELECT 1 FROM live f WHERE f.movie_id = m.id) ",
            $rest
        )
    };
}

pub async fn get_movies(pool: &SqlitePool, query: &MovieQuery) -> AppResult<MoviePage> {
    let total = sqlx::query_scalar(matching_films!("SELECT count(*)", ""))
        .fetch_one(pool)
        .await?;
    let items = sqlx::query_as(matching_films!(
        "SELECT m.id, m.title, m.release_year, m.rating, m.poster_path,
            (SELECT f.status FROM live f WHERE f.movie_id = m.id
             ORDER BY CASE f.status WHEN 'available' THEN 0 WHEN 'offline' THEN 1 ELSE 2 END LIMIT 1) AS status,
            p.position_sec,
            coalesce(p.duration_sec, (SELECT duration FROM media_file WHERE id = p.media_file_id)) AS duration_sec,
            coalesce(p.completed, 0) AS completed,
            m.favorited_at IS NOT NULL AS favorite,
            m.watchlisted_at IS NOT NULL AS in_watchlist",
        "ORDER BY m.title COLLATE NOCASE, m.release_year, m.id LIMIT ?1 OFFSET ?2"
    ))
    // SQLite reads a negative limit as none.
    .bind(query.limit.unwrap_or(-1))
    .bind(query.offset)
    .fetch_all(pool)
    .await?;
    Ok(MoviePage { items, total })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_pool;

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

    /// A film whose id is its title, without a file.
    async fn film(pool: &SqlitePool, title: &str, year: Option<i64>) {
        sqlx::query("INSERT INTO movie (id, title, release_year, created_at, updated_at) VALUES (?1, ?1, ?2, '2020-01-01T00:00:00.000Z', '')")
            .bind(title)
            .bind(year)
            .execute(pool)
            .await
            .unwrap();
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
        assert_eq!(only(&pool).await.status, "missing");
        file(&pool, "b", "Dune", "f", "offline").await;
        assert_eq!(only(&pool).await.status, "offline");
        file(&pool, "c", "Dune", "f", "available").await;
        let card = only(&pool).await;
        assert_eq!(card.status, "available");
        assert_eq!(card.release_year, Some(2021));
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
            let query = MovieQuery { limit, offset };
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
}
