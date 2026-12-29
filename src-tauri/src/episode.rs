//! Tells episodes from films by their file names, a whole library folder at a time.

use std::{collections::HashMap, path::Path, sync::LazyLock};

use regex::{Captures, Regex};

use crate::filename::{TAG, normalize_title, parse_name, without_prefix};

/// `S01E02`, `S01E05-E06`, `S01E05-06`.
static SEASON_EPISODE: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?i)\bs(?<season>\d{1,2})[ .-]*e(?<number>\d{1,4})(?:(?:[ .-]*e|-)(?<end>\d{1,4}))?(?:v\d)?\b",
    )
});
/// `1x02`.
static CROSS: LazyLock<Regex> =
    LazyLock::new(|| regex(r"(?i)\b(?<season>\d{1,2})x(?<number>\d{2,3})\b"));
/// `Naruto - 01`, the way anime is named.
static DASH: LazyLock<Regex> = LazyLock::new(|| {
    regex(r"(?i)\s-\s(?<number>\d{1,4})(?:-(?<end>\d{1,4}))?(?:v\d)?(?:[\s\[(]|$)")
});
/// A folder that holds one season and does not name the series.
static SEASON_FOLDER: LazyLock<Regex> =
    LazyLock::new(|| regex(r"(?i)^(?:season|musim|s)[ ._-]*(\d{1,2})$"));
/// The season at the end of a title: `Judul S2`, `Judul Season 2`, `Judul 2nd Season`.
static SEASON_TAIL: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?i)^(?<title>.+?)[ -]+(?:(?:s|(?:season|musim) )(?<season>\d{1,2})|(?<nth>\d{1,2})(?:st|nd|rd|th) season|ova|oad|specials?|spesial)$",
    )
});

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("pattern is valid")
}

/// Which episode a file is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpisodeName {
    /// Of the series.
    pub title: String,
    pub year: Option<i32>,
    /// `None` when neither the file nor its folder names one. 0 holds the specials.
    pub season: Option<i64>,
    /// `None` for an extra, such as an opening song.
    pub episode: Option<i64>,
    /// The last one, when the file holds more than one.
    pub episode_end: Option<i64>,
}

/// The files that are episodes. Any other file is a film.
pub fn read_episodes(rel_paths: &[String]) -> HashMap<String, EpisodeName> {
    rel_paths
        .iter()
        .filter_map(|path| Some((path.clone(), read(path)?)))
        .collect()
}

/// Where a file name says which episode it is. What comes before `start` is the title.
struct Mark {
    start: usize,
    season: Option<i64>,
    number: i64,
    end: Option<i64>,
}

fn read(rel_path: &str) -> Option<EpisodeName> {
    let path = Path::new(rel_path);
    let stem = path.file_stem()?.to_str()?.replace('_', " ");
    let name = without_prefix(&stem);
    // What follows a tag describes the release, and its numbers count nothing.
    let front = &name[..TAG.find(name).map_or(name.len(), |tag| tag.start())];
    let has_group = stem.trim_start().starts_with('[');
    let bare = TAG.replace_all(name, " ");
    let (name, mark) = [front, &*bare]
        .into_iter()
        .find_map(|name| Some((name, find_mark(name, has_group)?)))?;

    let folder = Folder::of(path);
    let (title, year, tail) = match title(&name[..mark.start]) {
        Some((title, year)) if mark.season.is_none() => {
            let (title, season) = split_season(title);
            (title, year, season)
        }
        Some((title, year)) => (title, year, None),
        None => (folder.title.clone()?, folder.year, None),
    };
    Some(EpisodeName {
        season: mark.season.or(tail).or_else(|| folder.season_of(&title)),
        year,
        title,
        episode: Some(mark.number),
        episode_end: mark.end,
    })
}

fn find_mark(name: &str, has_group: bool) -> Option<Mark> {
    let number = |found: &Captures, part| found.name(part)?.as_str().parse::<i64>().ok();
    let mark = |found: Captures| {
        let first = number(&found, "number")?;
        Some(Mark {
            start: found.get(0)?.start(),
            season: found.name("season").and(number(&found, "season")),
            number: first,
            end: found
                .name("end")
                .and(number(&found, "end"))
                .filter(|end| *end > first),
        })
    };
    let clear = [&SEASON_EPISODE, &CROSS]
        .into_iter()
        .find_map(|pattern| mark(pattern.captures(name)?));
    clear.or_else(|| mark(DASH.captures(name)?).filter(|mark| has_group && !is_year(mark.number)))
}

fn is_year(number: i64) -> bool {
    (1900..2100).contains(&number)
}

/// Title and year in a part of a name. `None` when there are no letters or digits in it.
fn title(text: &str) -> Option<(String, Option<i32>)> {
    if !text.contains(char::is_alphanumeric) {
        return None;
    }
    // It has no extension any more. Keep its dots from looking like one.
    let name = parse_name(&format!("{text}.mkv"));
    Some((name.title, name.year))
}

/// Takes the season off the end of a title.
fn split_season(title: String) -> (String, Option<i64>) {
    let Some(found) = SEASON_TAIL.captures(&title) else {
        return (title, None);
    };
    let season = found
        .name("season")
        .or_else(|| found.name("nth"))
        .map_or(Some(0), |season| season.as_str().parse().ok());
    (found["title"].to_owned(), season)
}

