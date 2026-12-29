use std::{path::Path, slice::from_ref};

use chrono::DateTime;
use serde::{Deserialize, Serialize};
use sqlx::{SqliteConnection, SqlitePool};

use crate::{
    artwork::Artwork,
    db::begin_write,
    error::{AppError, AppResult},
    metadata::{Field, Film, MoviePatch, change_film, move_to_title, queue_if_unknown},
    movies::Kind,
    scanner::{add_title, find_movie, find_series, now},
    series::PLACES,
    volume::{local_dir, local_file},
};

const FORMAT: &str = "reelvault-library";
/// 2 knows series. Everything it added may be missing, so 1 can still be read.
const VERSION: u32 = 2;
const MAX_SIZE: u64 = 500 * 1024 * 1024;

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
    #[serde(default = "film")]
    kind: Kind,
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

/// Every title was a film in version 1.
fn film() -> Kind {
    Kind::Movie
}

/// A file is known by its fingerprint. Its name and place are private and not needed.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedFile {
    fingerprint: Option<String>,
    season: Option<i64>,
    episode: Option<i64>,
    episode_end: Option<i64>,
    /// The user put it there, so it goes there in the other library too.
    #[serde(default)]
    placement_locked: bool,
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

/// How many films of the file are in this library.
#[derive(Debug, PartialEq, Serialize)]
pub struct ImportSummary {
    pub matched: usize,
    pub unmatched: usize,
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
            "SELECT f.fingerprint, f.season, f.episode, f.episode_end, f.placement_locked, p.position_sec, p.duration_sec, p.completed, p.last_watched_at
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
    season: Option<i64>,
    episode: Option<i64>,
    episode_end: Option<i64>,
    placement_locked: bool,
    position_sec: Option<i64>,
    duration_sec: Option<i64>,
    completed: Option<bool>,
    last_watched_at: Option<String>,
}

impl SavedFilm {
    fn new(film: Film, files: Vec<FileRow>) -> Self {
        Self {
            kind: film.kind,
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
            season: row.season,
            episode: row.episode,
            episode_end: row.episode_end,
            placement_locked: row.placement_locked,
            progress: row.last_watched_at.map(|last_watched_at| SavedProgress {
                position_sec: row.position_sec.unwrap_or(0),
                duration_sec: row.duration_sec,
                completed: row.completed.unwrap_or(false),
                last_watched_at,
            }),
        }
    }
}

/// Brings back what an export says about films that are in this library, all of it or nothing.
pub async fn import(pool: &SqlitePool, artwork: &Artwork, path: &Path) -> AppResult<ImportSummary> {
    let films = read(path)?;
    let mut summary = ImportSummary {
        matched: 0,
        unmatched: 0,
    };
    let mut unused = Vec::new();
    let mut tx = begin_write(pool).await?;
    for saved in &films {
        let mut known = Vec::with_capacity(saved.files.len());
        for file in &saved.files {
            known.push(KnownFile::find(&mut tx, file).await?);
        }
        // Files the user moved in the other library and not in this one.
        let moves: Vec<(&SavedFile, &KnownFile)> = saved
            .files
            .iter()
            .zip(&known)
            .filter_map(|(file, known)| Some((file, known.as_ref()?)))
            .filter(|(file, known)| file.placement_locked && !known.placement_locked)
            .collect();
        let mut title = find(&mut tx, saved, &known).await?;
        if title.is_none() && !moves.is_empty() {
            let (year, runtime) = (saved.release_year, saved.runtime);
            let id = add_title(&mut tx, saved.kind, &saved.title, year, runtime).await?;
            title = Some((id, false));
        }
        if title.is_none() && known.iter().all(Option::is_none) {
            summary.unmatched += 1;
            continue;
        }
        summary.matched += 1;
        if let Some((movie_id, _)) = &title {
            for (file, known) in &moves {
                file.place(&mut tx, &known.id).await?;
                unused.extend(move_to_title(&mut tx, from_ref(&known.id), movie_id).await?);
            }
            unused.extend(change_film(&mut tx, movie_id, |film| film.restore(saved)).await?);
            if !moves.is_empty() {
                queue_if_unknown(&mut tx, movie_id).await?;
            }
        }
        for (file, known) in saved.files.iter().zip(known) {
            let Some(progress) = &file.progress else {
                continue;
            };
            let id = match (known, &title) {
                (Some(known), _) => Some(known.id),
                // Another copy: its best file goes on where the old one stopped.
                (None, Some((movie_id, _))) if saved.kind == Kind::Series => {
                    best_file(&mut tx, movie_id, file.season, file.episode).await?
                }
                (None, Some((movie_id, true))) => best_file(&mut tx, movie_id, None, None).await?,
                _ => None,
            };
            if let Some(id) = id {
                progress.restore(&mut tx, &id).await?;
            }
        }
    }
    tx.commit().await?;
    for picture in unused {
        artwork.remove_custom(&picture);
    }
    Ok(summary)
}

