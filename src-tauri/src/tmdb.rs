use std::{collections::HashMap, future::Future, time::Duration};

use reqwest::{Client, RequestBuilder, Response, StatusCode, header::RETRY_AFTER};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{
    error::{AppError, AppResult},
    filename::normalize_title,
    movies::Kind,
};

/// How often a request is repeated when TMDB asks to slow down.
const RETRIES: usize = 3;
const CAST: usize = 20;
const ENGLISH: &str = "en-US";

/// A film the provider found for a title.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub id: String,
    pub title: String,
    pub original_title: Option<String>,
    pub year: Option<i32>,
    pub overview: Option<String>,
    pub poster_url: Option<String>,
}

impl Candidate {
    /// Whether this is its title or its original title.
    pub fn is_called(&self, title: &str) -> bool {
        is_same_title(&self.title, title)
            || self
                .original_title
                .as_deref()
                .is_some_and(|own| is_same_title(own, title))
    }
}

pub fn is_same_title(one: &str, other: &str) -> bool {
    normalize_title(one) == normalize_title(other)
}

/// What the provider knows about one film. Empty means it does not know.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProviderMovie {
    pub id: String,
    pub title: String,
    pub original_title: Option<String>,
    pub year: Option<i32>,
    pub synopsis: Option<String>,
    /// Minutes.
    pub runtime: Option<i64>,
    pub rating: Option<f64>,
    pub genres: Vec<String>,
    pub directors: Vec<String>,
    pub cast: Vec<String>,
    pub poster_url: Option<String>,
    pub backdrop_url: Option<String>,
    /// Of a series: the number of each season, and how many episodes it has.
    pub seasons: Vec<(i64, i64)>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProviderEpisode {
    pub number: i64,
    pub title: Option<String>,
    pub synopsis: Option<String>,
}

/// A service that knows films. The rest of the app does not care which one.
pub trait MetadataProvider {
    fn search(
        &self,
        kind: Kind,
        title: &str,
        year: Option<i32>,
    ) -> impl Future<Output = AppResult<Vec<Candidate>>> + Send;
    fn details(
        &self,
        kind: Kind,
        id: &str,
    ) -> impl Future<Output = AppResult<ProviderMovie>> + Send;
    /// Other titles of a series.
    fn alternative_titles(&self, id: &str) -> impl Future<Output = AppResult<Vec<String>>> + Send;
    /// The episodes of one season of a series, in order.
    fn season(
        &self,
        id: &str,
        number: i64,
    ) -> impl Future<Output = AppResult<Vec<ProviderEpisode>>> + Send;
}

#[derive(Debug, PartialEq)]
pub enum MatchDecision {
    Auto(String),
    /// Films were found, but the user has to say which one.
    Review,
    None,
}

/// Only takes a film by itself when exactly one has the same title and year.
pub fn choose(candidates: &[Candidate], title: &str, year: Option<i32>) -> MatchDecision {
    only(candidates, |film| {
        year.is_some() && film.year == year && film.is_called(title)
    })
}

/// Only takes a series by itself when exactly one has the same title. File names rarely have the year
/// of a series, so it only counts when it is known.
pub fn choose_series(candidates: &[Candidate], title: &str, year: Option<i32>) -> MatchDecision {
    only(candidates, |series| {
        (year.is_none() || series.year == year) && series.is_called(title)
    })
}

fn only(candidates: &[Candidate], fits: impl Fn(&Candidate) -> bool) -> MatchDecision {
    let mut fitting = candidates.iter().filter(|candidate| fits(candidate));
    match (fitting.next(), fitting.next()) {
        _ if candidates.is_empty() => MatchDecision::None,
        (Some(one), None) => MatchDecision::Auto(one.id.clone()),
        _ => MatchDecision::Review,
    }
}

/// Where the episode with this number is when it counts on from season to season: the season, and
/// the place in it, from 1.
pub fn continue_count(number: i64, seasons: &[(i64, i64)]) -> Option<(i64, usize)> {
    let mut left = usize::try_from(number).ok().filter(|number| *number > 0)?;
    // Season 0 holds the specials.
    for (season, count) in seasons.iter().filter(|(season, _)| *season > 0) {
        let count = usize::try_from(*count).unwrap_or(0);
        if left <= count {
            return Some((*season, left));
        }
        left -= count;
    }
    None
}

/// Where TMDB is. Tests put their own server here.
#[derive(Debug, Clone)]
pub struct Servers {
    pub api: String,
    pub images: String,
}

