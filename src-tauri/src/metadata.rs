use std::{
    collections::{BTreeMap, HashSet, btree_map::Entry},
    path::Path,
};

use reqwest::Client;
use serde::{Deserialize, Deserializer, Serialize};
use sqlx::{SqliteConnection, SqlitePool, types::Json};
use tokio::sync::Notify;

use crate::{
    artwork::Artwork,
    db::begin_write,
    episode::read_known,
    error::{AppError, AppResult},
    movies::{Kind, unknown_movie},
    scanner::{now, reindex_movie, unindex_movie},
    settings::{TMDB_API_KEY, get_setting, settings},
    tmdb::{
        Candidate, MatchDecision, MetadataProvider, ProviderEpisode, ProviderMovie, Servers, Tmdb,
        choose, choose_series, client, continue_count, is_same_title,
    },
};

/// The queue stops after this many films in a row went wrong.
const MAX_FAILURES: usize = 5;

/// What the user can edit. An edited field is locked: lookups leave it alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Field {
    Title,
    OriginalTitle,
    ReleaseYear,
    Synopsis,
    Runtime,
    Rating,
    Genres,
    Directors,
    Cast,
    Poster,
    Backdrop,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ArtworkKind {
    Poster,
    Backdrop,
}

/// Edits by the user. A field left out stays as it is, `null` empties it.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct MoviePatch {
    pub title: Option<String>,
    #[serde(deserialize_with = "given")]
    pub original_title: Option<Option<String>>,
    #[serde(deserialize_with = "given")]
    pub release_year: Option<Option<i32>>,
    #[serde(deserialize_with = "given")]
    pub synopsis: Option<Option<String>>,
    #[serde(deserialize_with = "given")]
    pub runtime: Option<Option<i64>>,
    #[serde(deserialize_with = "given")]
    pub rating: Option<Option<f64>>,
    pub genres: Option<Vec<String>>,
    pub directors: Option<Vec<String>>,
    pub cast: Option<Vec<String>>,
}

/// Tells `null` from a field that is not there.
fn given<'de, D: Deserializer<'de>, T: Deserialize<'de>>(value: D) -> Result<Option<T>, D::Error> {
    T::deserialize(value).map(Some)
}

/// How far the queue is. It has ended when `done` reaches `total`, or when there is an error.
#[derive(Debug, Clone, Serialize)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
    pub error: Option<AppError>,
}

pub enum Event<'a> {
    Progress(Progress),
    Updated(&'a str),
}

/// Fills films with details from TMDB. The queue is every film with `match_state = 'pending'`,
/// so it survives a restart and a lost connection.
pub struct Metadata {
    pub pool: SqlitePool,
    pub artwork: Artwork,
    client: Client,
    servers: Servers,
    wake: Notify,
}

impl Metadata {
    pub fn new(pool: SqlitePool, artwork: Artwork, servers: Servers) -> AppResult<Self> {
        Ok(Self {
            pool,
            artwork,
            client: client()?,
            servers,
            wake: Notify::new(),
        })
    }

    /// Runs the queue soon. Asking again while it runs starts it once more afterwards.
    pub fn wake(&self) {
        self.wake.notify_one();
    }

    /// Ready to ask, or the reason why the app may not.
    async fn provider(&self) -> AppResult<Tmdb> {
        let settings = settings(&self.pool).await?;
        if !settings.metadata_enabled {
            return Err(AppError::Known {
                code: "METADATA_DISABLED",
                message: "Looking films up is turned off".into(),
            });
        }
        let key = get_setting(&self.pool, TMDB_API_KEY).await?;
        Ok(Tmdb {
            client: self.client.clone(),
            servers: self.servers.clone(),
            key: key.ok_or_else(|| AppError::Known {
                code: "TMDB_KEY_MISSING",
                message: "There is no TMDB API key yet".into(),
            })?,
            language: settings.language,
        })
    }

    /// Finds one film on TMDB, or refreshes it when it was found before.
    pub async fn look_up(&self, movie_id: &str) -> AppResult<()> {
        let tmdb = self.provider().await?;
        let (kind, title, year, known_id): (Kind, String, Option<i32>, Option<String>) =
            sqlx::query_as("SELECT kind, title, release_year, tmdb_id FROM movie WHERE id = ?")
                .bind(movie_id)
                .fetch_optional(&self.pool)
                .await?
                .ok_or_else(unknown_movie)?;
        if let Some(id) = known_id {
            return match self.fill(&tmdb, movie_id, &id).await {
                // TMDB dropped it. What it said before is still the best there is.
                Err(error) if error.code() == "TMDB_NOT_FOUND" => {
                    self.set_state(movie_id, "matched").await
                }
                result => result,
            };
        }
        let decision = match kind {
            Kind::Movie => choose(&tmdb.search(kind, &title, year).await?, &title, year),
            Kind::Series => find_series(&tmdb, &title, year).await?,
        };
        match decision {
            MatchDecision::Auto(id) => self.fill(&tmdb, movie_id, &id).await,
            MatchDecision::Review => self.set_state(movie_id, "needs_review").await,
            MatchDecision::None => self.set_state(movie_id, "not_found").await,
        }
    }

    /// Films or series to choose from. The user may have changed title and year first.
    pub async fn search(
        &self,
        kind: Kind,
        title: &str,
        year: Option<i32>,
    ) -> AppResult<Vec<Candidate>> {
        self.provider().await?.search(kind, title, year).await
    }

    /// Takes the film the user picked.
    pub async fn apply(&self, movie_id: &str, candidate_id: &str) -> AppResult<()> {
        self.fill(&self.provider().await?, movie_id, candidate_id)
            .await
    }

    /// Looks up every waiting film, one by one. Stops when TMDB cannot be used.
    pub async fn run_queue(&self, report: impl Fn(Event)) {
        // Off, or no key yet. Nothing is wrong, so nothing is reported.
        if self.provider().await.is_err() {
            return;
        }
        let mut tried = HashSet::new();
        let (mut done, mut failures) = (0, 0);
        loop {
            let waiting = match self.waiting().await {
                Ok(ids) => ids,
                Err(error) => return eprintln!("metadata queue failed: {error}"),
            };
            // Films may have joined since the last round. Those that failed wait for the next run.
            let round: Vec<_> = waiting
                .into_iter()
                .filter(|id| !tried.contains(id))
                .collect();
            if round.is_empty() {
                return;
            }
            let total = done + round.len();
            let progress = |done, error| Event::Progress(Progress { done, total, error });
            report(progress(done, None));
            for id in round {
                match self.look_up(&id).await {
                    Ok(()) => {
                        failures = 0;
                        report(Event::Updated(&id));
                    }
                    Err(error) => {
                        // A known error is about the connection or the key, not about this film.
                        let hopeless = matches!(error, AppError::Known { code, .. } if !["MOVIE_UNKNOWN", "TMDB_NOT_FOUND"].contains(&code));
                        failures += 1;
                        if hopeless || failures == MAX_FAILURES {
                            return report(progress(done, Some(error)));
                        }
                        eprintln!("metadata lookup failed: {error}");
                    }
                }
                tried.insert(id);
                done += 1;
                report(progress(done, None));
            }
        }
    }

