//! What is in a series, and which episode comes next.

use serde::Serialize;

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

impl Episode {
    /// Neither a special nor an extra.
    pub fn is_regular(&self) -> bool {
        self.season >= Some(1) && self.number.is_some()
    }
}

/// The episode that Play starts, as an index: the one watched last while it is not finished, else
/// the next one that is not. Takes episodes in order. Specials and extras only count when there is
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
        .filter(|at| episodes[line[*at]].last_watched_at.is_some())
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

    /// `1x02` with marks behind it: `w` watched, `d` done, `m` missing, `o` offline. A digit after
    /// `w` or `d` tells when. `x` alone is an extra.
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
                    episode.position_sec = Some(600);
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
            ("all missing", vec!["1x1 m", "1x2 m"], Some("1x1")),
            ("empty", vec![], None),
        ] {
            let list: Vec<_> = episodes.iter().map(|text| episode(text)).collect();
            let found = next_up(&list).map(|index| episodes[index].split(' ').next().unwrap());
            assert_eq!(found, expected, "{case}");
        }
    }
}