impl Default for Servers {
    fn default() -> Self {
        Self {
            api: "https://api.themoviedb.org/3".into(),
            images: "https://image.tmdb.org/t/p".into(),
        }
    }
}

pub struct Tmdb {
    pub client: Client,
    pub servers: Servers,
    /// The short API key, or the long access token. Never logged.
    pub key: String,
    /// `id` or `en`.
    pub language: String,
}

/// Talks to TMDB only, so it follows no redirect and gives up on a dead line.
pub fn client() -> AppResult<Client> {
    Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(failed)
}

impl MetadataProvider for Tmdb {
    async fn search(
        &self,
        kind: Kind,
        title: &str,
        year: Option<i32>,
    ) -> AppResult<Vec<Candidate>> {
        // File names are mostly English, so compare them with English titles.
        let query = [
            ("query", title),
            ("language", "en-US"),
            ("include_adult", "false"),
        ];
        let (path, year_field) = match kind {
            Kind::Movie => ("/search/movie", "primary_release_year"),
            Kind::Series => ("/search/tv", "first_air_date_year"),
        };
        let mut found = Vec::new();
        if let Some(year) = year {
            let year = year.to_string();
            let query = [&query[..], &[(year_field, &*year)]].concat();
            found = self.get::<SearchPage>(path, &query).await?.results;
        }
        if found.is_empty() {
            found = self.get::<SearchPage>(path, &query).await?.results;
        }
        Ok(found
            .into_iter()
            .map(|film| Candidate {
                id: film.id.to_string(),
                year: year_of(film.release_date),
                title: film.title,
                original_title: film.original_title,
                overview: known(film.overview),
                poster_url: self.image("w342", film.poster_path),
            })
            .collect())
    }

    async fn alternative_titles(&self, id: &str) -> AppResult<Vec<String>> {
        let path = format!("/tv/{}/alternative_titles", checked(id)?);
        let titles: AlternativeTitles = self.get(&path, &[]).await?;
        Ok(titles
            .results
            .into_iter()
            .map(|other| other.title)
            .collect())
    }

    async fn season(&self, id: &str, number: i64) -> AppResult<Vec<ProviderEpisode>> {
        let path = format!("/tv/{}/season/{number}", checked(id)?);
        let mut episodes = self.episodes(&path, self.locale()).await?;
        let is_missing = |e: &ProviderEpisode| e.title.is_none() || e.synopsis.is_none();
        if self.locale() != ENGLISH && episodes.iter().any(is_missing) {
            let mut english: HashMap<_, _> = self
                .episodes(&path, ENGLISH)
                .await?
                .into_iter()
                .map(|episode| (episode.number, episode))
                .collect();
            for episode in &mut episodes {
                if let Some(english) = english.remove(&episode.number) {
                    episode.title = episode.title.take().or(english.title);
                    episode.synopsis = episode.synopsis.take().or(english.synopsis);
                }
            }
        }
        Ok(episodes)
    }

    async fn details(&self, kind: Kind, id: &str) -> AppResult<ProviderMovie> {
        let path = match kind {
            Kind::Movie => "movie",
            Kind::Series => "tv",
        };
        let film: Film = self
            .get(
                &format!("/{path}/{}", checked(id)?),
                &[
                    ("language", self.locale()),
                    ("append_to_response", "credits,translations"),
                ],
            )
            .await?;

        // A film without a translation comes with its original title, which few can read.
        let translated = |language: &str| {
            let mut all = film.translations.translations.iter();
            all.find(|t| t.iso_639_1 == language)
                .map(|t| t.data.clone())
        };
        let own = translated(&self.language).and_then(|t| known(t.title));
        let english = translated("en").unwrap_or_default();
        let is_english = film.original_language.as_deref() == Some("en");
        let title = own
            .or_else(|| known(film.original_title.clone()).filter(|_| is_english))
            .or_else(|| known(english.title))
            .unwrap_or(film.title);

        let mut seasons: Vec<_> = film
            .seasons
            .iter()
            .map(|season| (season.season_number, season.episode_count))
            .collect();
        seasons.sort_unstable();
        let is_director = |person: &Named| person.job.as_deref() == Some("Director");
        let makers: Vec<Named> = match kind {
            Kind::Movie => film.credits.crew.into_iter().filter(is_director).collect(),
            Kind::Series => film.created_by,
        };

        Ok(ProviderMovie {
            id: film.id.to_string(),
            title,
            original_title: known(film.original_title),
            year: year_of(film.release_date),
            synopsis: known(film.overview).or_else(|| known(english.overview)),
            runtime: film
                .runtime
                .or(film.episode_run_time.first().copied())
                .filter(|minutes| *minutes > 0),
            rating: film
                .vote_average
                .filter(|_| film.vote_count > 0)
                .map(|rating| (rating * 10.0).round() / 10.0),
            genres: film.genres.into_iter().map(|genre| genre.name).collect(),
            directors: makers.into_iter().map(|person| person.name).collect(),
            cast: film
                .credits
                .cast
                .into_iter()
                .take(CAST)
                .map(|person| person.name)
                .collect(),
            poster_url: self.image("w342", film.poster_path),
            backdrop_url: self.image("w1280", film.backdrop_path),
            seasons,
        })
    }
}

