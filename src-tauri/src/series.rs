//! What is in a series, and which episode comes next.

use std::collections::HashMap;

use serde::Serialize;
use sqlx::{SqlitePool, types::Json};

use crate::{error::AppResult, playback::PEEK_SEC};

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

    /// Neither a special nor an extra.
    pub fn is_regular(&self) -> bool {
        self.season >= Some(1) && self.number.is_some()
    }
}

/// The episodes of these series, by series: seasons first, then specials, then extras by file
/// name. Files of removed folders are left out.
pub async fn episodes(
    pool: &SqlitePool,
    movie_ids: &[&str],
) -> AppResult<HashMap<String, Vec<Episode>>> {
    // Files of one episode come one after another, the best first, as in `MovieDetail.files`.
    let files: Vec<EpisodeFile> = sqlx::query_as(
        "SELECT f.movie_id, f.id, f.season, f.episode AS number, f.episode_end AS number_end, e.title, e.synopsis,
            f.status, p.position_sec, coalesce(p.duration_sec, f.duration) AS duration_sec,
            coalesce(p.completed, 0) AS completed, p.last_watched_at
         FROM movie m JOIN media_file f ON f.movie_id = m.id
         JOIN library_folder lf ON lf.id = f.library_folder_id
         LEFT JOIN episode e ON e.movie_id = m.id AND e.season = f.season AND e.number = f.episode
         LEFT JOIN watch_progress p ON p.media_file_id = f.id
         WHERE m.id IN (SELECT value FROM json_each(?)) AND m.kind = 'series' AND lf.removed_at IS NULL
         ORDER BY m.id, f.episode IS NULL, iif(f.episode IS NULL, f.file_name, NULL),
            f.season = 0, f.season, f.episode, f.episode_end,
            CASE f.status WHEN 'available' THEN 0 WHEN 'offline' THEN 1 ELSE 2 END,
            f.width * f.height DESC NULLS LAST, f.file_name",
    )
    .bind(Json(movie_ids))
    .fetch_all(pool)
    .await?;

    let mut series = HashMap::<String, Vec<Episode>>::new();
    for file in files {
        let list = series.entry(file.movie_id).or_default();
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
    Ok(series)
}

#[derive(sqlx::FromRow)]
struct EpisodeFile {
    movie_id: String,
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
        |episode: &&Episode| line(episode) == line(&episodes[index]) && episode.status != "missing";
    (
        episodes[..index].iter().rfind(fits),
        episodes[index + 1..].iter().find(fits),
    )
}

/// The episode that Play starts, as an index: the one watched last while it is not finished, else
/// the next one that is not. A peek does not count as watched. Takes episodes in order. Specials and extras only count when there is
/// nothing else, and a missing file is passed over.
pub fn next_up(episodes: &[Episode]) -> Option<usize> {
    let of = |wanted: fn(&Episode) -> bool| -> Vec<usize> {
        (0..episodes.len())
            .filter(|i| wanted(&episodes[*i]))
            .collect()
    };
    let line = [
        of(Episode::is_regular),
        of(|e| e.number.is_some()),
        of(|_| true),
    ]
    .into_iter()
    .find(|line| !line.is_empty())?;
    let playable = |i: &usize| episodes[*i].status != "missing";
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_pool;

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
        episodes(pool, &["s"]).await.unwrap().remove("s").unwrap()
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

        let both = episodes(&pool, &["s", "t", "film"]).await.unwrap();
        assert_eq!((both.len(), both["s"].len(), both["t"].len()), (2, 7, 1));
        assert!(episodes(&pool, &["film"]).await.unwrap().is_empty());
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
            ("all missing", vec!["1x1 m", "1x2 m"], Some("1x1")),
            ("empty", vec![], None),
        ] {
            let list: Vec<_> = episodes.iter().map(|text| episode(text)).collect();
            let found = next_up(&list).map(|index| episodes[index].split(' ').next().unwrap());
            assert_eq!(found, expected, "{case}");
        }
    }
}
