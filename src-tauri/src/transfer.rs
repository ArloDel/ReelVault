use std::path::Path;

use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

use crate::{
    error::{AppError, AppResult},
    metadata::{Field, Film},
    scanner::now,
    volume::local_dir,
};

const FORMAT: &str = "reelvault-library";
const VERSION: u32 = 1;

/// What the user knows about their films, without the films, the pictures, and the settings.
/// The TMDB key is a setting, so it never gets here.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Export {
    format: String,
    version: u32,
    exported_at: String,
    films: Vec<SavedFilm>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedFilm {
    title: String,
    original_title: Option<String>,
    release_year: Option<i32>,
    synopsis: Option<String>,
    runtime: Option<i64>,
    rating: Option<f64>,
    #[serde(default)]
    genres: Vec<String>,
    #[serde(default)]
    directors: Vec<String>,
    #[serde(default)]
    cast: Vec<String>,
    tmdb_id: Option<String>,
    match_state: String,
    #[serde(default)]
    locked_fields: Vec<Field>,
    favorited_at: Option<String>,
    watchlisted_at: Option<String>,
    hidden_at: Option<String>,
    created_at: String,
    #[serde(default)]
    files: Vec<SavedFile>,
}

/// A file is known by its fingerprint. Its name and place are private and not needed.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedFile {
    fingerprint: Option<String>,
    progress: Option<SavedProgress>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedProgress {
    position_sec: i64,
    duration_sec: Option<i64>,
    completed: bool,
    last_watched_at: String,
}

/// Writes everything the user knows about their films to a JSON file.
pub async fn export(pool: &SqlitePool, path: &Path) -> AppResult<()> {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(bad_name());
    };
    // Whatever the window asks for, this never writes over a film.
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("json"))
    {
        return Err(bad_name());
    }
    let path = local_dir(dir)?.join(name);

    // One transaction, so a running scan or lookup cannot change films halfway.
    let mut tx = pool.begin().await?;
    let ids: Vec<String> = sqlx::query_scalar("SELECT id FROM movie ORDER BY title, id")
        .fetch_all(&mut *tx)
        .await?;
    let mut films = Vec::with_capacity(ids.len());
    for id in ids {
        let film = Film::load(&mut tx, &id).await?;
        let files = sqlx::query_as::<_, FileRow>(
            "SELECT f.fingerprint, p.position_sec, p.duration_sec, p.completed, p.last_watched_at
             FROM media_file f LEFT JOIN watch_progress p ON p.media_file_id = f.id
             WHERE f.movie_id = ? ORDER BY f.fingerprint",
        )
        .bind(&id)
        .fetch_all(&mut *tx)
        .await?;
        films.push(SavedFilm::new(film, files));
    }
    let content = serde_json::to_vec(&Export {
        format: FORMAT.into(),
        version: VERSION,
        exported_at: now(),
        films,
    })
    .map_err(|error| AppError::Internal(error.to_string()))?;

    // Under another name first, so a full disk does not cost the user their last export.
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, content)
        .and_then(|()| std::fs::rename(&tmp, &path))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })?;
    Ok(())
}

fn bad_name() -> AppError {
    AppError::Known {
        code: "EXPORT_NAME",
        message: "The name of the export must end with .json".into(),
    }
}

#[derive(sqlx::FromRow)]
struct FileRow {
    fingerprint: Option<String>,
    position_sec: Option<i64>,
    duration_sec: Option<i64>,
    completed: Option<bool>,
    last_watched_at: Option<String>,
}

impl SavedFilm {
    fn new(film: Film, files: Vec<FileRow>) -> Self {
        Self {
            title: film.title,
            original_title: film.original_title,
            release_year: film.release_year,
            synopsis: film.synopsis,
            runtime: film.runtime,
            rating: film.rating,
            genres: film.genres.0,
            directors: film.directors.0,
            cast: film.cast.0,
            tmdb_id: film.tmdb_id,
            match_state: film.match_state,
            // The user's own pictures stay behind, so there is nothing to lock.
            locked_fields: film
                .locked
                .0
                .into_iter()
                .filter(|field| ![Field::Poster, Field::Backdrop].contains(field))
                .collect(),
            favorited_at: film.favorited_at,
            watchlisted_at: film.watchlisted_at,
            hidden_at: film.hidden_at,
            created_at: film.created_at,
            files: files.into_iter().map(SavedFile::from).collect(),
        }
    }
}

impl From<FileRow> for SavedFile {
    fn from(row: FileRow) -> Self {
        Self {
            fingerprint: row.fingerprint,
            progress: row.last_watched_at.map(|last_watched_at| SavedProgress {
                position_sec: row.position_sec.unwrap_or(0),
                duration_sec: row.duration_sec,
                completed: row.completed.unwrap_or(false),
                last_watched_at,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::{Value, json};

    use super::*;
    use crate::{
        scanner::tests::{Library, library},
        settings::{TMDB_API_KEY, update},
    };

    impl Library {
        fn export_path(&self) -> PathBuf {
            self.dir.path().join("library.json")
        }

        async fn export(&self) -> Value {
            let path = self.export_path();
            export(&self.ctx.pool, &path).await.unwrap();
            serde_json::from_slice(&std::fs::read(path).unwrap_or_default()).unwrap_or_default()
        }
    }

    async fn scanned(files: &[&str]) -> Library {
        let library = library().await;
        for file in files {
            library.write(file);
        }
        library.scan().await;
        library
    }

    #[tokio::test]
    async fn export_excludes_api_key() {
        let library = scanned(&["Dune (2021).mkv"]).await;
        update(&library.ctx.pool, TMDB_API_KEY, json!("secret123"))
            .await
            .unwrap();
        let export = library.export().await;
        assert_eq!(export["films"][0]["title"], "Dune");
        let text = std::fs::read_to_string(library.export_path()).unwrap();
        assert!(!text.contains("secret123"));
        assert!(!text.contains("mkv"), "file names are private");
    }

    #[tokio::test]
    async fn export_replaces_only_its_own_kind_of_file() {
        let library = scanned(&["Dune (2021).mkv"]).await;
        let film = library.dir.path().join("Dune (2021).mkv");
        let error = export(&library.ctx.pool, &film).await.unwrap_err();
        assert_eq!(error.code(), "EXPORT_NAME");
        assert_eq!(std::fs::read(film).unwrap(), b"Dune (2021).mkv");
        library.export().await;
        assert_eq!(library.export().await["films"][0]["title"], "Dune");
    }
}
