//! Tells episodes from films by their file names, a whole library folder at a time.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::LazyLock,
};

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
/// `Naruto - 01`, the way anime is named. Clear only behind the name of a group.
static DASH: LazyLock<Regex> = LazyLock::new(|| {
    regex(r"(?i)\s-\s(?<number>\d{1,4})(?:-(?<end>\d{1,4}))?(?:v\d)?(?:[\s\[(]|$)")
});
/// `Judul Episode 05`, `Judul Ep 05`, `Judul E05`.
static WORD: LazyLock<Regex> = LazyLock::new(|| {
    regex(r"(?i)\b(?:(?:episode|eps?)[ .-]*|e)(?<number>\d{1,4})(?:-(?<end>\d{1,4}))?(?:v\d)?\b")
});
/// `Judul [05]`.
static BRACKETS: LazyLock<Regex> = LazyLock::new(|| regex(r"(?i)\[(?<number>\d{1,4})(?:v\d)?\]"));
/// `Judul 05` or `05`, with nothing but brackets behind it.
static LAST: LazyLock<Regex> = LazyLock::new(|| {
    regex(r"(?i)(?:^|[\s.])(?<number>\d{1,4})(?:v\d)?(?:\s*[\[(][^\])]*[\])]?)*[\s.-]*$")
});
/// `05 Nama`. Folders with a ranking of films look the same, so only folders of a season count.
static FIRST: LazyLock<Regex> =
    LazyLock::new(|| regex(r"(?i)^\s*(?<number>\d{1,4})(?:v\d)?[\s.-]+\S"));
/// A folder that holds one season and does not name the series.
static SEASON_FOLDER: LazyLock<Regex> =
    LazyLock::new(|| regex(r"(?i)^(?:season|musim|s)[ .-]*(\d{1,2})$"));
/// What a folder with a whole season adds to the title: `Batch`, `01-24`.
static BATCH: LazyLock<Regex> =
    LazyLock::new(|| regex(r"(?i)[(\[]?\b(?:batch|\d{2,4}\s*[-~]\s*\d{2,4})\b[)\]]?"));
/// The season at the end of a title: `Judul S2`, `Judul Season 2`, `Judul 2nd Season`.
static SEASON_TAIL: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?i)^(?<title>.+?)[ -]+(?:(?:s|(?:season|musim) )(?<season>\d{1,2})|(?<nth>\d{1,2})(?:st|nd|rd|th) season|ova|oad|specials?|spesial|sp)$",
    )
});
/// `Judul - OVA 1`, `Judul SP1`.
static SPECIAL: LazyLock<Regex> = LazyLock::new(|| {
    regex(r"(?i)\b(?:ova|oad|specials?|spesial|sp)[ .-]*(?<number>\d{1,3})?(?:v\d)?\b")
});
static SPECIALS_FOLDER: LazyLock<Regex> =
    LazyLock::new(|| regex(r"(?i)^(?:ova|oad|specials?|spesial|sp)$"));
/// An opening or ending without credits: `NCOP1`, `NCED`.
static SONG: LazyLock<Regex> = LazyLock::new(|| regex(r"(?i)\bnc(?:op|ed)"));
static EXTRAS_FOLDER: LazyLock<Regex> =
    LazyLock::new(|| regex(r"(?i)^(?:extras?|bonus|nc|creditless)$"));

