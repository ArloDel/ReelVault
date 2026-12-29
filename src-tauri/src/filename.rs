use std::{path::Path, sync::LazyLock};

use chrono::{Datelike, Utc};
use regex::Regex;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// `[Group]`, `www.site.com -`, or `SITE.TLD-` before the title.
/// Only upper case for the last one, so `Mad.Max-Fury.Road` stays whole.
static PREFIX: LazyLock<Regex> = LazyLock::new(|| {
    regex(r"^(\s*\[[^\]]*\]|\s*(?i:www\.[\w-]+\.[a-z]{2,})\s*-|\s*[A-Z0-9]+\.[A-Z]{2,}\s*-)+")
});
static BRACKETED_YEAR: LazyLock<Regex> = LazyLock::new(|| regex(r"[(\[]((?:19|20)\d{2})[)\]]"));
static PLAIN_YEAR: LazyLock<Regex> = LazyLock::new(|| regex(r"\b(?:19|20)\d{2}\b"));
/// Everything from the first of these on describes the release, not the film.
pub(crate) static TAG: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?i)\b(\d{3,4}p|\d{3,4}x\d{3,4}|4k|uhd|blu-?ray|b[dr]rip|web-?(rip|dl)|dvdrip|hdrip|hdtv|remux|[xh]\.?26[45]|hevc|xvid|(?:8|10|12)-?bit)\b",
    )
});

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("pattern is valid")
}

#[derive(Debug, PartialEq, Eq)]
pub struct ParsedName {
    pub title: String,
    pub year: Option<i32>,
}

/// Guesses title and release year from a video file name.
pub fn parse_name(file_name: &str) -> ParsedName {
    let stem = Path::new(file_name)
        .file_stem()
        .map_or(file_name.into(), |s| s.to_string_lossy());
    // `\b` counts `_` as part of a word.
    let stem = stem.replace('_', " ");
    let name = without_prefix(&stem);

    let (year, before, after) = match find_year(name) {
        Some((year, start, end)) => (Some(year), &name[..start], &name[end..]),
        None => (None, name, ""),
    };
    let title = [before, after]
        .into_iter()
        .map(clean_title)
        .find(|title| !title.is_empty())
        .unwrap_or_else(|| stem.trim().to_owned());
    ParsedName { title, year }
}

/// The name without the group or site in front of it.
pub(crate) fn without_prefix(name: &str) -> &str {
    &name[PREFIX.find(name).map_or(0, |m| m.end())..]
}

/// The year and where it sits in `name`.
fn find_year(name: &str) -> Option<(i32, usize, usize)> {
    if let Some(found) = BRACKETED_YEAR.captures_iter(name).last() {
        let whole = found.get(0)?;
        return Some((found[1].parse().ok()?, whole.start(), whole.end()));
    }
    let next_year = Utc::now().year() + 1;
    PLAIN_YEAR
        .find_iter(name)
        // A number that opens the name is the title: 1917, 2001 A Space Odyssey.
        .filter(|m| name[..m.start()].contains(char::is_alphanumeric))
        .filter_map(|m| Some((m.as_str().parse().ok()?, m.start(), m.end())))
        .filter(|(year, ..)| *year <= next_year)
        .last()
}

fn clean_title(raw: &str) -> String {
    let raw = &raw[..TAG.find(raw).map_or(raw.len(), |m| m.start())];
    let raw = raw.trim_matches(|c: char| c.is_whitespace() || "-.([".contains(c));
    // Dots stand for spaces only when there are no real ones: "Dr. Strange" keeps its dot.
    let spaced = if raw.contains(char::is_whitespace) {
        raw.to_owned()
    } else {
        raw.replace('.', " ")
    };
    spaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Form used to tell whether two titles are the same film. Never shown to the user.
pub fn normalize_title(title: &str) -> String {
    let plain: String = title
        .nfd()
        .filter(|c| !is_combining_mark(*c) && !matches!(c, '\'' | '’'))
        .flat_map(char::to_lowercase)
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(cases: &[(&str, &str, Option<i32>)]) {
        for (file, title, year) in cases {
            let expected = ParsedName {
                title: title.to_string(),
                year: *year,
            };
            assert_eq!(parse_name(file), expected, "{file}");
        }
    }

    #[test]
    fn year_in_brackets_wins() {
        check(&[
            ("John Wick (2014).mkv", "John Wick", Some(2014)),
            (
                "Blade Runner 2049 (2017).mkv",
                "Blade Runner 2049",
                Some(2017),
            ),
            ("2012 (2009).mkv", "2012", Some(2009)),
            ("Dune [2021] [1080p].mkv", "Dune", Some(2021)),
            ("Dr. Strange (2016).mkv", "Dr. Strange", Some(2016)),
        ]);
    }

    #[test]
    fn last_plain_year_is_used() {
        check(&[
            (
                "Mad.Max.Fury.Road.2015.1080p.BluRay.x264.mp4",
                "Mad Max Fury Road",
                Some(2015),
            ),
            (
                "Blade.Runner.2049.2017.2160p.mkv",
                "Blade Runner 2049",
                Some(2017),
            ),
            (
                "2001.A.Space.Odyssey.1968.mkv",
                "2001 A Space Odyssey",
                Some(1968),
            ),
            ("Spider-Man_2002_720p.avi", "Spider-Man", Some(2002)),
            ("Heat - 1995.mkv", "Heat", Some(1995)),
        ]);
    }

    #[test]
    fn number_in_title_is_not_a_year() {
        check(&[
            ("1917.mkv", "1917", None),
            // Not released yet, so it belongs to the title.
            ("Blade Runner 2049.mkv", "Blade Runner 2049", None),
            ("Interstellar 1920x1080.mkv", "Interstellar", None),
        ]);
    }

    #[test]
    fn release_tags_are_dropped() {
        check(&[
            ("Interstellar.mkv", "Interstellar", None),
            ("Interstellar.1080p.BluRay.mkv", "Interstellar", None),
            ("Interstellar 10bit.mkv", "Interstellar", None),
            ("[Grup] Dune.2021.1080p.mkv", "Dune", Some(2021)),
            (
                "SITE.TLD-2001_ A Space Odyssey (1968)-1080p.mp4",
                "2001 A Space Odyssey",
                Some(1968),
            ),
            ("www.Site.com - Heat (1995).mkv", "Heat", Some(1995)),
            (
                "Mad.Max-Fury.Road.2015.mkv",
                "Mad Max-Fury Road",
                Some(2015),
            ),
        ]);
    }

    #[test]
    fn title_is_never_empty() {
        check(&[
            ("(2014).mkv", "(2014)", Some(2014)),
            ("(2014) John Wick.mkv", "John Wick", Some(2014)),
            ("[Grup].mkv", "[Grup]", None),
            ("1080p.mkv", "1080p", None),
            (
                "千と千尋の神隠し (2001).mkv",
                "千と千尋の神隠し",
                Some(2001),
            ),
        ]);
    }

    #[test]
    fn normalized_titles_ignore_case_accents_and_punctuation() {
        for (title, expected) in [
            ("Spider-Man:  No Way Home", "spider man no way home"),
            ("Amélie", "amelie"),
            ("Ocean's Eleven", "oceans eleven"),
            ("Ocean’s Eleven", "oceans eleven"),
            ("千と千尋の神隠し", "千と千尋の神隠し"),
        ] {
            assert_eq!(normalize_title(title), expected);
        }
    }
}