impl Tmdb {
    async fn get<T: DeserializeOwned>(&self, path: &str, query: &[(&str, &str)]) -> AppResult<T> {
        let request = self
            .client
            .get(format!("{}{path}", self.servers.api))
            .query(query);
        // Only the long access token has dots. The short key goes in the address.
        let request = if self.key.contains('.') {
            request.bearer_auth(&self.key)
        } else {
            request.query(&[("api_key", &self.key)])
        };
        send(request).await?.json().await.map_err(failed)
    }

    fn locale(&self) -> &'static str {
        if self.language == "id" {
            "id-ID"
        } else {
            ENGLISH
        }
    }

    /// In order. A title that only repeats the number says nothing.
    async fn episodes(&self, path: &str, locale: &str) -> AppResult<Vec<ProviderEpisode>> {
        let season: Season = self.get(path, &[("language", locale)]).await?;
        let mut episodes: Vec<_> = season
            .episodes
            .into_iter()
            .map(|episode| ProviderEpisode {
                number: episode.episode_number,
                title: known(episode.name)
                    .filter(|title| *title != format!("Episode {}", episode.episode_number)),
                synopsis: known(episode.overview),
            })
            .collect();
        episodes.sort_by_key(|episode| episode.number);
        Ok(episodes)
    }

    /// `path` starts with a slash.
    fn image(&self, size: &str, path: Option<String>) -> Option<String> {
        Some(format!("{}/{size}{}", self.servers.images, path?))
    }
}

#[derive(Deserialize)]
struct SearchPage {
    results: Vec<Found>,
}

/// A series has a name where a film has a title.
#[derive(Deserialize)]
struct Found {
    id: i64,
    #[serde(alias = "name")]
    title: String,
    #[serde(alias = "original_name")]
    original_title: Option<String>,
    #[serde(alias = "first_air_date")]
    release_date: Option<String>,
    overview: Option<String>,
    poster_path: Option<String>,
}

#[derive(Deserialize)]
struct Film {
    id: i64,
    #[serde(alias = "name")]
    title: String,
    #[serde(alias = "original_name")]
    original_title: Option<String>,
    original_language: Option<String>,
    #[serde(alias = "first_air_date")]
    release_date: Option<String>,
    overview: Option<String>,
    runtime: Option<i64>,
    /// Of a series, as are `created_by` and `seasons`.
    #[serde(default)]
    episode_run_time: Vec<i64>,
    #[serde(default)]
    created_by: Vec<Named>,
    #[serde(default)]
    seasons: Vec<SeasonSize>,
    vote_average: Option<f64>,
    #[serde(default)]
    vote_count: i64,
    #[serde(default)]
    genres: Vec<Named>,
    poster_path: Option<String>,
    backdrop_path: Option<String>,
    #[serde(default)]
    credits: Credits,
    #[serde(default)]
    translations: Translations,
}

#[derive(Deserialize)]
struct Named {
    name: String,
    job: Option<String>,
}

#[derive(Default, Deserialize)]
struct Credits {
    cast: Vec<Named>,
    crew: Vec<Named>,
}

#[derive(Default, Deserialize)]
struct Translations {
    translations: Vec<Translation>,
}

#[derive(Deserialize)]
struct Translation {
    iso_639_1: String,
    data: Translated,
}

#[derive(Clone, Default, Deserialize)]
struct Translated {
    #[serde(alias = "name")]
    title: Option<String>,
    overview: Option<String>,
}

#[derive(Deserialize)]
struct SeasonSize {
    season_number: i64,
    #[serde(default)]
    episode_count: i64,
}

#[derive(Deserialize)]
struct Season {
    #[serde(default)]
    episodes: Vec<FoundEpisode>,
}

#[derive(Deserialize)]
struct FoundEpisode {
    episode_number: i64,
    name: Option<String>,
    overview: Option<String>,
}