/// How many episodes it takes to trust a vague name.
const ENOUGH: usize = 3;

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
    let files: Vec<File> = rel_paths
        .iter()
        .filter_map(|path| File::new(path))
        .collect();
    let mut found = HashMap::new();
    // Every way to read a vague name, and the episodes that each way gives.
    let mut vague = Vec::new();
    let mut groups = HashMap::<_, HashSet<_>>::new();
    for file in &files {
        if let Some(episode) = file.clear() {
            found.insert(file.path.to_owned(), episode);
            continue;
        }
        if file.is_extra() {
            continue;
        }
        for (kind, episode) in file.vague(file.folder.only_season) {
            let group = (file.dir(), normalize_title(&episode.title), kind);
            groups
                .entry(group.clone())
                .or_default()
                .insert((episode.season, episode.episode));
            vague.push((file.path, group, episode));
        }
    }
    for (path, group, episode) in vague {
        if groups[&group].len() >= ENOUGH {
            found.entry(path.to_owned()).or_insert(episode);
        }
    }

    let mut series = HashMap::<_, HashMap<_, _>>::new();
    for file in &files {
        if let Some(episode) = found.get(file.path) {
            series.entry(&file.folder.home).or_default().insert(
                normalize_title(&episode.title),
                (episode.title.clone(), episode.year),
            );
        }
    }
    for file in &files {
        if found.contains_key(file.path) {
            continue;
        }
        let (Some(special), Some(here)) = (file.special(), series.get(&file.folder.home)) else {
            continue;
        };
        let of = |title: &str| here.get(&normalize_title(title));
        let folder = &file.folder;
        let owner = match &special.title {
            Some((title, _)) if of(title).is_some() => of(title),
            Some(_) if !folder.is_inner() => None,
            _ => folder.title.as_deref().and_then(|title| {
                // Extras are of the only series here, whatever the folder is called.
                let only = here.values().next().filter(|_| here.len() == 1);
                of(title).or(only.filter(|_| folder.is_inner()))
            }),
        };
        if let Some((title, year)) = owner.cloned() {
            found.insert(file.path.to_owned(), special.of(title, year));
        }
    }
    found
}

/// Reads a file that is known to be an episode, so a vague name is enough.
pub fn read_known(rel_path: &str) -> Option<EpisodeName> {
    let file = File::new(rel_path)?;
    file.clear()
        .or_else(|| {
            let special = file.special()?;
            let folder = &file.folder;
            let of_folder = || Some((folder.title.clone()?, folder.year));
            let named = special.title.clone().filter(|_| !folder.is_inner());
            let (title, year) = named.or_else(of_folder)?;
            Some(special.of(title, year))
        })
        .or_else(|| Some(file.vague(true).into_iter().next()?.1))
}

struct File<'a> {
    path: &'a str,
    /// Without the group in front.
    name: String,
    has_group: bool,
    folder: Folder,
}

impl<'a> File<'a> {
    fn new(path: &'a str) -> Option<Self> {
        let stem = Path::new(path).file_stem()?.to_str()?.replace('_', " ");
        Some(Self {
            path,
            name: without_prefix(&stem).to_owned(),
            has_group: stem.trim_start().starts_with('['),
            folder: Folder::of(Path::new(path)),
        })
    }