/// The title an export talks about, and whether only its name gave it away. None as well when its
/// files are here as something else: a film of an old export can be an episode by now.
async fn find(
    conn: &mut SqliteConnection,
    saved: &SavedFilm,
    known: &[Option<KnownFile>],
) -> AppResult<Option<(String, bool)>> {
    let same = saved.files.iter().zip(known).find_map(|(file, known)| {
        let known = known.as_ref()?;
        // A file the user moved, here or there, says nothing about the series around it.
        let moved = file.placement_locked || known.placement_locked;
        let same = known.kind == saved.kind && (known.kind == Kind::Movie || !moved);
        same.then(|| known.movie_id.clone())
    });
    if let Some(movie_id) = same {
        return Ok(Some((movie_id, false)));
    }
    for title in [Some(&saved.title), saved.original_title.as_ref()]
        .into_iter()
        .flatten()
    {
        let found = match (saved.kind, saved.release_year) {
            (Kind::Series, year) => find_series(conn, title, year).await?,
            (Kind::Movie, Some(year)) => find_movie(conn, title, year).await?,
            // Too many films share a title.
            (Kind::Movie, None) => None,
        };
        if let Some(movie_id) = found {
            return Ok(Some((movie_id, true)));
        }
    }
    Ok(None)
}

/// The best file of a film, or of one episode.
async fn best_file(
    conn: &mut SqliteConnection,
    movie_id: &str,
    season: Option<i64>,
    episode: Option<i64>,
) -> AppResult<Option<String>> {
    Ok(sqlx::query_scalar(
        "SELECT f.id FROM media_file f JOIN movie m ON m.id = f.movie_id
         WHERE m.id = ? AND (m.kind = 'movie' OR (f.season = ? AND f.episode = ?))
         ORDER BY f.width * f.height DESC NULLS LAST, f.file_name LIMIT 1",
    )
    .bind(movie_id)
    .bind(season)
    .bind(episode)
    .fetch_optional(conn)
    .await?)
}

/// A file here with the same content as one in the export.
#[derive(sqlx::FromRow)]
struct KnownFile {
    id: String,
    movie_id: String,
    kind: Kind,
    placement_locked: bool,
}

impl KnownFile {
    async fn find(conn: &mut SqliteConnection, file: &SavedFile) -> AppResult<Option<Self>> {
        Ok(sqlx::query_as(
            "SELECT f.id, f.movie_id, m.kind, f.placement_locked FROM media_file f JOIN movie m ON m.id = f.movie_id
             WHERE f.fingerprint = ? ORDER BY f.status = 'available' DESC LIMIT 1",
        )
        .bind(&file.fingerprint)
        .fetch_optional(conn)
        .await?)
    }
}

/// Reads an export and checks all of it, before anything changes.
fn read(path: &Path) -> AppResult<Vec<SavedFilm>> {
    let invalid = || AppError::Known {
        code: "INVALID_IMPORT",
        message: "This file is not an export of ReelVault, or it is damaged".into(),
    };
    let path = local_file(path)?;
    // Someone may pick a film by mistake.
    if std::fs::metadata(&path)?.len() > MAX_SIZE {
        return Err(invalid());
    }
    let export: Export = serde_json::from_slice(&std::fs::read(&path)?).map_err(|_| invalid())?;
    let good = export.format == FORMAT
        && (1..=VERSION).contains(&export.version)
        && export.films.iter().all(SavedFilm::is_valid);
    good.then_some(export.films).ok_or_else(invalid)
}

/// Whether this is a time as the database has it. Times are sorted as text there.
fn is_time(text: &str) -> bool {
    text.ends_with('Z') && DateTime::parse_from_rfc3339(text).is_ok()
}