#[derive(Deserialize)]
struct AlternativeTitles {
    results: Vec<AlternativeTitle>,
}

#[derive(Deserialize)]
struct AlternativeTitle {
    title: String,
}

/// An id becomes part of the address.
fn checked(id: &str) -> AppResult<&str> {
    if id.is_empty() || !id.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(not_found());
    }
    Ok(id)
}

/// TMDB sends an empty text for what it does not know.
fn known(text: Option<String>) -> Option<String> {
    text.filter(|text| !text.trim().is_empty())
}

/// Of a date like `1995-12-15`.
fn year_of(date: Option<String>) -> Option<i32> {
    date?.get(..4)?.parse().ok()
}

fn not_found() -> AppError {
    AppError::Known {
        code: "TMDB_NOT_FOUND",
        message: "TMDB does not have this film".into(),
    }
}

/// Sends a request, and again when TMDB says it is too busy. Anything but success is an error.
pub async fn send(request: RequestBuilder) -> AppResult<Response> {
    let mut retries = 0;
    loop {
        let again = request
            .try_clone()
            .ok_or_else(|| AppError::Internal("Request cannot be repeated".into()))?;
        let response = again.send().await.map_err(failed)?;
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        let (code, message) = match status {
            StatusCode::TOO_MANY_REQUESTS if retries < RETRIES => {
                retries += 1;
                let seconds = response
                    .headers()
                    .get(RETRY_AFTER)
                    .and_then(|value| value.to_str().ok()?.parse().ok())
                    .unwrap_or(2);
                tokio::time::sleep(Duration::from_secs(seconds.min(60))).await;
                continue;
            }
            StatusCode::TOO_MANY_REQUESTS => ("TMDB_BUSY", "TMDB is too busy, try again later"),
            StatusCode::UNAUTHORIZED => ("TMDB_KEY_INVALID", "TMDB does not accept this API key"),
            StatusCode::NOT_FOUND => return Err(not_found()),
            _ => return Err(AppError::Internal(format!("TMDB answered {status}"))),
        };
        return Err(AppError::Known {
            code,
            message: message.into(),
        });
    }
}

/// The error without the address, which holds the key.
pub fn failed(error: reqwest::Error) -> AppError {
    let error = error.without_url();
    if error.is_connect() || error.is_timeout() || error.is_request() || error.is_body() {
        return AppError::Known {
            code: "TMDB_OFFLINE",
            message: "TMDB could not be reached".into(),
        };
    }
    AppError::Internal(error.to_string())
}

/// A small web server for tests.
#[cfg(test)]
pub mod fake {
    use std::sync::{Arc, Mutex};

    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    use super::Servers;