/// What the folders around a file say.
#[derive(Default)]
struct Folder {
    title: Option<String>,
    year: Option<i32>,
    season: Option<i64>,
    /// The folder holds a season and nothing else, whatever the series is called.
    only_season: bool,
}

impl Folder {
    fn of(file: &Path) -> Self {
        let mut names = file
            .ancestors()
            .skip(1)
            .filter_map(|folder| folder.file_name()?.to_str());
        let mut found = Self::default();
        let Some(mut name) = names.next() else {
            return found;
        };
        if let Some(season) = SEASON_FOLDER.captures(name) {
            found.season = season[1].parse().ok();
            found.only_season = true;
            let Some(parent) = names.next() else {
                return found;
            };
            name = parent;
        }
        if let Some((title, year)) = title(name) {
            let (title, season) = split_season(title);
            found.season = found.season.or(season);
            (found.title, found.year) = (Some(title), year);
        }
        found
    }

    fn season_of(&self, title: &str) -> Option<i64> {
        let same = |own: &String| normalize_title(own) == normalize_title(title);
        self.season
            .filter(|_| self.only_season || self.title.as_ref().is_some_and(same))
    }
}

/// Reads a file that is known to be an episode, so a vague name is enough.
pub fn read_known(rel_path: &str) -> Option<EpisodeName> {
    read(rel_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `Title (year) S1 E5-6`. Parts that are not known are left out.
    fn show(name: &EpisodeName) -> String {
        let mut text = name.title.clone();
        let part =
            |mark: &str, value: Option<i64>| value.map_or(String::new(), |v| format!("{mark}{v}"));
        text += &name.year.map_or(String::new(), |year| format!(" ({year})"));
        text += &part(" S", name.season);
        text += &part(" E", name.episode);
        text + &part("-", name.episode_end)
    }

    /// Reads these files as one library folder. A film shows as `film`.
    fn read(files: &[&str]) -> Vec<String> {
        let paths: Vec<String> = files.iter().map(|file| file.to_string()).collect();
        let found = read_episodes(&paths);
        let text = |path| found.get(path).map_or("film".to_owned(), show);
        paths.iter().map(text).collect()
    }

    #[test]
    fn clear_marks_need_no_other_file() {
        for (file, expected) in [
            ("Breaking.Bad.S01E02.720p.mkv", "Breaking Bad S1 E2"),
            ("Show.2019.S01E01.mkv", "Show (2019) S1 E1"),
            ("Show (2019) - S01E01 - 24 Hours.mkv", "Show (2019) S1 E1"),
            ("Show s1 e3 Name.mp4", "Show S1 E3"),
            ("Show S00E01.mkv", "Show S0 E1"),
            ("Show 1x02.avi", "Show S1 E2"),
            ("Show S01E05-E06.mkv", "Show S1 E5-6"),
            ("Show S01E05E06.mkv", "Show S1 E5-6"),
            ("Show S01E05-06.mkv", "Show S1 E5-6"),
            ("Show.S01E05-1080p.mkv", "Show S1 E5"),
            ("Show 720p S01E02.mkv", "Show S1 E2"),
            ("[Grup] Naruto - 01 [1080p][8F3E05A1].mkv", "Naruto E1"),
            ("[Grup]_Naruto_-_01_[1080p].mkv", "Naruto E1"),
            ("[Grup] One Piece - 1085 (1080p).mkv", "One Piece E1085"),
            (
                "[Grup] Mob Psycho 100 S2 - 05v2.mkv",
                "Mob Psycho 100 S2 E5",
            ),
            ("[Grup] 86 - 03.mkv", "86 E3"),
            ("[Grup] Judul 2nd Season - 04.mkv", "Judul S2 E4"),
            ("[Grup] Judul Season 3 - 04 (x265 10bit).mkv", "Judul S3 E4"),
            ("[Grup] Judul OVA - 01.mkv", "Judul S0 E1"),
        ] {
            assert_eq!(read(&[file]), [expected], "{file}");
        }
    }

    #[test]
    fn folders_name_the_series_and_the_season() {
        for (file, expected) in [
            ("Judul\\S01E01.mkv", "Judul S1 E1"),
            (
                "Judul (2019)\\Season 2\\S02E01 - Awal.mkv",
                "Judul (2019) S2 E1",
            ),
            ("Judul\\Season 2\\[Grup] Judul - 01.mkv", "Judul S2 E1"),
            ("Judul S2 1080p\\[Grup] Judul - 01.mkv", "Judul S2 E1"),
            // The folder of another series says nothing about this one.
            ("Lain S2\\[Grup] Judul - 01.mkv", "Judul E1"),
            // The file knows better.
            ("Judul\\Season 2\\Judul S03E01.mkv", "Judul S3 E1"),
        ] {
            assert_eq!(read(&[file]), [expected], "{file}");
        }
    }

    #[test]
    fn films_stay_films() {
        for file in [
            "Ocean's 8.mkv",
            "Interstellar 1920x1080.mkv",
            "Blade Runner 2049.mkv",
            "[Grup] Judul - 2019 [1080p].mkv",
            "[Grup] Dune.2021.1080p.mkv",
            "Star Wars Episode 4 A New Hope (1977).mkv",
            // Nothing names the series.
            "S01E01.mkv",
        ] {
            assert_eq!(read(&[file]), ["film"], "{file}");
        }
    }
}