impl SavedFilm {
    fn is_valid(&self) -> bool {
        let times = [&self.favorited_at, &self.watchlisted_at, &self.hidden_at];
        self.patch(&[]).checked().is_ok()
            && is_time(&self.created_at)
            && times.into_iter().flatten().all(|time| is_time(time))
            && self.files.iter().all(|file| {
                file.is_placed_well()
                    && file
                        .progress
                        .as_ref()
                        .is_none_or(|p| p.position_sec >= 0 && is_time(&p.last_watched_at))
            })
    }

    /// What the export knows, or what the user emptied on purpose, except for the fields to keep.
    fn patch(&self, keep: &[Field]) -> MoviePatch {
        let takes = |field, known: bool| {
            (known || self.locked_fields.contains(&field)) && !keep.contains(&field)
        };
        MoviePatch {
            title: takes(Field::Title, true).then(|| self.title.clone()),
            original_title: takes(Field::OriginalTitle, self.original_title.is_some())
                .then(|| self.original_title.clone()),
            release_year: takes(Field::ReleaseYear, self.release_year.is_some())
                .then_some(self.release_year),
            synopsis: takes(Field::Synopsis, self.synopsis.is_some())
                .then(|| self.synopsis.clone()),
            runtime: takes(Field::Runtime, self.runtime.is_some()).then_some(self.runtime),
            rating: takes(Field::Rating, self.rating.is_some()).then_some(self.rating),
            genres: takes(Field::Genres, !self.genres.is_empty()).then(|| self.genres.clone()),
            directors: takes(Field::Directors, !self.directors.is_empty())
                .then(|| self.directors.clone()),
            cast: takes(Field::Cast, !self.cast.is_empty()).then(|| self.cast.clone()),
        }
    }
}

impl Film {
    /// Takes over what an export says, except for fields the user locked in this library.
    fn restore(&mut self, saved: &SavedFilm) {
        let mut locked = self.locked.0.clone();
        self.edit(saved.patch(&locked));
        for field in &saved.locked_fields {
            if !locked.contains(field) {
                locked.push(*field);
            }
        }
        self.locked.0 = locked;

        if saved.tmdb_id.is_some() && self.tmdb_id != saved.tmdb_id {
            self.tmdb_id.clone_from(&saved.tmdb_id);
            // The export has no pictures. A lookup brings those of this film.
            self.match_state = "pending".into();
        } else if saved.match_state == "manual" && self.tmdb_id.is_none() {
            self.match_state = "manual".into();
        }
        for (mine, theirs) in [
            (&mut self.favorited_at, &saved.favorited_at),
            (&mut self.watchlisted_at, &saved.watchlisted_at),
            (&mut self.hidden_at, &saved.hidden_at),
        ] {
            if mine.is_none() {
                mine.clone_from(theirs);
            }
        }
        self.created_at = self.created_at.clone().min(saved.created_at.clone());
    }
}

impl SavedFile {
    /// Only what the database takes.
    fn is_placed_well(&self) -> bool {
        let numbers = [self.season, self.episode, self.episode_end];
        numbers
            .iter()
            .flatten()
            .all(|number| PLACES.contains(number))
            && (self.episode.is_none() || self.season.is_some())
            && (self.episode_end.is_none() || self.episode_end > self.episode)
    }

    /// Gives a file here the number it has in the export. Scans and lookups leave it there.
    async fn place(&self, conn: &mut SqliteConnection, media_id: &str) -> AppResult<()> {
        sqlx::query(
            "UPDATE media_file SET season = ?, episode = ?, episode_end = ?, placement_locked = 1 WHERE id = ?",
        )
        .bind(self.season)
        .bind(self.episode)
        .bind(self.episode_end)
        .bind(media_id)
        .execute(conn)
        .await?;
        Ok(())
    }
}

impl SavedProgress {
    /// The latest visit counts, here or in the export.
    async fn restore(&self, conn: &mut SqliteConnection, media_id: &str) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO watch_progress (media_file_id, position_sec, duration_sec, completed, last_watched_at)
             VALUES (?, ?, ?, ?, ?)
             ON CONFLICT (media_file_id) DO UPDATE SET position_sec = excluded.position_sec,
                duration_sec = excluded.duration_sec, completed = excluded.completed,
                last_watched_at = excluded.last_watched_at
             WHERE excluded.last_watched_at > last_watched_at",
        )
        .bind(media_id)
        .bind(self.position_sec)
        .bind(self.duration_sec)
        .bind(self.completed)
        .bind(&self.last_watched_at)
        .execute(conn)
        .await?;
        Ok(())
    }
}