    fn dir(&self) -> Option<&'a Path> {
        Path::new(self.path).parent()
    }

    /// What follows a tag describes the release, and its numbers count nothing.
    fn front(&self) -> &str {
        let end = TAG
            .find(&self.name)
            .map_or(self.name.len(), |tag| tag.start());
        &self.name[..end]
    }

    /// Reads a name that can only be an episode.
    fn clear(&self) -> Option<EpisodeName> {
        let bare = TAG.replace_all(&self.name, " ");
        [self.front(), &*bare].into_iter().find_map(|name| {
            let mark = [&SEASON_EPISODE, &CROSS]
                .into_iter()
                .find_map(|pattern| Mark::find(pattern, name))
                .or_else(|| {
                    Mark::find(&DASH, name).filter(|mark| self.has_group && !mark.is_year())
                })?;
            self.episode(&name[..mark.start], None, mark)
        })
    }

    /// Reads a name that could be a film too, best guess first. Files only support each other when
    /// what comes with the guess is the same: the year in the name, because films of different
    /// years are no series, and whether the name has a title, because `86 01` is not episode 86.
    fn vague(&self, number_first: bool) -> Vec<((Option<i32>, bool), EpisodeName)> {
        let name = self.front();
        let year = title(&self.name).and_then(|(_, year)| year);
        let first = [(&FIRST, None)].into_iter().filter(|_| number_first);
        let rest = [&WORD, &DASH, &BRACKETS, &LAST].map(|pattern| (pattern, year));
        first
            .chain(rest)
            .filter_map(|(pattern, year)| {
                let mark = Mark::find(pattern, name).filter(|mark| !mark.is_year())?;
                let before = &name[..mark.start];
                let has_title = title(before).is_some();
                Some(((year, has_title), self.episode(before, year, mark)?))
            })
            .collect()
    }

    /// Neither an episode nor a special, but part of a series all the same.
    fn is_extra(&self) -> bool {
        self.folder.extras || SONG.is_match(&self.name)
    }

    /// Reads a file that only belongs to a series when there is one around it.
    fn special(&self) -> Option<Special> {
        let name = self.front();
        let title = |end: usize| {
            let (title, year) = title(&name[..end])?;
            Some((split_season(title).0, year))
        };
        if let Some(song) = SONG.find(name) {
            return Some(Special {
                title: title(song.start()),
                season: None,
                number: None,
            });
        }
        if let Some(found) = SPECIAL.captures(name) {
            return Some(Special {
                title: title(found.get(0)?.start()),
                season: Some(0),
                number: found.name("number").and_then(|n| n.as_str().parse().ok()),
            });
        }
        let in_specials = !self.folder.extras && self.folder.season == Some(0);
        let number = || self.vague(true).into_iter().next()?.1.episode;
        (self.folder.extras || in_specials).then(|| Special {
            title: None,
            season: in_specials.then_some(0),
            number: in_specials.then(number).flatten(),
        })
    }

    /// `before` is what comes before the mark: the title, or nothing when the folder has it.
    fn episode(&self, before: &str, year: Option<i32>, mark: Mark) -> Option<EpisodeName> {
        let folder = &self.folder;
        let (title, year, tail) = match title(before) {
            Some((title, own)) if mark.season.is_none() => {
                let (title, season) = split_season(title);
                (title, own.or(year), season)
            }
            Some((title, own)) => (title, own.or(year), None),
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
}

/// What a series has besides its episodes.
struct Special {
    title: Option<(String, Option<i32>)>,
    season: Option<i64>,
    number: Option<i64>,
}

impl Special {
    fn of(&self, title: String, year: Option<i32>) -> EpisodeName {
        EpisodeName {
            title,
            year,
            season: self.season,
            episode: self.number,
            episode_end: None,
        }
    }
}

/// Where a file name says which episode it is. What comes before `start` is the title.
struct Mark {
    start: usize,
    season: Option<i64>,
    number: i64,
    end: Option<i64>,
}

impl Mark {
    fn find(pattern: &Regex, name: &str) -> Option<Self> {
        let found: Captures = pattern.captures(name)?;
        let part = |part| found.name(part)?.as_str().parse::<i64>().ok();
        let number = part("number")?;
        Some(Self {
            start: found.get(0)?.start(),
            season: part("season"),
            number,
            end: part("end").filter(|end| *end > number),
        })
    }

    fn is_year(&self) -> bool {
        (1900..2100).contains(&self.number)
    }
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
    /// Below a folder with extras.
    extras: bool,
    /// The folder of the series: the first one that is not just a part of it.
    home: PathBuf,
}

impl Folder {
    fn of(file: &Path) -> Self {
        let mut found = Self::default();
        for folder in file.ancestors().skip(1) {
            found.home = folder.to_owned();
            let name = folder.file_name().and_then(|name| name.to_str());
            let Some((title, year)) = name.and_then(|name| title(&BATCH.replace_all(name, " ")))
            else {
                break;
            };
            if EXTRAS_FOLDER.is_match(&title) {
                found.extras = true;
                continue;
            }
            if !found.only_season && SPECIALS_FOLDER.is_match(&title) {
                found.season = Some(0);
                found.only_season = true;
                continue;
            }
            if let Some(season) = SEASON_FOLDER
                .captures(&title)
                .filter(|_| !found.only_season)
            {
                found.season = season[1].parse().ok();
                found.only_season = true;
                continue;
            }
            let (title, season) = split_season(title);
            found.season = found.season.or(season);
            (found.title, found.year) = (Some(title), year);
            break;
        }
        found
    }

    /// Whether the file sits in a folder that is only a part of the series.
    fn is_inner(&self) -> bool {
        self.extras || self.only_season
    }

    fn season_of(&self, title: &str) -> Option<i64> {
        let same = |own: &String| normalize_title(own) == normalize_title(title);
        self.season
            .filter(|_| self.only_season || self.title.as_ref().is_some_and(same))
    }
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
    fn vague_marks_need_three_files() {
        for form in [
            "Judul - 0#.mkv",
            "Judul Episode 0#.mkv",
            "Judul Ep 0#.mkv",
            "Judul.Ep0#.720p.mkv",
            "Judul E0#.mkv",
            "Judul 0#.mkv",
            "Judul.0#.720p.mkv",
            "Judul 0# [8F3E05A1].mkv",
            "Judul [0#].mkv",
            "[Grup] Judul [0#][1080p].mkv",
        ] {
            let files = ["1", "2", "3"].map(|number| form.replace('#', number));
            let files = files.each_ref().map(String::as_str);
            assert_eq!(read(&files), ["Judul E1", "Judul E2", "Judul E3"], "{form}");
            assert_eq!(read(&files[..2]), ["film", "film"], "{form}");
        }
    }

    #[test]
    fn three_files_must_be_three_episodes_of_one_series() {
        for files in [
            ["Judul 1.mkv", "Judul 1.mp4", "Judul 2.mkv"],
            ["Judul 1.mkv", "Judul 2.mkv", "Lain 3.mkv"],
            ["a\\Judul 1.mkv", "a\\Judul 2.mkv", "b\\Judul 3.mkv"],
        ] {
            assert_eq!(read(&files), ["film"; 3], "{files:?}");
        }
        assert_eq!(
            read(&["Judul S1 01.mkv", "Judul S1 02.mkv", "Judul S2 01.mkv"]),
            ["Judul S1 E1", "Judul S1 E2", "Judul S2 E1"]
        );
    }

    #[test]
    fn folder_names_the_series_when_the_files_do_not() {
        for (folder, files, expected) in [
            (
                "Judul (2019)\\Season 2",
                ["01.mkv", "02.mkv", "03.mkv"],
                "Judul (2019) S2",
            ),
            (
                "Judul\\Season 02 [1080p]",
                ["01.mkv", "02.mkv", "03.mkv"],
                "Judul S2",
            ),
            (
                "[Grup] Judul Batch 01-12 [1080p]",
                ["01.mkv", "02.mkv", "03.mkv"],
                "Judul",
            ),
            (
                "Judul\\Musim 1",
                ["01 Awal.mkv", "02 - Area 51.mkv", "03 Musim 1999.mkv"],
                "Judul S1",
            ),
            (
                "Judul",
                ["Episode 1 - Awal.mkv", "Episode 2.mkv", "Episode 3.mkv"],
                "Judul",
            ),
            // The number in the title does not count.
            (
                "86\\Season 1",
                ["86 01.mkv", "86 02.mkv", "86 03.mkv"],
                "86 S1",
            ),
        ] {
            let files = files.map(|file| format!("{folder}\\{file}"));
            let expected = [1, 2, 3].map(|number| format!("{expected} E{number}"));
            assert_eq!(read(&files.each_ref().map(String::as_str)), expected);
        }
    }

    #[test]
    fn specials_and_songs_join_their_series() {
        let series = "Judul\\[Grup] Judul - 01.mkv";
        for (file, expected) in [
            ("Judul\\Judul - OVA 1.mkv", "Judul S0 E1"),
            ("Judul\\Judul SP1.mkv", "Judul S0 E1"),
            ("Judul\\Specials\\01.mkv", "Judul S0 E1"),
            ("Judul\\Judul - NCOP1.mkv", "Judul"),
            ("Judul\\Judul NCED.mkv", "Judul"),
            ("Judul\\Extras\\Wawancara 1.mkv", "Judul"),
            ("Judul\\Extras\\Judul - OVA 2.mkv", "Judul S0 E2"),
            ("Judul\\OVA 1.mkv", "Judul S0 E1"),
            ("Judul\\Judul The Movie.mkv", "film"),
            ("Judul\\Lain SP1.mkv", "film"),
            ("Judul\\Season 1\\Extras\\Wawancara.mkv", "Judul"),
            ("Judul\\Specials\\Judul - 02.mkv", "Judul S0 E2"),
            ("Lain\\Extras\\Wawancara.mkv", "film"),
        ] {
            assert_eq!(read(&[series, file])[1], expected, "{file}");
            assert_eq!(read(&[file]), ["film"], "{file}");
        }
        // A film that starts with the word, in a folder of mixed things.
        assert_eq!(
            read(&[
                "Unduhan\\[Grup] Judul - 01.mkv",
                "Unduhan\\Special 26 (2013).mkv"
            ])[1],
            "film"
        );
        // Loose files in the library folder itself are nobody's extras.
        assert_eq!(
            read(&["[Grup] Judul - 01.mkv", "Extras\\Wawancara.mkv"])[1],
            "film"
        );
    }

    #[test]
    fn three_songs_are_no_series() {
        let files = ["Judul NCOP 1.mkv", "Judul NCOP 2.mkv", "Judul NCOP 3.mkv"];
        assert_eq!(read(&files), ["film"; 3]);
    }

    #[test]
    fn known_episode_may_have_a_vague_name() {
        for (file, expected) in [
            ("Judul S02E03.mkv", "Judul S2 E3"),
            ("Judul - 05.mkv", "Judul E5"),
            ("Judul 05.mkv", "Judul E5"),
            ("Judul\\05.mkv", "Judul E5"),
            ("Judul\\05 Nama.mkv", "Judul E5"),
        ] {
            assert_eq!(
                read_known(file).as_ref().map(show).as_deref(),
                Some(expected),
                "{file}"
            );
        }
        for (file, expected) in [
            ("Judul - OVA 1.mkv", "Judul S0 E1"),
            ("Judul - NCOP1.mkv", "Judul"),
            ("Judul\\Extras\\Wawancara.mkv", "Judul"),
        ] {
            let found = read_known(file).as_ref().map(show);
            assert_eq!(found.as_deref(), Some(expected), "{file}");
        }
        assert_eq!(read_known("Judul.mkv"), None);
    }

    #[test]
    fn numbered_films_stay_films() {
        for files in [
            [
                "Star Wars Episode 4 (1977).mkv",
                "Star Wars Episode 5 (1980).mkv",
                "Star Wars Episode 6 (1983).mkv",
            ],
            [
                "Star Wars\\Episode 4 (1977).mkv",
                "Star Wars\\Episode 5 (1980).mkv",
                "Star Wars\\Episode 6 (1983).mkv",
            ],
            ["Top\\01 Heat.mkv", "Top\\02 Dune.mkv", "Top\\03 Alien.mkv"],
            [
                "Judul 1 (2001).mkv",
                "Judul 2 (2003).mkv",
                "Judul 3 (2005).mkv",
            ],
            ["01.mkv", "02.mkv", "03.mkv"],
            ["Judul 2001.mkv", "Judul 2002.mkv", "Judul 2003.mkv"],
        ] {
            assert_eq!(read(&files), ["film"; 3], "{files:?}");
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
