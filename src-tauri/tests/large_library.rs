use std::time::{Duration, Instant};

use reelvault_lib::{
    db,
    movies::{Kind, MovieQuery, Resolution, Sort, get_movies},
    playback::continue_watching,
    scanner::reindex_movie,
};

const FILMS: usize = 10_000;
const SERIES: usize = 200;
const LIMIT: Duration = Duration::from_millis(100);

/// 10,000 films, and 200 series with 50 episodes each. One file in 20 was started.
///
/// Film `n` is from 1930 + n % 90, has genre n % 8, actors n % 400 and n % 7, and rating n % 10.
const SEED: &str = "
    INSERT INTO library_folder (id, name, volume_id, rel_path, last_known_path)
    VALUES ('f', 'Movies', 'AAAA0001', 'Movies', 'E:\\Movies');

    -- Ids in random order, as real ones are.
    CREATE TEMP TABLE seed AS
    WITH RECURSIVE number(n) AS (SELECT 0 UNION ALL SELECT n + 1 FROM number WHERE n < 9999)
    SELECT n, lower(hex(randomblob(16))) AS id FROM number;

    INSERT INTO genre SELECT 'g' || n, 'Genre' || n FROM seed WHERE n < 8;

    INSERT INTO movie (id, title, release_year, synopsis, runtime, rating, directors_json, cast_json, created_at, updated_at)
    SELECT id, 'The Silent Harbor ' || n, 1930 + n % 90, 'A lighthouse keeper finds letters to a town never built.',
        70 + n % 120, n % 10, json_array('Director' || (n % 300)), json_array('Actor' || (n % 400), 'Extra' || (n % 7)),
        strftime('%Y-%m-%dT%H:%M:%fZ', '2020-01-01', '+' || n || ' minutes'), ''
    FROM seed ORDER BY id;

    INSERT INTO movie_genre SELECT id, 'g' || (n % 8) FROM seed;

    INSERT INTO media_file (id, movie_id, library_folder_id, rel_path, file_name, file_size, modified_at, duration, width, height)
    SELECT 'file' || n, id, 'f', n || '.mkv', n || '.mkv', 1, '', 6000,
        CASE n % 2 WHEN 0 THEN 1920 ELSE 3840 END, CASE n % 2 WHEN 0 THEN 1080 ELSE 2160 END
    FROM seed ORDER BY id;

    INSERT INTO watch_progress SELECT 'file' || n, 60, 6000, 0, '2026-01-01T00:00:00.000Z' FROM seed WHERE n % 20 = 0;

    INSERT INTO movie (id, title, kind, release_year, synopsis, rating, directors_json, cast_json, created_at, updated_at)
    SELECT 'series' || n, 'The Silent Harbor Series ' || n, 'series', 1930 + n % 90, 'More letters.', n % 10,
        json_array('Director' || n), json_array('Extra' || (n % 7)), '2021-01-01T00:00:00.000Z', ''
    FROM seed WHERE n < 200;

    INSERT INTO media_file (id, movie_id, library_folder_id, rel_path, file_name, file_size, modified_at, duration, season, episode)
    SELECT 'episode' || n, 'series' || (n / 50), 'f', 's' || n || '.mkv', 's' || n || '.mkv', 1, '', 1400,
        1 + n % 50 / 25, 1 + n % 25
    FROM seed ORDER BY id;

    INSERT INTO episode SELECT 'series' || (n / 50), 1 + n % 50 / 25, 1 + n % 25, 'Title ' || n, 'What happens.' FROM seed;
    INSERT INTO watch_progress SELECT 'episode' || n, 60, 1400, 1, '2026-01-02T00:00:00.000Z' FROM seed WHERE n % 20 = 0;
    DROP TABLE seed;
";