pub mod commands {
    use std::path::PathBuf;

    use sqlx::SqlitePool;
    use tauri::{AppHandle, State};

    use super::ImportSummary;
    use crate::{
        error::AppResult,
        metadata::{self, Metadata},
        scanner::Scanner,
    };

    #[tauri::command]
    pub async fn export_library(pool: State<'_, SqlitePool>, path: PathBuf) -> AppResult<()> {
        super::export(&pool, &path).await
    }

    #[tauri::command]
    pub async fn import_library(
        app: AppHandle,
        scanner: State<'_, Scanner>,
        metadata: State<'_, Metadata>,
        path: PathBuf,
    ) -> AppResult<ImportSummary> {
        // A scan writes the same films, so only one of them may run.
        let _running = scanner.begin()?;
        let summary = super::import(&metadata.pool, &metadata.artwork, &path).await?;
        metadata::commands::wake(&app);
        Ok(summary)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::{Value, json};

    use super::*;
    use crate::{
        movies::{get_movies, set_favorite},
        playback::save_progress,
        scanner::tests::{Library, library},
        series::{Target, make_film, place_episodes},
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

        async fn import(&self, content: &[u8]) -> AppResult<ImportSummary> {
            let path = self.export_path();
            std::fs::write(&path, content).unwrap();
            let artwork = Artwork::new(self.dir.path().join("artwork"));
            import(&self.ctx.pool, &artwork, &path).await
        }

        async fn run(&self, sql: &'static str) {
            sqlx::raw_sql(sql).execute(&self.ctx.pool).await.unwrap();
        }

        async fn text(&self, sql: &'static str) -> Option<String> {
            sqlx::query_scalar(sql)
                .fetch_one(&self.ctx.pool)
                .await
                .unwrap()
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

    const DUNE: &str = "SELECT id FROM movie WHERE title LIKE 'Dune%'";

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

    #[tokio::test]
    async fn import_matches_by_fingerprint_then_title_and_year() {
        let old = scanned(&["dune.mkv", "Heat (1995).mkv", "Gone (2012).mkv"]).await;
        old.run(
            "UPDATE movie SET title = 'Dune', release_year = 2021, synopsis = 'Spice.' WHERE title = 'dune';
             UPDATE movie SET synopsis = 'Coffee.' WHERE title = 'Heat'",
        )
        .await;
        let content = serde_json::to_vec(&old.export().await).unwrap();

        // The same file under a name that says nothing, and another copy of Heat.
        let new = library().await;
        std::fs::write(new.dir.path().join("x1.mkv"), "dune.mkv").unwrap();
        new.write("other/heat 1995 remastered.mkv");
        new.scan().await;
        new.run("UPDATE movie SET title = 'HEAT!' WHERE release_year = 1995")
            .await;

        let summary = new.import(&content).await.unwrap();
        let expected = ImportSummary {
            matched: 2,
            unmatched: 1,
        };
        assert_eq!(summary, expected);
        let films = "SELECT group_concat(title || ':' || synopsis) FROM (SELECT * FROM movie ORDER BY title)";
        assert_eq!(new.text(films).await.unwrap(), "Dune:Spice.,Heat:Coffee.");
        // Search finds the film by its new title.
        let query = serde_json::from_value(json!({ "text": "dune" })).unwrap();
        assert_eq!(get_movies(&new.ctx.pool, &query).await.unwrap().total, 1);
    }

    #[tokio::test]
    async fn import_does_not_overwrite_locked_fields() {
        let library = scanned(&["Dune (2021).mkv"]).await;
        library
            .run("UPDATE movie SET synopsis = 'Theirs.', rating = 5, locked_fields_json = '[\"rating\"]'")
            .await;
        let content = serde_json::to_vec(&library.export().await).unwrap();
        library
            .run("UPDATE movie SET synopsis = 'Mine.', rating = 9, locked_fields_json = '[\"synopsis\"]'")
            .await;
        library.import(&content).await.unwrap();
        let film = "SELECT synopsis || rating || locked_fields_json FROM movie";
        assert_eq!(
            library.text(film).await.unwrap(),
            // The rating was locked in the export, so it stays locked here.
            "Mine.5.0[\"synopsis\",\"rating\"]"
        );
    }

    #[tokio::test]
    async fn import_brings_back_what_the_user_did() {
        let old = scanned(&["Dune (2021).mkv", "Heat (1995).mkv"]).await;
        let id = old.text(DUNE).await.unwrap();
        set_favorite(&old.ctx.pool, &id, true).await.unwrap();
        old.run("UPDATE movie SET hidden_at = '2026-01-01T00:00:00.000Z', tmdb_id = '949', match_state = 'matched' WHERE title = 'Heat'")
            .await;
        let file = "SELECT id FROM media_file WHERE file_name LIKE 'Dune%'";
        save_progress(&old.ctx.pool, &old.text(file).await.unwrap(), 600, None)
            .await
            .unwrap();
        let content = serde_json::to_vec(&old.export().await).unwrap();

        // Heat is the same file. Dune is another copy, so it is found by its name.
        let new = library().await;
        new.write("Heat (1995).mkv");
        new.write("films/Dune (2021).mkv");
        new.scan().await;
        new.import(&content).await.unwrap();
        let dune = "SELECT (favorited_at IS NOT NULL) || ':' || position_sec FROM watch_progress p
             JOIN media_file f ON f.id = p.media_file_id JOIN movie m ON m.id = f.movie_id WHERE m.title = 'Dune'";
        assert_eq!(new.text(dune).await.unwrap(), "1:600");
        // Its poster is not in the export, so the film waits for a lookup.
        let heat = "SELECT hidden_at || tmdb_id || match_state FROM movie WHERE title = 'Heat'";
        assert_eq!(
            new.text(heat).await.unwrap(),
            "2026-01-01T00:00:00.000Z949pending"
        );

        // What was watched later on this computer counts.
        let progress = "SELECT CAST(position_sec AS TEXT) FROM watch_progress";
        save_progress(&new.ctx.pool, &new.text(file).await.unwrap(), 900, None)
            .await
            .unwrap();
        new.import(&content).await.unwrap();
        assert_eq!(new.text(progress).await.unwrap(), "900");
    }

    /// Every title with its marks and files: `title kind favorite [season x episode:position]`.
    async fn state(library: &Library) -> Vec<String> {
        sqlx::query_scalar(
            "SELECT m.title || ' ' || m.kind || iif(m.favorited_at IS NULL, '', ' favorite') || ' '
                || group_concat(coalesce(f.season || 'x' || f.episode, '-') || iif(f.placement_locked, '!', '')
                    || coalesce(':' || p.position_sec, ''), ' ' ORDER BY f.season, f.episode)
             FROM movie m JOIN media_file f ON f.movie_id = m.id
             LEFT JOIN watch_progress p ON p.media_file_id = f.id
             GROUP BY m.id ORDER BY m.title",
        )
        .fetch_all(&library.ctx.pool)
        .await
        .unwrap()
    }

    const SAMUDRA: [&str; 3] = ["Samudra - 01.mkv", "Samudra - 02.mkv", "Samudra - 03.mkv"];

    /// Watches the first episodes, each up to its number times 100 seconds.
    async fn watch(library: &Library, episodes: i64) {
        sqlx::query(
            "INSERT INTO watch_progress (media_file_id, position_sec, duration_sec, last_watched_at)
             SELECT id, episode * 100, 7200, '2026-01-01T00:00:00.000Z' FROM media_file WHERE episode <= ?",
        )
        .bind(episodes)
        .execute(&library.ctx.pool)
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn series_round_trip() {
        let old = scanned(&SAMUDRA).await;
        old.run("UPDATE movie SET favorited_at = '2026-01-01T00:00:00.000Z'")
            .await;
        watch(&old, 2).await;
        let export = old.export().await;
        assert_eq!(export["version"], 2);
        let series = &export["films"][0];
        assert_eq!(series["kind"], "series");
        let mut files = series["files"].as_array().unwrap().clone();
        files.sort_by_key(|file| file["episode"].as_i64());
        let place = |file: &Value| {
            let (season, episode) = (&file["season"], &file["episode"]);
            json!([season, episode, file["episodeEnd"], file["placementLocked"]])
        };
        assert_eq!(place(&files[2]), json!([1, 3, null, false]));

        let new = scanned(&SAMUDRA).await;
        let summary = new.import(&serde_json::to_vec(&export).unwrap()).await;
        assert_eq!(summary.unwrap().matched, 1);
        assert_eq!(
            state(&new).await,
            ["Samudra series favorite 1x1:100 1x2:200 1x3"]
        );
    }

    #[tokio::test]
    async fn version_1_still_imports() {
        let library = scanned(&["Dune (2021).mkv"]).await;
        library.run("UPDATE movie SET synopsis = 'Old.'").await;
        let mut export = library.export().await;
        export["version"] = json!(1);
        let film = export["films"][0].as_object_mut().unwrap();
        film.remove("kind");
        for file in film["files"].as_array_mut().unwrap() {
            file.as_object_mut()
                .unwrap()
                .retain(|key, _| ["fingerprint", "progress"].contains(&key.as_str()));
        }
        library.run("UPDATE movie SET synopsis = 'New.'").await;
        let content = serde_json::to_vec(&export).unwrap();
        assert_eq!(library.import(&content).await.unwrap().matched, 1);
        let synopsis = library.text("SELECT synopsis FROM movie").await;
        assert_eq!(synopsis.unwrap(), "Old.");
    }

    #[tokio::test]
    async fn version_3_is_refused() {
        let library = scanned(&["Dune (2021).mkv"]).await;
        let mut export = library.export().await;
        export["version"] = json!(3);
        let content = serde_json::to_vec(&export).unwrap();
        let error = library.import(&content).await.unwrap_err();
        assert_eq!(error.code(), "INVALID_IMPORT");
    }

    #[tokio::test]
    async fn old_export_of_episode_films_restores_progress_only() {
        let old = scanned(&SAMUDRA).await;
        watch(&old, 2).await;
        let mut export = old.export().await;
        // Before ReelVault knew series, every episode was a film.
        let series = export["films"][0].clone();
        let films = series["files"].as_array().unwrap().iter().map(|file| {
            let mut film = series.clone();
            film.as_object_mut().unwrap().remove("kind");
            film["title"] = json!(format!("Samudra - 0{}", file["episode"]));
            film["synopsis"] = json!("Only this one.");
            film["favoritedAt"] = json!("2026-01-01T00:00:00.000Z");
            film["files"] =
                json!([{ "fingerprint": file["fingerprint"], "progress": file["progress"] }]);
            film
        });
        export["films"] = films.collect();
        export["version"] = json!(1);

        let new = scanned(&SAMUDRA).await;
        let content = serde_json::to_vec(&export).unwrap();
        assert_eq!(new.import(&content).await.unwrap().matched, 3);
        assert_eq!(state(&new).await, ["Samudra series 1x1:100 1x2:200 1x3"]);
        assert_eq!(new.text("SELECT synopsis FROM movie").await, None);
    }

    #[tokio::test]
    async fn other_copy_of_a_series_matches_by_number() {
        let old = scanned(&SAMUDRA).await;
        old.write("Samudra - 04.mkv");
        old.write("Samudra - NCOP1.mkv");
        old.scan().await;
        old.run("UPDATE movie SET favorited_at = '2026-01-01T00:00:00.000Z'")
            .await;
        watch(&old, 4).await;
        old.run("DELETE FROM watch_progress WHERE position_sec = 100;
             INSERT INTO watch_progress SELECT id, 50, 90, 0, '2026-02-01T00:00:00.000Z' FROM media_file WHERE episode IS NULL")
            .await;
        let content = serde_json::to_vec(&old.export().await).unwrap();

        // Other files, and only three of them.
        let new = scanned(
            &SAMUDRA
                .map(|file| ["Anime/", file].concat())
                .each_ref()
                .map(|f| f.as_str()),
        )
        .await;
        assert_eq!(new.import(&content).await.unwrap().matched, 1);
        assert_eq!(
            state(&new).await,
            ["Samudra series favorite 1x1 1x2:200 1x3:300"]
        );
    }

    /// Puts the file of an episode somewhere else, as the user does.
    async fn place(library: &Library, episode: i64, title: &str, season: i64, first: i64) {
        let id: String =
            sqlx::query_scalar("SELECT id FROM media_file WHERE season = 1 AND episode = ?")
                .bind(episode)
                .fetch_one(&library.ctx.pool)
                .await
                .unwrap();
        let target = Target::NewTitle(title.into());
        place_episodes(&library.ctx.pool, &[id], target, season, first)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn locked_placement_comes_back() {
        let files = [1, 2, 3, 4, 5].map(|n| format!("Samudra - 0{n}.mkv"));
        let files = files.each_ref().map(|file| file.as_str());
        let old = scanned(&files).await;
        watch(&old, 5).await;
        let film = "SELECT id FROM media_file WHERE episode = 2";
        make_film(&old.ctx.pool, &old.text(film).await.unwrap())
            .await
            .unwrap();
        place(&old, 3, "Lautan", 1, 1).await;
        place(&old, 5, "Samudra", 2, 1).await;
        old.run("UPDATE movie SET favorited_at = '2026-01-01T00:00:00.000Z', hidden_at = '2026-01-01T00:00:00.000Z'
             WHERE title = 'Lautan'")
            .await;
        let expected = [
            "Lautan series favorite 1x1!:300",
            "Samudra series 1x1:100 1x4:400 2x1!:500",
            "Samudra - 02 movie -!:200",
        ];
        assert_eq!(state(&old).await, expected);
        let content = serde_json::to_vec(&old.export().await).unwrap();

        let new = scanned(&files).await;
        // Twice, because the second time everything is in place already.
        for _ in 0..2 {
            assert_eq!(new.import(&content).await.unwrap().matched, 3);
            assert_eq!(state(&new).await, expected);
            new.scan().await;
            assert_eq!(state(&new).await, expected);
        }
        let hidden = "SELECT group_concat(title) FROM movie WHERE hidden_at IS NOT NULL";
        assert_eq!(new.text(hidden).await.unwrap(), "Lautan");
    }

    #[tokio::test]
    async fn placement_in_this_library_wins() {
        let old = scanned(&SAMUDRA).await;
        watch(&old, 3).await;
        place(&old, 3, "Lautan", 1, 1).await;
        let content = serde_json::to_vec(&old.export().await).unwrap();

        // Here the user moved two of them, one of which the export has in its first place.
        let new = scanned(&SAMUDRA).await;
        place(&new, 3, "Karang", 3, 9).await;
        place(&new, 1, "Karang", 3, 1).await;
        new.import(&content).await.unwrap();
        assert_eq!(
            state(&new).await,
            ["Karang series 3x1!:100 3x9!:300", "Samudra series 1x2:200"]
        );
    }

    #[tokio::test]
    async fn invalid_file_changes_nothing() {
        let library = scanned(&["Dune (2021).mkv", "Heat (1995).mkv"]).await;
        library.run("UPDATE movie SET synopsis = 'Old.'").await;
        let good = library.export().await;
        library.run("UPDATE movie SET synopsis = 'New.'").await;
        let broken = |change: &dyn Fn(&mut Value)| {
            let mut export = good.clone();
            change(&mut export);
            serde_json::to_vec(&export).unwrap()
        };
        let time = "yesterday";
        for content in [
            b"not json".to_vec(),
            b"{}".to_vec(),
            serde_json::to_vec(&good).unwrap()[..200].to_vec(),
            broken(&|e| e["format"] = json!("other")),
            // The first film is fine each time. It must not change either.
            broken(&|e| e["films"][1]["title"] = json!(" ")),
            broken(&|e| e["films"][1]["rating"] = json!(11)),
            broken(&|e| e["films"][1]["createdAt"] = json!(time)),
            broken(&|e| e["films"][1]["favoritedAt"] = json!(time)),
            broken(&|e| e["films"][1]["kind"] = json!("podcast")),
            broken(&|e| e["films"][1]["files"][0]["season"] = json!(-1)),
            broken(&|e| e["films"][1]["files"][0]["episode"] = json!(1)),
            broken(&|e| {
                let file = &mut e["films"][1]["files"][0];
                file["season"] = json!(1);
                file["episode"] = json!(5);
                file["episodeEnd"] = json!(5);
            }),
            broken(&|e| {
                e["films"][1]["files"][0]["progress"] = json!({
                    "positionSec": -1, "durationSec": 60, "completed": false, "lastWatchedAt": "2026-01-01T00:00:00Z",
                })
            }),
        ] {
            let error = library.import(&content).await.unwrap_err();
            assert_eq!(error.code(), "INVALID_IMPORT");
        }
        let synopses = "SELECT group_concat(synopsis) FROM movie";
        assert_eq!(library.text(synopses).await.unwrap(), "New.,New.");
    }
}