    /// Puts every film back in the queue, except those the user filled in by hand.
    pub async fn queue_all(&self) -> AppResult<()> {
        self.provider().await?;
        sqlx::query("UPDATE movie SET match_state = 'pending' WHERE match_state IN ('matched', 'needs_review', 'not_found')")
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn edit(&self, movie_id: &str, patch: MoviePatch) -> AppResult<()> {
        let patch = patch.checked()?;
        self.change(movie_id, |film| {
            film.edit(patch);
            // Filled in by hand, so there is nothing left to ask.
            if ["needs_review", "not_found"].contains(&&*film.match_state) {
                film.match_state = "manual".into();
            }
        })
        .await
    }

    /// Lets lookups change a field again. A film known to TMDB is queued to get its value back.
    pub async fn unlock(&self, movie_id: &str, field: Field) -> AppResult<()> {
        self.change(movie_id, |film| {
            film.locked.0.retain(|locked| *locked != field);
            if film.tmdb_id.is_some() {
                film.match_state = "pending".into();
            }
        })
        .await
    }

    pub async fn set_artwork(
        &self,
        movie_id: &str,
        kind: ArtworkKind,
        source: &Path,
    ) -> AppResult<()> {
        let path = self.artwork.add_custom(source)?;
        let result = self
            .change(movie_id, |film| {
                let (field, slot) = match kind {
                    ArtworkKind::Poster => (Field::Poster, &mut film.poster_path),
                    ArtworkKind::Backdrop => (Field::Backdrop, &mut film.backdrop_path),
                };
                *slot = Some(path.clone());
                film.lock(field);
            })
            .await;
        if result.is_err() {
            self.artwork.remove_custom(&path);
        }
        result
    }

    /// Takes over everything TMDB knows, except for locked fields. All of it or nothing.
    async fn fill(&self, tmdb: &Tmdb, movie_id: &str, tmdb_id: &str) -> AppResult<()> {
        let film = Film::load(&mut *self.pool.acquire().await?, movie_id).await?;
        let found = tmdb.details(film.kind, tmdb_id).await?;
        let numbering = match film.kind {
            Kind::Movie => None,
            Kind::Series => Some(self.number(tmdb, &film, &found).await?),
        };
        // Before the transaction, so a slow download never holds up a scan.
        let mut pictures = [None, None];
        for (picture, field, url) in [
            (0, Field::Poster, &found.poster_url),
            (1, Field::Backdrop, &found.backdrop_url),
        ] {
            if let Some(url) = url
                && !film.locked.contains(&field)
            {
                pictures[picture] = self.artwork.download(&self.client, url).await?;
            }
        }
        let [poster, backdrop] = pictures;

        let mut tx = begin_write(&self.pool).await?;
        // Before twins merge, because their files were counted too.
        let changed = match &numbering {
            Some(numbering) => {
                numbering.files != EpisodeFile::load(&mut tx, movie_id, &found.id).await?
            }
            None => false,
        };
        let unused =
            change_film(&mut tx, movie_id, |film| film.take(found, poster, backdrop)).await?;
        if let Some(numbering) = numbering {
            numbering.save(&mut tx, movie_id).await?;
        }
        if changed {
            // A scan was faster. What it brought is asked for next time.
            sqlx::query("UPDATE movie SET match_state = 'pending' WHERE id = ?")
                .bind(movie_id)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        for picture in unused {
            self.artwork.remove_custom(&picture);
        }
        Ok(())
    }

    /// Asks for the seasons that have files, and finds out where files belong whose name has no
    /// season: number 25 is the first of season 2 when season 1 has 24.
    async fn number(
        &self,
        tmdb: &Tmdb,
        film: &Film,
        series: &ProviderMovie,
    ) -> AppResult<Numbering> {
        let files =
            EpisodeFile::load(&mut *self.pool.acquire().await?, &film.id, &series.id).await?;
        // The places another series gave to the files mean nothing here.
        let start_over = film.tmdb_id.as_ref().is_some_and(|id| *id != series.id);
        let mut seasons = BTreeMap::new();
        let mut places = Vec::new();
        for file in &files {
            let episodes = season_of(tmdb, series, &mut seasons, file.season).await?;
            let is_known = episodes
                .iter()
                .any(|episode| episode.number == file.episode);
            if file.placement_locked || (is_known && !start_over) {
                continue;
            }
            let Some(name) = read_known(&file.rel_path).filter(|name| name.season.is_none()) else {
                continue;
            };
            let Some(number) = name.episode else {
                continue;
            };
            let mut place = None;
            if let Some((season, nth)) = continue_count(number, &series.seasons) {
                // Not the place itself, because a season may go on where the last one stopped.
                let episodes = season_of(tmdb, series, &mut seasons, season).await?;
                let more = name.episode_end.map_or(0, |end| end - number) as usize;
                let last = episodes.get(nth - 1 + more).filter(|_| more > 0);
                place = episodes
                    .get(nth - 1)
                    .map(|first| (season, first.number, last.map(|episode| episode.number)));
            }
            if start_over {
                place = place.or(Some((1, number, name.episode_end)));
            }
            places.extend(place.map(|place| (file.id.clone(), place)));
        }
        Ok(Numbering {
            files,
            seasons,
            places,
        })
    }

    /// Changes one film, see [`change_film`].
    async fn change(&self, movie_id: &str, change: impl FnOnce(&mut Film)) -> AppResult<()> {
        let mut tx = begin_write(&self.pool).await?;
        let unused = change_film(&mut tx, movie_id, change).await?;
        tx.commit().await?;
        for picture in unused {
            self.artwork.remove_custom(&picture);
        }
        Ok(())
    }

    /// Films to look up, oldest first. Only those the user can see.
    async fn waiting(&self) -> AppResult<Vec<String>> {
        Ok(sqlx::query_scalar(
            "SELECT m.id FROM movie m WHERE m.match_state = 'pending' AND m.hidden_at IS NULL AND EXISTS (
                SELECT 1 FROM media_file f JOIN library_folder lf ON lf.id = f.library_folder_id
                WHERE f.movie_id = m.id AND lf.removed_at IS NULL
             ) ORDER BY m.created_at, m.id",
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// A film the user filled in by hand stays that way.
    async fn set_state(&self, movie_id: &str, state: &str) -> AppResult<()> {
        sqlx::query("UPDATE movie SET match_state = ? WHERE id = ? AND match_state <> 'manual'")
            .bind(state)
            .bind(movie_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

/// Searches a series. Anime is often named the Japanese way, which only the other titles have.
async fn find_series(tmdb: &Tmdb, title: &str, year: Option<i32>) -> AppResult<MatchDecision> {
    let mut found = tmdb.search(Kind::Series, title, year).await?;
    if !found.iter().any(|series| series.is_called(title)) {
        found.truncate(3);
        for series in &mut found {
            let titles = tmdb.alternative_titles(&series.id).await?;
            if titles.iter().any(|other| is_same_title(other, title)) {
                series.title = title.to_owned();
            }
        }
    }
    Ok(choose_series(&found, title, year))
}

/// The episodes of a season, asked for once. Empty when the series has no such season.
async fn season_of<'a>(
    tmdb: &Tmdb,
    series: &ProviderMovie,
    seasons: &'a mut BTreeMap<i64, Vec<ProviderEpisode>>,
    number: i64,
) -> AppResult<&'a [ProviderEpisode]> {
    Ok(match seasons.entry(number) {
        Entry::Occupied(known) => known.into_mut(),
        Entry::Vacant(slot) => {
            let exists = series.seasons.iter().any(|(season, _)| *season == number);
            slot.insert(if exists {
                tmdb.season(&series.id, number).await?
            } else {
                vec![]
            })
        }
    })
}

/// A numbered file of a series.
#[derive(Debug, PartialEq, sqlx::FromRow)]
struct EpisodeFile {
    id: String,
    rel_path: String,
    season: i64,
    episode: i64,
    placement_locked: bool,
}

impl EpisodeFile {
    /// Also those of series that will merge with this one, because TMDB says they are the same.
    async fn load(
        conn: &mut SqliteConnection,
        movie_id: &str,
        tmdb_id: &str,
    ) -> AppResult<Vec<Self>> {
        Ok(sqlx::query_as(
            "SELECT f.id, f.rel_path, f.season, f.episode, f.placement_locked
             FROM movie m JOIN media_file f ON f.movie_id = m.id
             WHERE (m.id = ? OR (m.tmdb_id = ? AND m.kind = 'series'))
                AND f.season IS NOT NULL AND f.episode IS NOT NULL
             ORDER BY f.id",
        )
        .bind(movie_id)
        .bind(tmdb_id)
        .fetch_all(conn)
        .await?)
    }
}

/// Season, first number and last number.
type Place = (i64, i64, Option<i64>);

/// What TMDB says about the episodes of a series.
struct Numbering {
    /// The files it is about, as they were.
    files: Vec<EpisodeFile>,
    seasons: BTreeMap<i64, Vec<ProviderEpisode>>,
    /// Files to move.
    places: Vec<(String, Place)>,
}

impl Numbering {
    async fn save(self, conn: &mut SqliteConnection, movie_id: &str) -> AppResult<()> {
        sqlx::query("DELETE FROM episode WHERE movie_id = ?")
            .bind(movie_id)
            .execute(&mut *conn)
            .await?;
        for (season, episodes) in self.seasons {
            for episode in episodes {
                sqlx::query("INSERT OR IGNORE INTO episode (movie_id, season, number, title, synopsis) VALUES (?, ?, ?, ?, ?)")
                    .bind(movie_id)
                    .bind(season)
                    .bind(episode.number)
                    .bind(episode.title)
                    .bind(episode.synopsis)
                    .execute(&mut *conn)
                    .await?;
            }
        }
        for (id, (season, first, last)) in self.places {
            // The user may have placed it while TMDB was asked.
            sqlx::query(
                "UPDATE media_file SET season = ?, episode = ?, episode_end = ?
                 WHERE id = ? AND placement_locked = 0",
            )
            .bind(season)
            .bind(first)
            .bind(last)
            .bind(id)
            .execute(&mut *conn)
            .await?;
        }
        Ok(())
    }
}

/// Changes one film, merges it with films that turn out to be the same, and saves it.
/// Returns the pictures it no longer shows.
pub(crate) async fn change_film(
    conn: &mut SqliteConnection,
    movie_id: &str,
    change: impl FnOnce(&mut Film),
) -> AppResult<Vec<String>> {
    let mut film = Film::load(conn, movie_id).await?;
    let mut old_pictures = vec![film.poster_path.clone(), film.backdrop_path.clone()];
    change(&mut film);

    let twins: Vec<String> =
        // TMDB numbers films and series separately.
        sqlx::query_scalar("SELECT id FROM movie WHERE tmdb_id = ? AND kind = ? AND id <> ?")
            .bind(&film.tmdb_id)
            .bind(film.kind)
            .bind(movie_id)
            .fetch_all(&mut *conn)
            .await?;
    for id in twins {
        let twin = Film::load(conn, &id).await?;
        old_pictures.extend([twin.poster_path.clone(), twin.backdrop_path.clone()]);
        film.absorb(twin);
        // Watch progress belongs to the file and comes along.
        sqlx::query("UPDATE media_file SET movie_id = ? WHERE movie_id = ?")
            .bind(movie_id)
            .bind(&id)
            .execute(&mut *conn)
            .await?;
        delete_movie(conn, &id).await?;
    }
    film.save(conn).await?;
    let shown = [film.poster_path, film.backdrop_path];
    old_pictures.retain(|old| !shown.contains(old));
    Ok(old_pictures.into_iter().flatten().collect())
}

/// Asks TMDB once more about a series it knows, when a file has a number without details. For after a
/// file was added or renumbered. Never on every scan, or an episode TMDB does not have would be
/// asked for without end.
pub(crate) async fn queue_if_unknown(conn: &mut SqliteConnection, movie_id: &str) -> AppResult<()> {
    sqlx::query(
        "UPDATE movie SET match_state = 'pending'
         WHERE id = ? AND kind = 'series' AND match_state = 'matched' AND EXISTS (
            SELECT 1 FROM media_file f WHERE f.movie_id = movie.id AND f.episode IS NOT NULL AND NOT EXISTS (
                SELECT 1 FROM episode e WHERE e.movie_id = movie.id AND e.season = f.season AND e.number = f.episode))",
    )
    .bind(movie_id)
    .execute(conn)
    .await?;
    Ok(())
}

/// Films without files left. Their search entry goes too.
async fn delete_movie(conn: &mut SqliteConnection, id: &str) -> AppResult<()> {
    unindex_movie(conn, id).await?;
    sqlx::query("DELETE FROM movie WHERE id = ?")
        .bind(id)
        .execute(conn)
        .await?;
    Ok(())
}

/// Puts files under another title. Watch progress belongs to the file and comes along. A title
/// that has no files left goes, and being a favorite and the like moves to the new one. What it
/// was called does not. Returns the pictures nothing shows any more.
pub(crate) async fn move_to_title(
    conn: &mut SqliteConnection,
    media_ids: &[String],
    movie_id: &str,
) -> AppResult<Vec<String>> {
    let mut unused = Vec::new();
    for media_id in media_ids {
        let old: String = sqlx::query_scalar("SELECT movie_id FROM media_file WHERE id = ?")
            .bind(media_id)
            .fetch_one(&mut *conn)
            .await?;
        if old == movie_id {
            continue;
        }
        // The first file decides whether a new title is hidden. Later ones can only show it.
        sqlx::query(
            "UPDATE movie SET hidden_at = (SELECT hidden_at FROM movie WHERE id = ?1)
             WHERE id = ?2 AND NOT EXISTS (SELECT 1 FROM media_file WHERE movie_id = ?2)",
        )
        .bind(&old)
        .bind(movie_id)
        .execute(&mut *conn)
        .await?;
        sqlx::query("UPDATE media_file SET movie_id = ? WHERE id = ?")
            .bind(movie_id)
            .bind(media_id)
            .execute(&mut *conn)
            .await?;
        let has_files: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM media_file WHERE movie_id = ?)")
                .bind(&old)
                .fetch_one(&mut *conn)
                .await?;
        if !has_files {
            let mut title = Film::load(conn, movie_id).await?;
            let mut gone = Film::load(conn, &old).await?;
            unused.extend([gone.poster_path.take(), gone.backdrop_path.take()]);
            gone.locked.0.clear();
            title.absorb(gone);
            delete_movie(conn, &old).await?;
            title.save(conn).await?;
        }
    }
    Ok(unused.into_iter().flatten().collect())
}

/// The part of a film that lookups and edits work on.
#[derive(sqlx::FromRow)]
pub(crate) struct Film {
    pub id: String,
    pub kind: Kind,
    pub title: String,
    pub original_title: Option<String>,
    pub release_year: Option<i32>,
    pub synopsis: Option<String>,
    pub runtime: Option<i64>,
    pub rating: Option<f64>,
    pub genres: Json<Vec<String>>,
    pub directors: Json<Vec<String>>,
    pub cast: Json<Vec<String>>,
    pub poster_path: Option<String>,
    pub backdrop_path: Option<String>,
    pub tmdb_id: Option<String>,
    pub match_state: String,
    pub locked: Json<Vec<Field>>,
    pub favorited_at: Option<String>,
    pub watchlisted_at: Option<String>,
    pub hidden_at: Option<String>,
    pub created_at: String,
}

impl Film {
    pub async fn load(conn: &mut SqliteConnection, id: &str) -> AppResult<Self> {
        sqlx::query_as(
            "SELECT id, kind, title, original_title, release_year, synopsis, runtime, rating,
                (SELECT json_group_array(g.name) FROM movie_genre mg JOIN genre g ON g.id = mg.genre_id
                 WHERE mg.movie_id = movie.id) AS genres,
                directors_json AS directors, cast_json AS \"cast\", poster_path, backdrop_path, tmdb_id, match_state,
                locked_fields_json AS locked, favorited_at, watchlisted_at, hidden_at, created_at
             FROM movie WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(conn)
        .await?
        .ok_or_else(unknown_movie)
    }

    async fn save(&self, conn: &mut SqliteConnection) -> AppResult<()> {
        sqlx::query(
            "UPDATE movie SET title = ?, original_title = ?, release_year = ?, synopsis = ?, runtime = ?, rating = ?,
                directors_json = ?, cast_json = ?, poster_path = ?, backdrop_path = ?, tmdb_id = ?, match_state = ?,
                locked_fields_json = ?, favorited_at = ?, watchlisted_at = ?, hidden_at = ?, created_at = ?,
                updated_at = ?
             WHERE id = ?",
        )
        .bind(&self.title)
        .bind(&self.original_title)
        .bind(self.release_year)
        .bind(&self.synopsis)
        .bind(self.runtime)
        .bind(self.rating)
        .bind(&self.directors)
        .bind(&self.cast)
        .bind(&self.poster_path)
        .bind(&self.backdrop_path)
        .bind(&self.tmdb_id)
        .bind(&self.match_state)
        .bind(&self.locked)
        .bind(&self.favorited_at)
        .bind(&self.watchlisted_at)
        .bind(&self.hidden_at)
        .bind(&self.created_at)
        .bind(now())
        .bind(&self.id)
        .execute(&mut *conn)
        .await?;
        sqlx::query("DELETE FROM movie_genre WHERE movie_id = ?")
            .bind(&self.id)
            .execute(&mut *conn)
            .await?;
        for genre in self.genres.iter() {
            sqlx::query("INSERT INTO genre (id, name) VALUES (?, ?) ON CONFLICT (name) DO NOTHING")
                .bind(uuid::Uuid::new_v4().to_string())
                .bind(genre)
                .execute(&mut *conn)
                .await?;
            sqlx::query("INSERT OR IGNORE INTO movie_genre SELECT ?, id FROM genre WHERE name = ?")
                .bind(&self.id)
                .bind(genre)
                .execute(&mut *conn)
                .await?;
        }
        reindex_movie(conn, &self.id).await
    }

    fn lock(&mut self, field: Field) {
        if !self.locked.contains(&field) {
            self.locked.push(field);
        }
    }

    /// Takes what TMDB says. What it does not know stays, unless it belongs to another film.
    fn take(&mut self, found: ProviderMovie, poster: Option<String>, backdrop: Option<String>) {
        let other_film = self.tmdb_id.as_ref().is_some_and(|id| *id != found.id);
        let locked = self.locked.0.clone();
        let takes = |field, known: bool| (known || other_film) && !locked.contains(&field);

        if takes(Field::Title, !found.title.is_empty()) {
            self.title = found.title;
        }
        if takes(Field::OriginalTitle, found.original_title.is_some()) {
            self.original_title = found.original_title;
        }
        if takes(Field::ReleaseYear, found.year.is_some()) {
            self.release_year = found.year;
        }
        if takes(Field::Synopsis, found.synopsis.is_some()) {
            self.synopsis = found.synopsis;
        }
        if takes(Field::Runtime, found.runtime.is_some()) {
            self.runtime = found.runtime;
        }
        if takes(Field::Rating, found.rating.is_some()) {
            self.rating = found.rating;
        }
        if takes(Field::Genres, !found.genres.is_empty()) {
            self.genres.0 = found.genres;
        }
        if takes(Field::Directors, !found.directors.is_empty()) {
            self.directors.0 = found.directors;
        }
        if takes(Field::Cast, !found.cast.is_empty()) {
            self.cast.0 = found.cast;
        }
        if takes(Field::Poster, poster.is_some()) {
            self.poster_path = poster;
        }
        if takes(Field::Backdrop, backdrop.is_some()) {
            self.backdrop_path = backdrop;
        }
        self.tmdb_id = Some(found.id);
        self.match_state = "matched".into();
    }

    /// Adds what the user did to the same film elsewhere. On a clash this film wins.
    fn absorb(&mut self, twin: Film) {
        for field in twin.locked.0 {
            if self.locked.contains(&field) {
                continue;
            }
            self.locked.push(field);
            match field {
                Field::Title => self.title.clone_from(&twin.title),
                Field::OriginalTitle => self.original_title.clone_from(&twin.original_title),
                Field::ReleaseYear => self.release_year = twin.release_year,
                Field::Synopsis => self.synopsis.clone_from(&twin.synopsis),
                Field::Runtime => self.runtime = twin.runtime,
                Field::Rating => self.rating = twin.rating,
                Field::Genres => self.genres.0.clone_from(&twin.genres.0),
                Field::Directors => self.directors.0.clone_from(&twin.directors.0),
                Field::Cast => self.cast.0.clone_from(&twin.cast.0),
                Field::Poster => self.poster_path.clone_from(&twin.poster_path),
                Field::Backdrop => self.backdrop_path.clone_from(&twin.backdrop_path),
            }
        }
        self.favorited_at = self.favorited_at.take().or(twin.favorited_at);
        self.watchlisted_at = self.watchlisted_at.take().or(twin.watchlisted_at);
        // One of them was on screen, so the film stays on screen.
        self.hidden_at = self.hidden_at.take().and(twin.hidden_at);
        self.created_at = self.created_at.clone().min(twin.created_at);
    }

    /// Takes the edits and locks each field that really changed.
    pub fn edit(&mut self, patch: MoviePatch) {
        fn put<T: PartialEq>(slot: &mut T, new: Option<T>) -> bool {
            match new {
                Some(new) if *slot != new => {
                    *slot = new;
                    true
                }
                _ => false,
            }
        }
        for (field, changed) in [
            (Field::Title, put(&mut self.title, patch.title)),
            (
                Field::OriginalTitle,
                put(&mut self.original_title, patch.original_title),
            ),
            (
                Field::ReleaseYear,
                put(&mut self.release_year, patch.release_year),
            ),
            (Field::Synopsis, put(&mut self.synopsis, patch.synopsis)),
            (Field::Runtime, put(&mut self.runtime, patch.runtime)),
            (Field::Rating, put(&mut self.rating, patch.rating)),
            (Field::Genres, put(&mut self.genres.0, patch.genres)),
            (
                Field::Directors,
                put(&mut self.directors.0, patch.directors),
            ),
            (Field::Cast, put(&mut self.cast.0, patch.cast)),
        ] {
            if changed {
                self.lock(field);
            }
        }
    }
}

impl MoviePatch {
    /// Tidies the texts and rejects values that cannot be right.
    pub(crate) fn checked(self) -> AppResult<Self> {
        let text = |text: Option<String>| {
            text.map(|text| text.trim().to_owned())
                .filter(|text| !text.is_empty())
        };
        let list = |names: Vec<String>| {
            let mut tidy: Vec<String> = Vec::new();
            for name in names.into_iter().filter_map(|name| text(Some(name))) {
                if !tidy.contains(&name) {
                    tidy.push(name);
                }
            }
            tidy
        };
        let problem = if self.title.as_ref().is_some_and(|t| t.trim().is_empty()) {
            "The title is empty"
        } else if let Some(Some(year)) = self.release_year
            && !(1888..=2100).contains(&year)
        {
            "The year must be from 1888 to 2100"
        } else if let Some(Some(rating)) = self.rating
            && !(0.0..=10.0).contains(&rating)
        {
            "The rating must be from 0 to 10"
        } else if let Some(Some(runtime)) = self.runtime
            && runtime < 1
        {
            "The runtime must be at least 1 minute"
        } else {
            return Ok(Self {
                title: text(self.title),
                original_title: self.original_title.map(text),
                synopsis: self.synopsis.map(text),
                genres: self.genres.map(list),
                directors: self.directors.map(list),
                cast: self.cast.map(list),
                ..self
            });
        };
        Err(AppError::Known {
            code: "METADATA_INVALID",
            message: problem.into(),
        })
    }
}

/// What the window calls. It hears back through `metadata_progress` and `movie_updated`.
pub mod commands {
    use std::path::PathBuf;

    use serde::Serialize;
    use tauri::{AppHandle, Emitter, Manager, State};

    use super::{ArtworkKind, Event, Field, Metadata, MoviePatch};
    use crate::{error::AppResult, movies::Kind, tmdb::Candidate, volume::local_file};

    #[derive(Clone, Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Updated<'a> {
        movie_id: &'a str,
    }

    fn updated(app: &AppHandle, movie_id: &str) {
        let _ = app.emit("movie_updated", Updated { movie_id });
    }

    /// Runs the queue each time it is woken, for as long as the app is open.
    pub fn start(app: &AppHandle) {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let metadata = app.state::<Metadata>();
            loop {
                metadata.wake.notified().await;
                metadata
                    .run_queue(|event| match event {
                        Event::Updated(movie_id) => updated(&app, movie_id),
                        Event::Progress(progress) => {
                            let _ = app.emit("metadata_progress", progress);
                        }
                    })
                    .await;
            }
        });
    }

    /// Something changed that may give the queue work: new films, a key, or the internet is back.
    pub fn wake(app: &AppHandle) {
        if let Some(metadata) = app.try_state::<Metadata>() {
            metadata.wake();
        }
    }

    /// One film right away, or the whole library through the queue.
    #[tauri::command]
    pub async fn refresh_metadata(
        app: AppHandle,
        metadata: State<'_, Metadata>,
        movie_id: Option<String>,
    ) -> AppResult<()> {
        match movie_id {
            Some(id) => {
                metadata.look_up(&id).await?;
                updated(&app, &id);
            }
            None => {
                metadata.queue_all().await?;
                metadata.wake();
            }
        }
        Ok(())
    }

    #[tauri::command]
    pub async fn search_candidates(
        metadata: State<'_, Metadata>,
        kind: Kind,
        title: String,
        year: Option<i32>,
    ) -> AppResult<Vec<Candidate>> {
        metadata.search(kind, &title, year).await
    }

    #[tauri::command]
    pub async fn apply_candidate(
        app: AppHandle,
        metadata: State<'_, Metadata>,
        movie_id: String,
        candidate_id: String,
    ) -> AppResult<()> {
        metadata.apply(&movie_id, &candidate_id).await?;
        updated(&app, &movie_id);
        Ok(())
    }

    #[tauri::command]
    pub async fn update_movie_metadata(
        app: AppHandle,
        metadata: State<'_, Metadata>,
        movie_id: String,
        patch: MoviePatch,
    ) -> AppResult<()> {
        metadata.edit(&movie_id, patch).await?;
        updated(&app, &movie_id);
        Ok(())
    }

    #[tauri::command]
    pub async fn unlock_field(
        app: AppHandle,
        metadata: State<'_, Metadata>,
        movie_id: String,
        field: Field,
    ) -> AppResult<()> {
        metadata.unlock(&movie_id, field).await?;
        updated(&app, &movie_id);
        metadata.wake();
        Ok(())
    }

    #[tauri::command]
    pub async fn set_custom_artwork(
        app: AppHandle,
        metadata: State<'_, Metadata>,
        movie_id: String,
        kind: ArtworkKind,
        path: PathBuf,
    ) -> AppResult<()> {
        let source = local_file(&path)?;
        metadata.set_artwork(&movie_id, kind, &source).await?;
        updated(&app, &movie_id);
        Ok(())
    }

    #[tauri::command]
    pub async fn clear_artwork_cache(metadata: State<'_, Metadata>) -> AppResult<()> {
        metadata.artwork.clear_cache(&metadata.pool).await
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use serde_json::{Value, json};

    use super::*;
    use crate::{
        artwork::JPG,
        db::test_pool,
        movies::{MovieDetail, MovieQuery, get_detail, get_movies},
        series::{Target, make_film, place_episodes},
        settings,
        tmdb::fake::{Reply, Server, json as reply},
        volume::FakeVolumes,
    };

    struct Library {
        _dir: tempfile::TempDir,
        metadata: Metadata,
        server: Server,
    }

    /// TMDB with Dune (438631) and two films called Twins (1 and 2) of 2020.
    fn tmdb(path: &str) -> Reply {
        let result = |id: i32, title: &str, year: i32| json!({ "id": id, "title": title, "release_date": format!("{year}-01-01") });
        if path.starts_with("/img/") {
            return (200, "", JPG.to_vec());
        }
        if path.starts_with("/search/movie") {
            return reply(json!({ "results": if path.to_lowercase().contains("dune") {
                vec![result(438631, "Dune", 2021), result(841, "Dune", 1984)]
            } else if path.contains("Twins") {
                vec![result(1, "Twins", 2020), result(2, "Twins", 2020)]
            } else {
                vec![]
            }}));
        }
        match path.split(['/', '?']).nth(2) {
            Some("438631") => reply(json!({
                "id": 438631, "title": "Dune", "original_title": "Dune", "original_language": "en",
                "release_date": "2021-09-15", "overview": "Spice.", "runtime": 155, "vote_average": 7.8, "vote_count": 9,
                "genres": [{ "name": "Science Fiction" }], "poster_path": "/p.jpg", "backdrop_path": "/b.jpg",
                "credits": { "cast": [{ "name": "Zendaya" }], "crew": [{ "name": "Denis Villeneuve", "job": "Director" }] },
            })),
            Some("1") => reply(json!({ "id": 1, "title": "Twins", "release_date": "2020-01-01" })),
            _ => (404, "", b"{}".to_vec()),
        }
    }

    async fn library_with(answer: impl Fn(&str) -> Reply + Send + 'static) -> Library {
        let dir = tempfile::tempdir().unwrap();
        let pool = test_pool().await;
        sqlx::raw_sql(
            "INSERT INTO library_folder (id, name, volume_id, rel_path, last_known_path)
             VALUES ('f', 'Secret Folder', '1A2B3C4D', 'Secret Folder', 'E:\\Secret Folder')",
        )
        .execute(&pool)
        .await
        .unwrap();
        let server = Server::start(answer).await;
        let artwork = Artwork::new(dir.path().join("artwork"));
        let metadata = Metadata::new(pool, artwork, server.servers()).unwrap();
        let library = Library {
            _dir: dir,
            metadata,
            server,
        };
        library.set(settings::TMDB_API_KEY, json!("abc123")).await;
        library.set(settings::LANGUAGE, json!("en")).await;
        library
    }

    async fn library() -> Library {
        library_with(tmdb).await
    }

    impl Library {
        async fn set(&self, key: &str, value: Value) {
            settings::update(&self.metadata.pool, key, value)
                .await
                .unwrap();
        }

        /// Adds a film with one file, as a scan does. The file has the id of the film.
        async fn add(&self, id: &str, title: &str, year: Option<i32>) {
            let mut db = self.metadata.pool.acquire().await.unwrap();
            sqlx::query("INSERT INTO movie (id, title, release_year, created_at, updated_at) VALUES (?1, ?2, ?3, '2026-01-0' || ?1, '')")
                .bind(id).bind(title).bind(year).execute(&mut *db).await.unwrap();
            sqlx::query("INSERT INTO media_file (id, movie_id, library_folder_id, rel_path, file_name, file_size, modified_at)
                 VALUES (?1, ?1, 'f', ?1 || 'hidden-name.mkv', 'hidden-name.mkv', 1, '')")
                .bind(id).execute(&mut *db).await.unwrap();
            reindex_movie(&mut db, id).await.unwrap();
        }

        async fn film(&self, id: &str) -> MovieDetail {
            get_detail(&self.metadata.pool, &FakeVolumes(vec![]), id)
                .await
                .unwrap()
        }

        /// Runs the queue and returns `done/total` and the error of each report.
        async fn run_queue(&self) -> Vec<String> {
            let seen = Mutex::new(Vec::new());
            self.metadata
                .run_queue(|event| {
                    seen.lock().unwrap().push(match event {
                        Event::Updated(id) => id.to_owned(),
                        Event::Progress(p) => {
                            let error = p.error.map_or("", |error| error.code());
                            format!("{}/{} {error}", p.done, p.total).trim().to_owned()
                        }
                    });
                })
                .await;
            seen.into_inner().unwrap()
        }

        async fn run(&self, sql: &'static str) {
            sqlx::raw_sql(sql)
                .execute(&self.metadata.pool)
                .await
                .unwrap();
        }

        async fn edit(&self, id: &str, patch: Value) -> AppResult<()> {
            self.metadata
                .edit(id, serde_json::from_value(patch).unwrap())
                .await
        }

        async fn find(&self, text: &str) -> i64 {
            let query = MovieQuery {
                text: text.into(),
                ..MovieQuery::default()
            };
            get_movies(&self.metadata.pool, &query).await.unwrap().total
        }
    }

    #[tokio::test]
    async fn waiting_film_gets_details_and_pictures() {
        let lib = library().await;
        lib.add("1", "dune", Some(2021)).await;
        assert_eq!(lib.run_queue().await, ["0/1", "1", "1/1"]);
        let film = lib.film("1").await;
        assert_eq!(
            (&*film.title, film.release_year, film.runtime),
            ("Dune", Some(2021), Some(155))
        );
        assert_eq!(
            (film.synopsis.as_deref(), film.rating),
            (Some("Spice."), Some(7.8))
        );
        assert_eq!(
            (film.directors, film.cast),
            (vec!["Denis Villeneuve".into()], vec!["Zendaya".into()])
        );
        assert_eq!(film.genres[0].name, "Science Fiction");
        assert_eq!(
            (&*film.match_state, film.tmdb_id.as_deref()),
            ("matched", Some("438631"))
        );
        for path in [film.poster_path, film.backdrop_path] {
            assert_eq!(std::fs::read(path.unwrap()).unwrap(), JPG);
        }
        // Done means done: nothing is asked twice.
        let before = lib.server.requests().len();
        assert!(lib.run_queue().await.is_empty());
        assert_eq!(lib.server.requests().len(), before);
    }

    #[tokio::test]
    async fn uncertain_film_waits_for_the_user() {
        let lib = library().await;
        lib.add("1", "Twins", Some(2020)).await;
        lib.add("2", "Dune", None).await;
        lib.add("3", "Home Video", None).await;
        lib.run_queue().await;
        assert_eq!(lib.film("1").await.match_state, "needs_review");
        assert_eq!(lib.film("2").await.match_state, "needs_review");
        assert_eq!(lib.film("3").await.match_state, "not_found");
        assert_eq!(lib.film("1").await.synopsis, None);
    }

    #[tokio::test]
    async fn disabled_lookup_sends_no_request() {
        let lib = library().await;
        lib.add("1", "Dune", Some(2021)).await;
        lib.set(settings::METADATA_ENABLED, json!(false)).await;
        assert!(lib.run_queue().await.is_empty());
        for error in [
            lib.metadata.look_up("1").await.unwrap_err(),
            lib.metadata
                .search(Kind::Movie, "Dune", None)
                .await
                .unwrap_err(),
            lib.metadata.apply("1", "438631").await.unwrap_err(),
            lib.metadata.queue_all().await.unwrap_err(),
        ] {
            assert_eq!(error.code(), "METADATA_DISABLED");
        }
        assert!(lib.server.requests().is_empty());
        assert_eq!(lib.film("1").await.match_state, "pending");
    }

    #[tokio::test]
    async fn missing_key_sends_no_request() {
        let lib = library().await;
        lib.add("1", "Dune", Some(2021)).await;
        lib.set(settings::TMDB_API_KEY, Value::Null).await;
        assert!(lib.run_queue().await.is_empty());
        assert_eq!(
            lib.metadata.look_up("1").await.unwrap_err().code(),
            "TMDB_KEY_MISSING"
        );
        assert!(lib.server.requests().is_empty());
    }

    #[tokio::test]
    async fn request_contains_no_file_path() {
        let lib = library().await;
        lib.add("1", "Dune", Some(2021)).await;
        lib.run_queue().await;
        let requests = lib.server.requests().join("\n");
        assert!(requests.contains("query=Dune"));
        for private in ["Secret", "hidden", "mkv", "E:", "1A2B3C4D"] {
            assert!(!requests.contains(private), "{private}");
        }
    }

    #[tokio::test]
    async fn title_that_takes_files_keeps_its_own_details() {
        let lib = library().await;
        lib.add("1", "Dune", Some(2021)).await;
        lib.add("2", "Home Video", None).await;
        lib.edit("2", json!({ "title": "Mine", "synopsis": "Mine." }))
            .await
            .unwrap();
        lib.run("UPDATE movie SET favorited_at = '2026', poster_path = 'mine.jpg' WHERE id = '2'")
            .await;
        let mut db = lib.metadata.pool.acquire().await.unwrap();
        let unused = move_to_title(&mut db, &["2".into()], "1").await.unwrap();
        drop(db);
        assert_eq!(unused, ["mine.jpg"]);
        let film = lib.film("1").await;
        assert_eq!((&*film.title, film.synopsis), ("Dune", None));
        assert_eq!((film.poster_path, film.files.len()), (None, 2));
        assert!(film.locked_fields.is_empty());
        assert!(film.favorite);
        assert_eq!(lib.find("mine").await, 0);
    }

    #[tokio::test]
    async fn locked_field_is_not_overwritten() {
        let lib = library().await;
        lib.add("1", "Dune", Some(2021)).await;
        lib.edit("1", json!({ "synopsis": "Mine.", "genres": ["Sand"] }))
            .await
            .unwrap();
        let picture = lib._dir.path().join("mine.jpg");
        std::fs::write(&picture, JPG).unwrap();
        lib.metadata
            .set_artwork("1", ArtworkKind::Poster, &picture)
            .await
            .unwrap();
        let poster = lib.film("1").await.poster_path;
        lib.run_queue().await;
        let film = lib.film("1").await;
        assert_eq!(film.synopsis.unwrap(), "Mine.");
        assert_eq!(film.genres[0].name, "Sand");
        assert_eq!(film.poster_path, poster);
        assert_eq!(film.locked_fields, ["synopsis", "genres", "poster"]);
        // The rest is filled in as usual.
        assert_eq!(film.runtime, Some(155));
        assert!(film.backdrop_path.is_some());
        assert!(
            !lib.server
                .requests()
                .iter()
                .any(|request| request.contains("w342"))
        );
    }

    #[tokio::test]
    async fn unlocked_field_gets_its_value_back() {
        let lib = library().await;
        lib.add("1", "Dune", Some(2021)).await;
        lib.run_queue().await;
        lib.edit("1", json!({ "synopsis": "Mine." })).await.unwrap();
        assert_eq!(lib.film("1").await.match_state, "matched");
        lib.metadata.unlock("1", Field::Synopsis).await.unwrap();
        assert!(lib.film("1").await.locked_fields.is_empty());
        lib.run_queue().await;
        assert_eq!(lib.film("1").await.synopsis.unwrap(), "Spice.");
    }

    #[tokio::test]
    async fn offline_leaves_movie_pending() {
        let mut lib = library().await;
        lib.add("1", "Dune", Some(2021)).await;
        lib.add("2", "Twins", Some(2020)).await;
        let servers = std::mem::replace(
            &mut lib.metadata.servers,
            Servers {
                api: "http://127.0.0.1:1".into(),
                images: "http://127.0.0.1:1".into(),
            },
        );
        // One try is enough to know, the second film is not asked for.
        assert_eq!(lib.run_queue().await, ["0/2", "0/2 TMDB_OFFLINE"]);
        assert_eq!(lib.film("1").await.match_state, "pending");
        lib.metadata.servers = servers;
        lib.run_queue().await;
        assert_eq!(lib.film("1").await.match_state, "matched");
    }

    #[tokio::test]
    async fn lost_connection_during_pictures_leaves_movie_pending() {
        let mut lib = library().await;
        lib.add("1", "Dune", Some(2021)).await;
        lib.metadata.servers.images = "http://127.0.0.1:1".into();
        lib.run_queue().await;
        let film = lib.film("1").await;
        assert_eq!((&*film.match_state, film.synopsis), ("pending", None));
    }

    #[tokio::test]
    async fn one_bad_answer_does_not_stop_the_queue() {
        let lib = library_with(|path| {
            if path.contains("Twins") {
                (500, "", vec![])
            } else {
                tmdb(path)
            }
        })
        .await;
        lib.add("1", "Twins", Some(2020)).await;
        lib.add("2", "Dune", Some(2021)).await;
        assert_eq!(lib.run_queue().await, ["0/2", "1/2", "2", "2/2"]);
        assert_eq!(lib.film("1").await.match_state, "pending");
        assert_eq!(lib.film("2").await.match_state, "matched");
    }

    /// TMDB with Naruto (24 and 12 episodes), Long (61, then 62 and 63) and some that are found by
    /// another title only.
    fn tv(path: &str) -> Reply {
        let series =
            |id: i64, name: &str| json!({ "id": id, "name": name, "first_air_date": "2002-10-03" });
        let sizes: &[(i64, i64, i64)] = match path.split(['/', '?']).nth(2) {
            Some("10") => &[(0, 1, 2), (1, 1, 24), (2, 1, 12)],
            Some("20") => &[(1, 1, 61), (2, 62, 2)],
            Some("30") => &[(1, 1, 50)],
            _ => &[],
        };
        let parts: Vec<_> = path.split(['/', '?']).collect();
        match parts[1..] {
            ["search", "tv", query, ..] => reply(json!({ "results": match query {
                q if q.contains("query=Naruto") => vec![series(10, "Naruto")],
                q if q.contains("query=Long") => vec![series(20, "Long")],
                q if q.contains("query=Kyojin") => vec![series(1, "Titan"), series(10, "Attack on Titan"), series(3, "Giant")],
                q if q.contains("query=Twice") => vec![series(2, "One"), series(4, "Two")],
                q if q.contains("query=Fourth") => vec![series(1, "A"), series(3, "B"), series(5, "C"), series(6, "D")],
                _ => vec![],
            }})),
            ["tv", id, "alternative_titles", ..] => reply(json!({ "results": match id {
                "10" => vec![json!({ "title": "Kyojin" })],
                "2" | "4" => vec![json!({ "title": "Twice" })],
                "6" => vec![json!({ "title": "Fourth" })],
                _ => vec![],
            }})),
            ["tv", id, "season", number, ..] => {
                let size = sizes
                    .iter()
                    .find(|(season, ..)| season.to_string() == number);
                let Some((season, first, count)) = size else {
                    return (404, "", b"{}".to_vec());
                };
                reply(json!({ "episodes": (*first..first + count).map(|n| json!({
                    "episode_number": n, "name": format!("Title {id} {season}x{n}"), "overview": "Something.",
                })).collect::<Vec<_>>() }))
            }
            ["tv", id, ..] if !sizes.is_empty() => reply(json!({
                "id": id.parse::<i64>().unwrap(), "name": format!("Series {id}"), "first_air_date": "2002-10-03",
                "created_by": [{ "name": "Masashi" }],
                "seasons": sizes.iter().map(|(season, _, count)| json!({ "season_number": season, "episode_count": count }))
                    .collect::<Vec<_>>(),
            })),
            _ => (404, "", b"{}".to_vec()),
        }
    }

    /// A library with one series, `s`. A file is its path and its place, as in `Naruto - 25 > 1x25`.
    async fn library_with_series(title: &str, files: &[&str]) -> Library {
        let lib = library_with(tv).await;
        lib.add_series("s", title, files).await;
        lib
    }

    impl Library {
        async fn add_series(&self, id: &str, title: &str, files: &[&str]) {
            let pool = &self.metadata.pool;
            sqlx::query("INSERT INTO movie (id, title, kind, created_at, updated_at) VALUES (?1, ?2, 'series', ?1, '')")
                .bind(id).bind(title).execute(pool).await.unwrap();
            for file in files {
                let (path, place) = file.split_once(" > ").unwrap();
                let (season, episode) = place.split_once('x').unwrap();
                let (episode, end) = episode.split_once('-').unwrap_or((episode, ""));
                sqlx::query(
                    "INSERT INTO media_file (id, movie_id, library_folder_id, rel_path, file_name, file_size, modified_at,
                        season, episode, episode_end) VALUES (?1, ?2, 'f', ?1 || '.mkv', 'hidden-name.mkv', 1, '', ?3, ?4, ?5)",
                )
                .bind(path)
                .bind(id)
                .bind(season.parse::<i64>().ok())
                .bind(episode.parse::<i64>().ok())
                .bind(end.parse::<i64>().ok())
                .execute(pool)
                .await
                .unwrap();
            }
        }

        /// The place of every file and the title TMDB has for it, by path.
        async fn places(&self) -> Vec<String> {
            sqlx::query_scalar(
                "SELECT f.season || 'x' || f.episode || coalesce('-' || f.episode_end, '') || coalesce(' ' || e.title, '')
                 FROM media_file f LEFT JOIN episode e
                    ON e.movie_id = f.movie_id AND e.season = f.season AND e.number = f.episode
                 WHERE f.episode IS NOT NULL ORDER BY f.rel_path",
            )
            .fetch_all(&self.metadata.pool)
            .await
            .unwrap()
        }

        fn asked(&self, what: &str) -> usize {
            self.server
                .requests()
                .iter()
                .filter(|r| r.contains(what))
                .count()
        }
    }

    #[tokio::test]
    async fn series_gets_details_and_episode_titles() {
        let lib = library_with_series(
            "Naruto",
            &[
                "Naruto S01E02 > 1x2",
                "Naruto S01E99 > 1x99",
                "Naruto NCOP > x",
            ],
        )
        .await;
        assert_eq!(lib.run_queue().await, ["0/1", "s", "1/1"]);
        let series = lib.film("s").await;
        assert_eq!(
            (&*series.title, series.release_year, series.directors),
            ("Series 10", Some(2002), vec!["Masashi".into()])
        );
        assert_eq!(
            (&*series.match_state, series.tmdb_id.as_deref()),
            ("matched", Some("10"))
        );
        assert_eq!(series.episodes[0].synopsis.as_deref(), Some("Something."));
        assert_eq!(lib.places().await, ["1x2 Title 10 1x2", "1x99"]);
        // Only seasons with a file, and never as a film.
        assert_eq!((lib.asked("/season/"), lib.asked("/season/1")), (1, 1));
        assert_eq!(lib.asked("/movie"), 0);
        // What TMDB does not have is not asked for again.
        assert!(lib.run_queue().await.is_empty());
    }

    #[tokio::test]
    async fn japanese_title_matches_by_another_title() {
        let lib = library_with_series("Kyojin", &["Kyojin S01E01 > 1x1"]).await;
        lib.run_queue().await;
        assert_eq!(lib.film("s").await.tmdb_id.as_deref(), Some("10"));
        for (title, expected) in [
            // Two have this other title.
            ("Twice", "needs_review"),
            // Only the first three are looked at.
            ("Fourth", "needs_review"),
            ("Nothing", "not_found"),
        ] {
            let lib = library_with_series(title, &["A S01E01 > 1x1"]).await;
            lib.run_queue().await;
            assert_eq!(lib.film("s").await.match_state, expected, "{title}");
            assert!(lib.asked("alternative_titles") <= 3);
        }
    }

    #[tokio::test]
    async fn number_without_season_counts_on() {
        let lib = library_with_series(
            "Naruto",
            &[
                "Naruto - 24 > 1x24",
                "Naruto - 25 > 1x25",
                "Naruto - 27-28 > 1x27-28",
                "Naruto - 99 > 1x99",
            ],
        )
        .await;
        let expected = [
            "1x24 Title 10 1x24",
            "2x1 Title 10 2x1",
            "2x3-4 Title 10 2x3",
            "1x99",
        ];
        // The second time, the files are in their new place already.
        for _ in 0..2 {
            lib.metadata.look_up("s").await.unwrap();
            assert_eq!(lib.places().await, expected);
        }
    }

    #[tokio::test]
    async fn number_that_fits_nowhere_stays() {
        // The file had a season in its name before, or the user has more than TMDB knows.
        let lib = library_with_series("Naruto", &["Naruto - 99 > 2x99"]).await;
        lib.run_queue().await;
        assert_eq!(lib.places().await, ["2x99"]);
    }

    #[tokio::test]
    async fn season_that_continues_its_numbers() {
        let lib = library_with_series("Long", &["Long - 61 > 1x61", "Long - 62 > 1x62"]).await;
        lib.run_queue().await;
        assert_eq!(
            lib.places().await,
            ["1x61 Title 20 1x61", "2x62 Title 20 2x62"]
        );
    }

    #[tokio::test]
    async fn named_season_is_never_changed() {
        let lib = library_with_series(
            "Naruto",
            &["Naruto S01E25 > 1x25", "Naruto\\Season 3\\05 > 3x5"],
        )
        .await;
        lib.run_queue().await;
        assert_eq!(lib.places().await, ["1x25", "3x5"]);
        // TMDB says there is no season 3, so it is not asked for.
        assert_eq!(lib.asked("/season/3"), 0);
        assert_eq!(lib.film("s").await.match_state, "matched");
    }

    #[tokio::test]
    async fn locked_file_is_never_changed() {
        let lib = library_with_series("Naruto", &["Naruto - 25 > 1x25", "Naruto - 26 > 2x3"]).await;
        lib.run("UPDATE media_file SET placement_locked = 1").await;
        lib.run_queue().await;
        assert_eq!(lib.places().await, ["1x25", "2x3 Title 10 2x3"]);
    }

    #[tokio::test]
    async fn lookup_respects_the_placement() {
        let files = ["Naruto - 25", "Naruto - 26", "Naruto - 27"];
        let lib = library_with_series(
            "Naruto",
            &files
                .map(|name| format!("{name} > 1x{}", &name[9..]))
                .each_ref()
                .map(|file| &**file),
        )
        .await;
        let pool = &lib.metadata.pool;
        make_film(pool, files[0]).await.unwrap();
        let series = Target::SeriesId("s".into());
        place_episodes(pool, &[files[1].into()], series, 1, 3)
            .await
            .unwrap();
        // Also when the user picks another series and comes back.
        for tmdb_id in ["10", "20", "10"] {
            lib.metadata.apply("s", tmdb_id).await.unwrap();
        }
        assert_eq!(lib.places().await, ["1x3 Title 10 1x3", "2x3 Title 10 2x3"]);
        assert_eq!(lib.film("s").await.files.len(), 2);
    }

    #[tokio::test]
    async fn another_series_counts_from_the_file_name_again() {
        let lib =
            library_with_series("Naruto", &["Naruto - 25 > 1x25", "Naruto - 99 > 1x99"]).await;
        lib.run_queue().await;
        assert_eq!(lib.places().await[0], "2x1 Title 10 2x1");
        lib.metadata.apply("s", "20").await.unwrap();
        assert_eq!(lib.places().await, ["1x25 Title 20 1x25", "1x99"]);
        lib.metadata.apply("s", "10").await.unwrap();
        lib.metadata.apply("s", "30").await.unwrap();
        assert_eq!(lib.places().await, ["1x25 Title 30 1x25", "1x99"]);
    }

    #[tokio::test]
    async fn failed_request_saves_nothing_of_a_series() {
        let lib = library_with(|path| {
            if path.contains("/season/2") {
                return (500, "", vec![]);
            }
            tv(path)
        })
        .await;
        lib.add_series("s", "Naruto", &["Naruto - 01 > 1x1", "Naruto - 25 > 1x25"])
            .await;
        lib.run_queue().await;
        let series = lib.film("s").await;
        assert_eq!(
            (&*series.title, &*series.match_state),
            ("Naruto", "pending")
        );
        assert_eq!(lib.places().await, ["1x1", "1x25"]);
    }

    #[tokio::test]
    async fn series_that_turn_out_the_same_share_their_episodes() {
        let lib = library_with_series("Naruto", &["A S01E01 > 1x1"]).await;
        lib.add_series("t", "Kyojin", &["B S02E01 > 2x1"]).await;
        lib.run_queue().await;
        assert_eq!(lib.places().await, ["1x1 Title 10 1x1", "2x1 Title 10 2x1"]);
        assert_eq!(lib.film("t").await.files.len(), 2);
    }

    /// A library where something happens while TMDB is asked about season 1.
    async fn library_that_changes_during_a_lookup(sql: &'static str) -> Library {
        let pool = std::sync::Arc::new(std::sync::OnceLock::<SqlitePool>::new());
        let shared = pool.clone();
        let lib = library_with(move |path| {
            if path.contains("/season/1") {
                let change = sqlx::raw_sql(sql).execute(shared.get().unwrap());
                let runtime = tokio::runtime::Handle::current();
                tokio::task::block_in_place(|| runtime.block_on(change)).unwrap();
            }
            tv(path)
        })
        .await;
        pool.set(lib.metadata.pool.clone()).unwrap();
        lib
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn placement_during_the_lookup_wins() {
        let lib = library_that_changes_during_a_lookup(
            "UPDATE media_file SET season = 1, episode = 3, placement_locked = 1",
        )
        .await;
        lib.add_series("s", "Naruto", &["Naruto - 25 > 1x25"]).await;
        lib.run_queue().await;
        assert_eq!(lib.places().await, ["1x3 Title 10 1x3"]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn file_that_comes_during_the_lookup_is_asked_for_later() {
        let lib = library_that_changes_during_a_lookup(
            "INSERT OR IGNORE INTO media_file (id, movie_id, library_folder_id, rel_path, file_name, file_size,
                modified_at, season, episode) VALUES ('new', 's', 'f', 'Naruto S02E01.mkv', '', 1, '', 2, 1)",
        )
        .await;
        lib.add_series("s", "Naruto", &["Naruto S01E01 > 1x1"])
            .await;
        lib.run_queue().await;
        assert_eq!(lib.film("s").await.match_state, "pending");
        lib.run_queue().await;
        assert_eq!(lib.film("s").await.match_state, "matched");
        assert_eq!(lib.places().await, ["1x1 Title 10 1x1", "2x1 Title 10 2x1"]);
    }

    #[tokio::test]
    async fn series_lookup_sends_no_file_names() {
        let lib = library_with_series(
            "Naruto",
            &[
                "Secret Batch\\Naruto - 25 > 1x25",
                "Secret Batch\\Naruto - 01 > 1x1",
            ],
        )
        .await;
        lib.run_queue().await;
        assert_eq!(lib.film("s").await.match_state, "matched");
        for request in lib.server.requests() {
            let request = request.to_lowercase();
            for private in ["secret", "batch", "hidden", "mkv"] {
                assert!(!request.contains(private), "{request}");
            }
        }
    }

    #[tokio::test]
    async fn film_nobody_sees_is_not_looked_up() {
        let lib = library().await;
        lib.add("1", "Dune", Some(2021)).await;
        lib.run("UPDATE movie SET hidden_at = '2026'").await;
        assert!(lib.run_queue().await.is_empty());
        lib.run("UPDATE movie SET hidden_at = NULL; UPDATE library_folder SET removed_at = '2026'")
            .await;
        assert!(lib.run_queue().await.is_empty());
        assert!(lib.server.requests().is_empty());
    }

    #[tokio::test]
    async fn same_tmdb_id_merges_movies_and_keeps_progress() {
        let lib = library().await;
        lib.add("1", "Dune", Some(2021)).await;
        lib.run_queue().await;
        lib.edit("1", json!({ "rating": 9 })).await.unwrap();
        lib.run(
            "UPDATE movie SET favorited_at = '2026-02-01', hidden_at = '2026-03-01';
             INSERT INTO watch_progress (media_file_id, position_sec, last_watched_at) VALUES ('1', 600, '2026-02-02')",
        )
        .await;
        lib.add("2", "Duna Parte Uno", None).await;
        lib.metadata.apply("2", "438631").await.unwrap();

        let film = lib.film("2").await;
        assert_eq!(film.files.len(), 2);
        let watched = film.files.iter().find(|file| file.id == "1").unwrap();
        assert_eq!(watched.position_sec, Some(600));
        // What the user did to either film stays.
        assert!(film.favorite);
        assert!(!film.hidden);
        assert_eq!(
            (film.rating, &*film.locked_fields),
            (Some(9.0), &["rating".to_owned()][..])
        );
        assert_eq!(film.added_at, "2026-01-01");
        let gone = get_detail(&lib.metadata.pool, &FakeVolumes(vec![]), "1").await;
        assert_eq!(gone.unwrap_err().code(), "MOVIE_UNKNOWN");
        assert_eq!(lib.find("dune").await, 1);
    }

    #[tokio::test]
    async fn film_and_series_with_the_same_tmdb_id_stay_apart() {
        let lib = library().await;
        for id in ["1", "2", "3"] {
            lib.add(id, id, None).await;
        }
        // TMDB numbers films and series separately, so the same id says nothing here.
        lib.run("UPDATE movie SET tmdb_id = '1396', kind = iif(id = '1', 'movie', 'series')")
            .await;
        lib.edit("1", json!({ "rating": 9 })).await.unwrap();
        assert_eq!(lib.film("1").await.files.len(), 1);
        lib.edit("2", json!({ "rating": 8 })).await.unwrap();
        assert_eq!(lib.film("2").await.files.len(), 2);
        assert_eq!(lib.film("1").await.rating, Some(9.0));
    }

    #[tokio::test]
    async fn metadata_update_reindexes_search() {
        let lib = library().await;
        lib.add("1", "Dune", Some(2021)).await;
        assert_eq!(lib.find("zendaya").await, 0);
        lib.run_queue().await;
        for text in ["zendaya", "villeneuve", "fiction"] {
            assert_eq!(lib.find(text).await, 1, "{text}");
        }
        lib.edit("1", json!({ "cast": ["Josh Brolin"] }))
            .await
            .unwrap();
        assert_eq!(
            (lib.find("zendaya").await, lib.find("brolin").await),
            (0, 1)
        );
    }

    #[tokio::test]
    async fn another_choice_leaves_nothing_of_the_wrong_film() {
        let lib = library().await;
        lib.add("1", "Dune", Some(2021)).await;
        lib.run_queue().await;
        lib.metadata.apply("1", "1").await.unwrap();
        let film = lib.film("1").await;
        assert_eq!(
            (&*film.title, film.tmdb_id.as_deref()),
            ("Twins", Some("1"))
        );
        assert_eq!(
            (film.synopsis, film.runtime, film.rating),
            (None, None, None)
        );
        assert!(film.genres.is_empty() && film.cast.is_empty() && film.directors.is_empty());
        assert_eq!((film.poster_path, film.backdrop_path), (None, None));
    }

    #[tokio::test]
    async fn film_gone_from_tmdb_keeps_its_details() {
        let lib = library().await;
        lib.add("1", "Dune", Some(2021)).await;
        lib.run_queue().await;
        lib.run("UPDATE movie SET tmdb_id = '999'").await;
        lib.metadata.queue_all().await.unwrap();
        lib.run_queue().await;
        let film = lib.film("1").await;
        assert_eq!(
            (&*film.match_state, film.synopsis.as_deref()),
            ("matched", Some("Spice."))
        );
    }

    #[tokio::test]
    async fn film_filled_in_by_hand_is_left_alone() {
        let lib = library().await;
        lib.add("1", "Home Video", None).await;
        lib.run_queue().await;
        lib.edit("1", json!({ "title": "Bali 2019", "releaseYear": 2019 }))
            .await
            .unwrap();
        assert_eq!(lib.film("1").await.match_state, "manual");
        lib.metadata.queue_all().await.unwrap();
        assert!(lib.run_queue().await.is_empty());
        // Asked for by name and still not found: no nagging.
        lib.metadata.look_up("1").await.unwrap();
        assert_eq!(lib.film("1").await.match_state, "manual");
    }

    #[tokio::test]
    async fn edit_changes_only_what_is_given() {
        let lib = library().await;
        lib.add("1", "Dune", Some(2021)).await;
        lib.run_queue().await;
        lib.edit("1", json!({ "title": "  Dune: Part One ", "releaseYear": 2021, "runtime": null, "directors": [" A ", "", "A", "B"] }))
            .await
            .unwrap();
        let film = lib.film("1").await;
        assert_eq!((&*film.title, film.runtime), ("Dune: Part One", None));
        assert_eq!(film.directors, ["A", "B"]);
        assert_eq!(film.synopsis.unwrap(), "Spice.");
        // The year was sent, but it is the same as before.
        assert_eq!(film.locked_fields, ["title", "runtime", "directors"]);
    }

    #[tokio::test]
    async fn bad_edit_changes_nothing() {
        let lib = library().await;
        lib.add("1", "Dune", Some(2021)).await;
        for patch in [
            json!({ "title": "  " }),
            json!({ "releaseYear": 1887 }),
            json!({ "releaseYear": 2101 }),
            json!({ "rating": 10.1 }),
            json!({ "rating": -1 }),
            json!({ "runtime": 0 }),
        ] {
            let mut patch = patch;
            patch["synopsis"] = json!("Mine.");
            assert_eq!(
                lib.edit("1", patch).await.unwrap_err().code(),
                "METADATA_INVALID"
            );
        }
        let film = lib.film("1").await;
        assert_eq!((film.synopsis, film.locked_fields.len()), (None, 0));
        assert_eq!(
            lib.edit("nope", json!({ "title": "X" }))
                .await
                .unwrap_err()
                .code(),
            "MOVIE_UNKNOWN"
        );
    }

    #[tokio::test]
    async fn replaced_own_picture_is_deleted() {
        let lib = library().await;
        lib.add("1", "Dune", Some(2021)).await;
        let picture = lib._dir.path().join("mine.jpg");
        std::fs::write(&picture, JPG).unwrap();
        let backdrop = async || {
            lib.metadata
                .set_artwork("1", ArtworkKind::Backdrop, &picture)
                .await
                .unwrap();
            lib.film("1").await.backdrop_path.unwrap()
        };
        let first = backdrop().await;
        let second = backdrop().await;
        assert!(!Path::new(&first).exists());
        assert!(Path::new(&second).exists());
        assert!(picture.exists());
        // Back to the one from TMDB.
        lib.metadata.unlock("1", Field::Backdrop).await.unwrap();
        lib.run_queue().await;
        assert!(!Path::new(&second).exists());
        assert!(
            lib.film("1")
                .await
                .backdrop_path
                .unwrap()
                .contains("w1280-b.jpg")
        );
        // A film that does not exist leaves no picture behind.
        let error = lib
            .metadata
            .set_artwork("nope", ArtworkKind::Poster, &picture)
            .await
            .unwrap_err();
        assert_eq!(error.code(), "MOVIE_UNKNOWN");
        let left = std::fs::read_dir(lib._dir.path().join("artwork").join("custom"))
            .unwrap()
            .count();
        assert_eq!(left, 0);
    }
}
