use std::path::Path;

use sqlx::{
    Sqlite, SqlitePool, Transaction,
    migrate::Migrator,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};

use crate::error::AppResult;

static MIGRATIONS: Migrator = sqlx::migrate!();

/// Opens the database, creates it when absent, and applies pending migrations.
pub async fn open(path: &Path) -> AppResult<SqlitePool> {
    let pool = connect(path).await?;
    migrate(&pool).await?;
    Ok(pool)
}

/// Applies pending migrations.
pub async fn migrate(pool: &SqlitePool) -> AppResult<()> {
    Ok(MIGRATIONS.run(pool).await?)
}

/// Opens the database, or creates an empty one, and leaves its tables as they are.
pub async fn connect(path: &Path) -> AppResult<SqlitePool> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // sqlx turns foreign keys on and waits 5 s for a busy database by default.
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal);
    Ok(SqlitePoolOptions::new().connect_with(options).await?)
}

/// The newest migration, when this database does not have it yet.
pub async fn pending_migration(pool: &SqlitePool) -> AppResult<Option<i64>> {
    let started: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE name = '_sqlx_migrations')",
    )
    .fetch_one(pool)
    .await?;
    let applied: Option<i64> = if started {
        sqlx::query_scalar("SELECT max(version) FROM _sqlx_migrations")
            .fetch_one(pool)
            .await?
    } else {
        None
    };
    let newest = MIGRATIONS.iter().map(|migration| migration.version).max();
    Ok(newest.filter(|version| applied.is_none_or(|applied| applied < *version)))
}

/// Starts a transaction that may read before it writes. A plain one fails when another writer
/// gets in between; this one waits for its turn first.
pub async fn begin_write(pool: &SqlitePool) -> AppResult<Transaction<'static, Sqlite>> {
    Ok(pool.begin_with("BEGIN IMMEDIATE").await?)
}

#[cfg(test)]
pub async fn test_pool() -> SqlitePool {
    // One connection: every in-memory connection is its own database.
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    MIGRATIONS.run(&pool).await.unwrap();
    pool
}

/// A database as the app version before the newest migration left it. Returns that migration too.
#[cfg(test)]
pub async fn open_outdated(path: &Path) -> (SqlitePool, i64) {
    let mut migrations: Vec<_> = MIGRATIONS.iter().cloned().collect();
    let newest = migrations.pop().unwrap().version;
    let pool = connect(path).await.unwrap();
    Migrator::with_migrations(migrations)
        .run(&pool)
        .await
        .unwrap();
    (pool, newest)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOLDER: &str = "INSERT INTO library_folder (id, name, volume_id, rel_path, last_known_path) VALUES ('f', 'Movies', '1A2B3C4D', 'Movies', 'E:\\Movies')";
    const MOVIE: &str = "INSERT INTO movie (id, title, created_at, updated_at) VALUES ('m', 'Dune', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')";

    async fn add_file(
        pool: &SqlitePool,
        id: &str,
        movie: &str,
        rel_path: &str,
    ) -> sqlx::Result<()> {
        sqlx::query("INSERT INTO media_file (id, movie_id, library_folder_id, rel_path, file_name, file_size, modified_at) VALUES (?, ?, 'f', ?, 'Dune.mkv', 1, '2026-01-01T00:00:00Z')")
            .bind(id)
            .bind(movie)
            .bind(rel_path)
            .execute(pool)
            .await
            .map(|_| ())
    }

    #[tokio::test]
    async fn migrations_run_twice_without_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("new folder").join("reelvault.db");
        let pool = open(&path).await.unwrap();
        sqlx::query(MOVIE).execute(&pool).await.unwrap();
        pool.close().await;

        let pool = open(&path).await.unwrap();
        let title: String = sqlx::query_scalar("SELECT title FROM movie")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(title, "Dune");
    }

    #[tokio::test]
    async fn foreign_key_is_enforced() {
        let pool = test_pool().await;
        sqlx::query(FOLDER).execute(&pool).await.unwrap();
        let error = add_file(&pool, "a", "no-such-movie", "Dune.mkv")
            .await
            .unwrap_err();
        assert!(
            error
                .as_database_error()
                .unwrap()
                .is_foreign_key_violation()
        );
    }

    #[tokio::test]
    async fn media_path_is_unique_per_folder() {
        let pool = test_pool().await;
        sqlx::query(FOLDER).execute(&pool).await.unwrap();
        sqlx::query(MOVIE).execute(&pool).await.unwrap();
        add_file(&pool, "a", "m", "SciFi\\Dune.mkv").await.unwrap();
        // Windows paths ignore case.
        let error = add_file(&pool, "b", "m", "scifi\\DUNE.mkv")
            .await
            .unwrap_err();
        assert!(error.as_database_error().unwrap().is_unique_violation());
    }

    #[tokio::test]
    async fn films_from_before_series_stay_films() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("reelvault.db");
        let (pool, _) = open_outdated(&path).await;
        for sql in [FOLDER, MOVIE] {
            sqlx::query(sql).execute(&pool).await.unwrap();
        }
        add_file(&pool, "a", "m", "Dune.mkv").await.unwrap();
        pool.close().await;

        let pool = open(&path).await.unwrap();
        let film: (String, Option<i64>, Option<i64>, bool) = sqlx::query_as(
            "SELECT m.kind, f.season, f.episode, f.placement_locked
             FROM movie m JOIN media_file f ON f.movie_id = m.id",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(film, ("movie".into(), None, None, false));
    }

    #[tokio::test]
    async fn movie_search_index_ignores_accents() {
        let pool = test_pool().await;
        sqlx::query("INSERT INTO movie_fts (movie_id, title, directors) VALUES ('m', 'Amélie', 'Jean-Pierre Jeunet')")
            .execute(&pool)
            .await
            .unwrap();
        let id: String =
            sqlx::query_scalar("SELECT movie_id FROM movie_fts WHERE movie_fts MATCH ?")
                .bind("\"amel\"* \"jeunet\"")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(id, "m");
    }

    #[tokio::test]
    async fn write_that_reads_first_survives_another_writer() {
        let dir = tempfile::tempdir().unwrap();
        let pool = open(&dir.path().join("reelvault.db")).await.unwrap();
        sqlx::query(MOVIE).execute(&pool).await.unwrap();
        let writer = async || {
            for _ in 0..50 {
                let mut tx = begin_write(&pool).await?;
                let runtime: Option<i64> = sqlx::query_scalar("SELECT runtime FROM movie")
                    .fetch_one(&mut *tx)
                    .await?;
                sqlx::query("UPDATE movie SET runtime = ?")
                    .bind(runtime.unwrap_or(0) + 1)
                    .execute(&mut *tx)
                    .await?;
                tx.commit().await?;
            }
            AppResult::Ok(())
        };
        let (a, b) = tokio::join!(writer(), writer());
        a.unwrap();
        b.unwrap();
        let runtime: i64 = sqlx::query_scalar("SELECT runtime FROM movie")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(runtime, 100);
    }
}