/// `cargo test --release --test large_library -- --nocapture`
#[tokio::test]
#[cfg_attr(debug_assertions, ignore = "only a release build is held to the limit")]
async fn ten_thousand_movies() {
    let dir = tempfile::tempdir().unwrap();
    let pool = db::open(&dir.path().join("reelvault.db")).await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    sqlx::raw_sql(SEED).execute(&mut *tx).await.unwrap();
    let ids: Vec<String> = sqlx::query_scalar("SELECT id FROM movie")
        .fetch_all(&mut *tx)
        .await
        .unwrap();
    assert_eq!(ids.len(), FILMS + SERIES);
    for id in &ids {
        reindex_movie(&mut tx, id).await.unwrap();
    }
    tx.commit().await.unwrap();

    let all = MovieQuery::default;
    let find = |text: &str| MovieQuery {
        text: text.into(),
        ..all()
    };
    let cases = [
        ("everything", all(), FILMS + SERIES),
        (
            "every film",
            MovieQuery {
                kind: Some(Kind::Movie),
                ..all()
            },
            FILMS,
        ),
        (
            "every series",
            MovieQuery {
                kind: Some(Kind::Series),
                ..all()
            },
            SERIES,
        ),
        // The first letters typed match every title.
        ("search that matches all", find("th"), FILMS + SERIES),
        ("search by actor", find("actor399"), 25),
        (
            "search and every filter",
            MovieQuery {
                genre_ids: vec!["g0".into(), "g1".into(), "g2".into(), "g3".into()],
                year_min: Some(1930),
                year_max: Some(2019),
                rating_min: Some(0.0),
                runtime_min: Some(70),
                runtime_max: Some(189),
                resolution: Some(Resolution::Fhd),
                ..find("silent harb")
            },
            FILMS / 4,
        ),
        (
            "recently watched",
            MovieQuery {
                recently_watched: true,
                sort: Sort::WatchedDesc,
                ..all()
            },
            FILMS / 20 + SERIES,
        ),
        (
            "sorted by rating",
            MovieQuery {
                sort: Sort::RatingDesc,
                ..all()
            },
            FILMS + SERIES,
        ),
    ];
    let mut slow = vec![];
    for (name, query, expected) in cases {
        // The best of five, so that other programs do not decide the result.
        let mut best = Duration::MAX;
        for _ in 0..5 {
            let start = Instant::now();
            let page = get_movies(&pool, &query).await.unwrap();
            best = best.min(start.elapsed());
            // No page limit: the film list asks for all of them.
            assert_eq!(page.items.len(), expected, "{name}");
            assert_eq!(page.total, expected as i64, "{name}");
        }
        println!("{name}: {best:?}");
        if best >= LIMIT {
            slow.push(format!("{name}: {best:?}"));
        }
    }
    let mut best = Duration::MAX;
    for _ in 0..5 {
        let start = Instant::now();
        let started = continue_watching(&pool).await.unwrap();
        best = best.min(start.elapsed());
        assert_eq!(started.len(), FILMS / 20 + SERIES);
    }
    println!("continue watching: {best:?}");
    if best >= LIMIT {
        slow.push(format!("continue watching: {best:?}"));
    }
    assert!(slow.is_empty(), "over {LIMIT:?}: {slow:?}");
}

/// 400 series with 25 episodes each. A third was watched.
const SEED_SERIES: &str = "
    INSERT INTO library_folder (id, name, volume_id, rel_path, last_known_path)
    VALUES ('f', 'Series', 'AAAA0001', 'Series', 'E:\\Series');

    CREATE TEMP TABLE seed AS
    WITH RECURSIVE number(n) AS (SELECT 0 UNION ALL SELECT n + 1 FROM number WHERE n < 9999)
    SELECT n, lower(hex(randomblob(16))) AS id FROM number;

    INSERT INTO movie (id, title, kind, created_at, updated_at)
    SELECT 'series' || n, 'Series ' || n, 'series', '', '' FROM seed WHERE n < 400;

    INSERT INTO media_file (id, movie_id, library_folder_id, rel_path, file_name, file_size, modified_at, duration, season, episode)
    SELECT id, 'series' || (n % 400), 'f', n || '.mkv', n || '.mkv', 1, '', 1400, 1 + n / 400 / 13, 1 + n / 400 % 13
    FROM seed ORDER BY id;

    INSERT INTO episode SELECT 'series' || (n % 400), 1 + n / 400 / 13, 1 + n / 400 % 13, 'Title ' || n, 'What happens.' FROM seed;
    INSERT INTO watch_progress SELECT id, 60, 1400, n % 2, '2026-01-01T00:00:00.000Z' FROM seed WHERE n % 3 = 0;
    DROP TABLE seed;
";

#[tokio::test]
#[cfg_attr(debug_assertions, ignore = "only a release build is held to the limit")]
async fn ten_thousand_episodes() {
    let dir = tempfile::tempdir().unwrap();
    let pool = db::open(&dir.path().join("reelvault.db")).await.unwrap();
    sqlx::raw_sql(SEED_SERIES).execute(&pool).await.unwrap();
    let mut slow = vec![];
    for (name, limit, expected) in [("every series", None, 400), ("one row", Some(20), 20)] {
        let query = MovieQuery {
            limit,
            ..MovieQuery::default()
        };
        let mut best = Duration::MAX;
        for _ in 0..5 {
            let start = Instant::now();
            let page = get_movies(&pool, &query).await.unwrap();
            best = best.min(start.elapsed());
            assert_eq!(page.items.len(), expected, "{name}");
            assert!(page.items.iter().all(|card| card.episode_count == 25));
        }
        println!("{name}: {best:?}");
        if best >= LIMIT {
            slow.push(format!("{name}: {best:?}"));
        }
    }
    assert!(slow.is_empty(), "over {LIMIT:?}: {slow:?}");
}