    /// Status, extra header lines, body.
    pub type Reply = (u16, &'static str, Vec<u8>);

    pub struct Server {
        pub url: String,
        requests: Arc<Mutex<Vec<String>>>,
    }

    impl Server {
        /// `answer` gets the path with its query.
        pub async fn start(answer: impl Fn(&str) -> Reply + Send + 'static) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("http://{}", listener.local_addr().unwrap());
            let requests = Arc::<Mutex<Vec<String>>>::default();
            let seen = requests.clone();
            tokio::spawn(async move {
                while let Ok((mut socket, _)) = listener.accept().await {
                    let mut head = Vec::new();
                    while !head.ends_with(b"\r\n\r\n") {
                        match socket.read_u8().await {
                            Ok(byte) => head.push(byte),
                            Err(_) => break,
                        }
                    }
                    let head = String::from_utf8(head).unwrap();
                    let path = head.split(' ').nth(1).unwrap_or_default().to_owned();
                    seen.lock().unwrap().push(head);
                    let (status, headers, body) = answer(&path);
                    let reply = format!(
                        "HTTP/1.1 {status} -\r\nConnection: close\r\nContent-Length: {}\r\n{headers}\r\n",
                        body.len()
                    );
                    let _ = socket.write_all(reply.as_bytes()).await;
                    let _ = socket.write_all(&body).await;
                }
            });
            Self { url, requests }
        }

        /// Everything received so far, headers included.
        pub fn requests(&self) -> Vec<String> {
            self.requests.lock().unwrap().clone()
        }

        pub fn servers(&self) -> Servers {
            Servers {
                api: self.url.clone(),
                images: format!("{}/img", self.url),
            }
        }
    }

    pub fn json(value: serde_json::Value) -> Reply {
        (200, "", value.to_string().into_bytes())
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::atomic::{AtomicUsize, Ordering},
        time::Instant,
    };

    use serde_json::json;

    use super::{
        fake::{Server, json as reply},
        *,
    };

    fn film(id: &str, title: &str, original: &str, year: i32) -> Candidate {
        Candidate {
            id: id.into(),
            title: title.into(),
            original_title: Some(original.into()),
            year: Some(year),
            ..Candidate::default()
        }
    }

    fn tmdb(server: &Server, key: &str, language: &str) -> Tmdb {
        Tmdb {
            client: client().unwrap(),
            servers: server.servers(),
            key: key.into(),
            language: language.into(),
        }
    }

    #[test]
    fn one_exact_match_is_taken() {
        let found = [
            film("1", "Dune", "Dune", 2021),
            film("2", "Dune: Part Two", "Dune: Part Two", 2024),
            film("3", "Dune", "Dune", 1984),
        ];
        assert_eq!(
            choose(&found, "dune", Some(2021)),
            MatchDecision::Auto("1".into())
        );
        assert_eq!(
            choose(&found, "Dune Part Two", Some(2024)),
            MatchDecision::Auto("2".into())
        );
    }

    #[test]
    fn original_title_counts_as_a_match() {
        let found = [film("1", "Spirited Away", "千と千尋の神隠し", 2001)];
        assert_eq!(
            choose(&found, "千と千尋の神隠し", Some(2001)),
            MatchDecision::Auto("1".into())
        );
    }

    #[test]
    fn doubt_is_left_to_the_user() {
        let twins = [
            film("1", "Heat", "Heat", 1995),
            film("2", "Heat", "Heat", 1995),
        ];
        assert_eq!(choose(&twins, "Heat", Some(1995)), MatchDecision::Review);
        assert_eq!(
            choose(&twins[..1], "Heat", Some(1996)),
            MatchDecision::Review
        );
        assert_eq!(choose(&twins[..1], "Heat", None), MatchDecision::Review);
        assert_eq!(
            choose(&twins[..1], "The Heat", Some(1995)),
            MatchDecision::Review
        );
    }

    #[test]
    fn nothing_found_is_none() {
        assert_eq!(choose(&[], "Heat", Some(1995)), MatchDecision::None);
        assert_eq!(choose(&[], "Heat", None), MatchDecision::None);
    }

    #[test]
    fn series_with_the_only_same_title_is_taken() {
        let found = [
            film("1", "Dark", "Dark", 2017),
            film("2", "Dark Matter", "Dark Matter", 2015),
            film("3", "Dark Matter", "Dark Matter", 2024),
        ];
        for (title, year, expected) in [
            ("dark", None, MatchDecision::Auto("1".into())),
            ("Dark", Some(2017), MatchDecision::Auto("1".into())),
            ("Dark", Some(2018), MatchDecision::Review),
            ("Dark Matter", None, MatchDecision::Review),
            ("Dark Matter", Some(2024), MatchDecision::Auto("3".into())),
            ("Darker", None, MatchDecision::Review),
        ] {
            assert_eq!(
                choose_series(&found, title, year),
                expected,
                "{title} {year:?}"
            );
        }
        assert_eq!(choose_series(&[], "Dark", None), MatchDecision::None);
    }

    #[test]
    fn count_goes_on_in_the_next_season() {
        for (number, seasons, expected) in [
            (24, vec![(1, 24), (2, 12)], Some((1, 24))),
            (25, vec![(1, 24), (2, 12)], Some((2, 1))),
            (37, vec![(1, 24), (2, 12)], None),
            (1, vec![(0, 3), (1, 12)], Some((1, 1))),
            (0, vec![(1, 12)], None),
            (1, vec![], None),
        ] {
            assert_eq!(
                continue_count(number, &seasons),
                expected,
                "{number} {seasons:?}"
            );
        }
    }

    #[tokio::test]
    async fn series_are_searched_apart_from_films() {
        let server = Server::start(|path| {
            reply(if path.contains("first_air_date_year") {
                json!({ "results": [] })
            } else {
                json!({ "results": [{ "id": 70523, "name": "Dark", "original_name": "Dark",
                    "first_air_date": "2017-12-01", "overview": "A cave.", "poster_path": "/d.jpg" }] })
            })
        })
        .await;
        let tmdb = tmdb(&server, "abc", "en");
        let found = tmdb.search(Kind::Series, "Dark", Some(2018)).await.unwrap();
        let expected = Candidate {
            overview: Some("A cave.".into()),
            poster_url: Some(format!("{}/img/w342/d.jpg", server.url)),
            ..film("70523", "Dark", "Dark", 2017)
        };
        assert_eq!(found, [expected]);
        let requests = server.requests();
        assert!(requests.iter().all(|r| r.starts_with("GET /search/tv?")));
        assert!(requests[0].contains("first_air_date_year=2018"));
        assert_eq!(requests.len(), 2);
    }

    #[tokio::test]
    async fn details_of_a_series_are_read() {
        let server = Server::start(|_| {
            reply(json!({
                "id": 70523, "name": "Dark", "original_name": "Dark", "original_language": "de",
                "first_air_date": "2017-12-01", "overview": "", "episode_run_time": [53],
                "vote_average": 8.4, "vote_count": 7000, "genres": [{ "name": "Mystery" }],
                "created_by": [{ "name": "Baran bo Odar" }, { "name": "Jantje Friese" }],
                "seasons": [
                    { "season_number": 2, "episode_count": 8 },
                    { "season_number": 0, "episode_count": 1 },
                    { "season_number": 1, "episode_count": 10 },
                ],
                "credits": { "cast": [{ "name": "Louis Hofmann" }],
                    "crew": [{ "name": "Somebody", "job": "Director" }] },
                "translations": { "translations": [
                    { "iso_639_1": "en", "data": { "name": "Dark in English", "overview": "A cave." } },
                ]},
            }))
        })
        .await;
        let found = tmdb(&server, "abc", "en")
            .details(Kind::Series, "70523")
            .await
            .unwrap();
        assert_eq!(
            found,
            ProviderMovie {
                id: "70523".into(),
                title: "Dark in English".into(),
                original_title: Some("Dark".into()),
                year: Some(2017),
                synopsis: Some("A cave.".into()),
                runtime: Some(53),
                rating: Some(8.4),
                genres: vec!["Mystery".into()],
                directors: vec!["Baran bo Odar".into(), "Jantje Friese".into()],
                cast: vec!["Louis Hofmann".into()],
                seasons: vec![(0, 1), (1, 10), (2, 8)],
                ..ProviderMovie::default()
            }
        );
        assert!(server.requests()[0].starts_with("GET /tv/70523?"));
    }

    #[tokio::test]
    async fn alternative_titles_are_read() {
        let server = Server::start(|_| {
            reply(json!({ "id": 1, "results": [
                { "iso_3166_1": "JP", "title": "Shingeki no Kyojin", "type": "Romaji" },
                { "iso_3166_1": "US", "title": "AoT", "type": "" },
            ]}))
        })
        .await;
        let titles = tmdb(&server, "abc", "en")
            .alternative_titles("1429")
            .await
            .unwrap();
        assert_eq!(titles, ["Shingeki no Kyojin", "AoT"]);
        assert!(server.requests()[0].starts_with("GET /tv/1429/alternative_titles?"));
    }

    fn episode(number: i64, title: Option<&str>, synopsis: Option<&str>) -> ProviderEpisode {
        ProviderEpisode {
            number,
            title: title.map(Into::into),
            synopsis: synopsis.map(Into::into),
        }
    }

    #[tokio::test]
    async fn indonesian_falls_back_to_english_titles() {
        let server = Server::start(|path| {
            let one = |number: i64, name: &str, overview: &str| json!({ "episode_number": number, "name": name, "overview": overview });
            reply(json!({ "episodes": match (path.contains("/season/1?"), path.contains("id-ID")) {
                (true, true) => vec![one(2, "Episode 2", ""), one(1, "Rahasia", "Gua."), one(3, "", "Pulang."), one(4, "Episode 4", "")],
                (true, false) => vec![one(1, "Secrets", "A cave."), one(2, "Lies", "A lie."), one(3, "Past", "Home."), one(4, "Episode 4", "")],
                _ => vec![one(1, "Awal", "Mulai.")],
            }}))
        })
        .await;
        let indonesian = tmdb(&server, "abc", "id");
        assert_eq!(
            indonesian.season("7", 1).await.unwrap(),
            [
                episode(1, Some("Rahasia"), Some("Gua.")),
                episode(2, Some("Lies"), Some("A lie.")),
                episode(3, Some("Past"), Some("Pulang.")),
                // English has nothing either.
                episode(4, None, None),
            ]
        );
        assert!(server.requests()[0].starts_with("GET /tv/7/season/1?"));
        assert_eq!(server.requests().len(), 2);
        // Nothing is missing, so English is not asked.
        indonesian.season("7", 2).await.unwrap();
        assert_eq!(server.requests().len(), 3);
        let english = tmdb(&server, "abc", "en").season("7", 1).await.unwrap();
        assert_eq!(english[1], episode(2, Some("Lies"), Some("A lie.")));
        assert_eq!(server.requests().len(), 4);
    }

    #[tokio::test]
    async fn search_reads_candidates() {
        let server = Server::start(|_| {
            reply(json!({ "page": 1, "results": [
                { "id": 949, "title": "Heat", "original_title": "Heat", "release_date": "1995-12-15",
                  "overview": "A thief.", "poster_path": "/heat.jpg", "genre_ids": [28] },
                { "id": 5, "title": "Heat 2", "original_title": "Heat 2", "release_date": "", "overview": "", "poster_path": null },
            ]}))
        })
        .await;
        let found = tmdb(&server, "abc", "en")
            .search(Kind::Movie, "Heat", Some(1995))
            .await
            .unwrap();
        assert_eq!(
            found,
            [
                Candidate {
                    overview: Some("A thief.".into()),
                    poster_url: Some(format!("{}/img/w342/heat.jpg", server.url)),
                    ..film("949", "Heat", "Heat", 1995)
                },
                Candidate {
                    year: None,
                    ..film("5", "Heat 2", "Heat 2", 0)
                },
            ]
        );
        assert!(server.requests()[0].contains("primary_release_year=1995"));
    }

    #[tokio::test]
    async fn search_looks_at_other_years_when_the_year_has_nothing() {
        let server = Server::start(|path| {
            reply(if path.contains("primary_release_year") {
                json!({ "results": [] })
            } else {
                json!({ "results": [{ "id": 949, "title": "Heat", "release_date": "1995-12-15" }] })
            })
        })
        .await;
        let tmdb = tmdb(&server, "abc", "en");
        assert_eq!(
            tmdb.search(Kind::Movie, "Heat", Some(1996))
                .await
                .unwrap()
                .len(),
            1
        );
        assert_eq!(server.requests().len(), 2);
        tmdb.search(Kind::Movie, "Heat", None).await.unwrap();
        assert_eq!(server.requests().len(), 3);
    }

    #[tokio::test]
    async fn details_are_read() {
        let server = Server::start(|_| {
            reply(json!({
                "id": 157336, "title": "Interstellar", "original_title": "Interstellar", "original_language": "en",
                "release_date": "2014-11-05", "overview": "Space.", "runtime": 169,
                "vote_average": 8.46, "vote_count": 30000,
                "genres": [{ "id": 12, "name": "Adventure" }, { "id": 18, "name": "Drama" }],
                "poster_path": "/p.jpg", "backdrop_path": "/b.jpg",
                "credits": {
                    "cast": [{ "name": "Matthew McConaughey" }, { "name": "Anne Hathaway" }],
                    "crew": [{ "name": "Hans Zimmer", "job": "Composer" }, { "name": "Christopher Nolan", "job": "Director" }],
                },
            }))
        })
        .await;
        let film = tmdb(&server, "abc", "en")
            .details(Kind::Movie, "157336")
            .await
            .unwrap();
        assert_eq!(
            film,
            ProviderMovie {
                id: "157336".into(),
                title: "Interstellar".into(),
                original_title: Some("Interstellar".into()),
                year: Some(2014),
                synopsis: Some("Space.".into()),
                runtime: Some(169),
                rating: Some(8.5),
                genres: vec!["Adventure".into(), "Drama".into()],
                directors: vec!["Christopher Nolan".into()],
                cast: vec!["Matthew McConaughey".into(), "Anne Hathaway".into()],
                poster_url: Some(format!("{}/img/w342/p.jpg", server.url)),
                backdrop_url: Some(format!("{}/img/w1280/b.jpg", server.url)),
                seasons: vec![],
            }
        );
    }

    #[tokio::test]
    async fn unknown_details_stay_empty() {
        // TMDB says 0 for a runtime nobody entered and for a film without votes.
        let server = Server::start(|_| {
            reply(json!({ "id": 7, "title": "Rare", "release_date": null, "overview": "", "runtime": 0,
                "vote_average": 0.0, "vote_count": 0 }))
        })
        .await;
        let film = tmdb(&server, "abc", "en")
            .details(Kind::Movie, "7")
            .await
            .unwrap();
        let expected = ProviderMovie {
            id: "7".into(),
            title: "Rare".into(),
            ..ProviderMovie::default()
        };
        assert_eq!(film, expected);
    }

    #[tokio::test]
    async fn english_fills_what_is_not_translated() {
        let server = Server::start(|path| {
            let own = if path.contains("/1?") { "Judul" } else { "" };
            reply(json!({ "id": 1, "title": "千と千尋の神隠し", "original_title": "千と千尋の神隠し",
                "original_language": "ja", "overview": "", "translations": { "translations": [
                    { "iso_639_1": "en", "data": { "title": "Spirited Away", "overview": "A girl." } },
                    { "iso_639_1": "id", "data": { "title": own, "overview": "" } },
            ]}}))
        })
        .await;
        let tmdb = tmdb(&server, "abc", "id");
        let film = tmdb.details(Kind::Movie, "2").await.unwrap();
        assert_eq!(film.title, "Spirited Away");
        assert_eq!(film.synopsis.unwrap(), "A girl.");
        assert_eq!(tmdb.details(Kind::Movie, "1").await.unwrap().title, "Judul");
        assert!(server.requests()[0].contains("language=id-ID"));
    }

    #[tokio::test]
    async fn both_kinds_of_key_work() {
        let server = Server::start(|_| reply(json!({ "results": [] }))).await;
        tmdb(&server, "abc123", "en")
            .search(Kind::Movie, "Heat", None)
            .await
            .unwrap();
        tmdb(&server, "ey.to.ken", "en")
            .search(Kind::Movie, "Heat", None)
            .await
            .unwrap();
        let requests = server.requests();
        assert!(requests[0].contains("api_key=abc123"));
        assert!(
            requests[1]
                .to_lowercase()
                .contains("authorization: bearer ey.to.ken")
        );
        assert!(!requests[1].contains("api_key"));
    }

    #[tokio::test]
    async fn rate_limit_429_waits_and_retries() {
        let calls = AtomicUsize::new(0);
        let server = Server::start(move |_| match calls.fetch_add(1, Ordering::Relaxed) {
            0 => (429, "Retry-After: 1\r\n", vec![]),
            _ => reply(json!({ "results": [] })),
        })
        .await;
        let start = Instant::now();
        tmdb(&server, "abc", "en")
            .search(Kind::Movie, "Heat", None)
            .await
            .unwrap();
        assert!(start.elapsed() >= Duration::from_secs(1));
        assert_eq!(server.requests().len(), 2);
    }

    #[tokio::test]
    async fn gives_up_when_tmdb_stays_busy() {
        let server = Server::start(|_| (429, "Retry-After: 0\r\n", vec![])).await;
        let error = tmdb(&server, "abc", "en")
            .search(Kind::Movie, "Heat", None)
            .await
            .unwrap_err();
        assert_eq!(error.code(), "TMDB_BUSY");
        assert_eq!(server.requests().len(), 1 + RETRIES);
    }

    #[tokio::test]
    async fn errors_say_what_is_wrong_but_never_the_key() {
        for (status, code) in [
            (401, "TMDB_KEY_INVALID"),
            (404, "TMDB_NOT_FOUND"),
            (500, "INTERNAL"),
            (302, "INTERNAL"),
        ] {
            let server =
                Server::start(move |_| (status, "Location: /else\r\n", b"{}".to_vec())).await;
            let error = tmdb(&server, "secret123", "en")
                .details(Kind::Movie, "1")
                .await
                .unwrap_err();
            assert_eq!(error.code(), code);
            assert!(!format!("{error} {error:?}").contains("secret123"));
            assert_eq!(server.requests().len(), 1);
        }
        // Not JSON, as a hotel login page would be.
        let server = Server::start(|_| (200, "", b"<html>".to_vec())).await;
        let error = tmdb(&server, "secret123", "en")
            .details(Kind::Movie, "1")
            .await
            .unwrap_err();
        assert!(!format!("{error} {error:?}").contains("secret123"));
        // Nobody there.
        let mut gone = tmdb(&server, "secret123", "en");
        gone.servers.api = "http://127.0.0.1:1".into();
        let error = gone.details(Kind::Movie, "1").await.unwrap_err();
        assert_eq!(error.code(), "TMDB_OFFLINE");
        assert!(!format!("{error} {error:?}").contains("secret123"));
    }

    #[tokio::test]
    async fn id_cannot_reach_another_address() {
        let server = Server::start(|_| reply(json!({}))).await;
        for id in ["", "../account", "1?x=y", "1/images"] {
            let error = tmdb(&server, "abc", "en")
                .details(Kind::Movie, id)
                .await
                .unwrap_err();
            assert_eq!(error.code(), "TMDB_NOT_FOUND");
            let tmdb = tmdb(&server, "abc", "en");
            assert!(tmdb.alternative_titles(id).await.is_err());
            assert!(tmdb.season(id, 1).await.is_err());
        }
        assert!(server.requests().is_empty());
    }
}
