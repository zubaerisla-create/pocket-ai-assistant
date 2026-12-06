//! Words, chunks and duplicates, for English and Bangla text.

use std::collections::HashSet;

const CHUNK_CHARS: usize = 700;
const MIN_CHUNK_CHARS: usize = 80;
const NEAR_DUPLICATE: f32 = 0.8;

const STOP_WORDS: &[&str] = &[
    "a",
    "an",
    "the",
    "is",
    "are",
    "was",
    "were",
    "be",
    "to",
    "of",
    "in",
    "on",
    "at",
    "for",
    "and",
    "or",
    "it",
    "this",
    "that",
    "with",
    "as",
    "by",
    "from",
    "what",
    "which",
    "who",
    "how",
    "why",
    "when",
    "where",
    "do",
    "does",
    "did",
    "can",
    "you",
    "me",
    "i",
    "my",
    "please",
    "tell",
    "about",
    "give",
    "will",
    "would",
    "should",
    "ki",
    "ke",
    "keno",
    "kivabe",
    "koto",
    "amake",
    "bolo",
    "ar",
    "e",
    "o",
    "ta",
    "ti",
    "কি",
    "কী",
    "কে",
    "কেন",
    "কিভাবে",
    "কত",
    "আমাকে",
    "বলো",
    "বলুন",
    "এবং",
    "ও",
    "এর",
];

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || ('\u{980}'..='\u{9ff}').contains(&c)
}

/// Bangla digits as ASCII, so "১২০" and "120" are the same number.
#[must_use]
pub fn ascii_digits(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\u{9e6}'..='\u{9ef}' => char::from(b'0' + (c as u32 - 0x9e6) as u8),
            _ => c,
        })
        .collect()
}

/// Days ahead that count as "soon" for a schedule.
const SOON_DAYS: i64 = 30;
/// Days back that count as "recent" for a result.
const RECENT_DAYS: i64 = 14;
const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];
const FULL_MONTHS: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

/// True when the text names a day from `today` to a month later, such as
/// "Dec 07 2026", "7th December" or "2026-12-07".
#[must_use]
pub fn mentions_soon(text: &str, today: chrono::NaiveDate) -> bool {
    mentions_days(text, today, 0..=SOON_DAYS)
}

/// True when the text names a day from two weeks ago to today, as a result does.
#[must_use]
pub fn mentions_recent(text: &str, today: chrono::NaiveDate) -> bool {
    mentions_days(text, today, -RECENT_DAYS..=0)
}

/// True when the text names a day whose distance from `today`, in days, is in `days`.
fn mentions_days(
    text: &str,
    today: chrono::NaiveDate,
    days: std::ops::RangeInclusive<i64>,
) -> bool {
    use chrono::{Datelike, NaiveDate};
    let soon = |date: NaiveDate| days.contains(&(date - today).num_days());
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
        .filter(|word| !word.is_empty())
        .collect();
    let month = |word: &str| {
        let word = word.trim_matches('-');
        MONTHS
            .iter()
            .position(|short| word == *short)
            .or_else(|| FULL_MONTHS.iter().position(|full| word == *full))
            .or_else(|| (word == "sept").then_some(8))
    };
    let day = |word: &str| {
        let digits = word
            .trim_end_matches(|c: char| c.is_ascii_alphabetic())
            .trim_matches('-');
        digits.parse::<u32>().ok().filter(|d| (1..=31).contains(d))
    };
    for pair in words.windows(2) {
        let found = match (month(pair[0]), day(pair[1]), day(pair[0]), month(pair[1])) {
            (Some(m), Some(d), _, _) | (_, _, Some(d), Some(m)) => Some((m, d)),
            _ => None,
        };
        if let Some((m, d)) = found {
            let m = u32::try_from(m + 1).unwrap_or(1);
            // Without a year, "Jan 3" seen in December may be next year's.
            if (today.year() - 1..=today.year() + 1)
                .any(|year| NaiveDate::from_ymd_opt(year, m, d).is_some_and(soon))
            {
                return true;
            }
        }
    }
    words
        .iter()
        .any(|word| word.len() == 10 && NaiveDate::parse_from_str(word, "%Y-%m-%d").is_ok_and(soon))
}

/// Lowercase words without common filler words.
#[must_use]
pub fn words(text: &str) -> Vec<String> {
    ascii_digits(text)
        .to_lowercase()
        .split(|c: char| !is_word_char(c))
        // Bangla marks such as "।" are inside the Bangla block but end a sentence.
        .flat_map(|word| word.split(['\u{964}', '\u{965}']))
        .filter(|word| !word.is_empty() && !STOP_WORDS.contains(word))
        .map(singular)
        .collect()
}

/// "scores" as "score", "matches" as "match", "centuries" as "century", so a
/// question and a page match whichever form each uses. English only.
fn singular(word: &str) -> String {
    if word.len() <= 3 || !word.bytes().all(|b| b.is_ascii_lowercase()) {
        return word.to_owned();
    }
    if let Some(stem) = word.strip_suffix("ies") {
        return format!("{stem}y");
    }
    for ending in ["ches", "shes", "sses", "xes", "zes"] {
        if word.ends_with(ending) {
            return word[..word.len() - 2].to_owned();
        }
    }
    if word.ends_with('s') && !["ss", "us", "is"].iter().any(|end| word.ends_with(end)) {
        return word[..word.len() - 1].to_owned();
    }
    word.to_owned()
}

/// Splits text into pieces of about `CHUNK_CHARS` letters, at paragraph or sentence ends.
#[must_use]
pub fn chunks(text: &str) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut current = String::new();
    for paragraph in text
        .split('\n')
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        for sentence in sentences(paragraph) {
            if current.chars().count() + sentence.chars().count() > CHUNK_CHARS
                && !current.is_empty()
            {
                pieces.push(std::mem::take(&mut current));
            }
            if !current.is_empty() {
                current.push(' ');
            }
            // A sentence longer than a chunk is cut.
            current.extend(sentence.chars().take(CHUNK_CHARS * 2));
        }
        if current.chars().count() >= CHUNK_CHARS / 2 {
            pieces.push(std::mem::take(&mut current));
        } else if !current.is_empty() {
            current.push('\n');
        }
    }
    if !current.trim().is_empty() {
        pieces.push(current);
    }
    pieces
        .into_iter()
        .map(|piece| piece.trim().to_owned())
        .filter(|piece| piece.chars().count() >= MIN_CHUNK_CHARS)
        .collect()
}

fn sentences(paragraph: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    for (at, c) in paragraph.char_indices() {
        if matches!(c, '.' | '!' | '?' | '\u{964}') {
            let end = at + c.len_utf8();
            let next = paragraph[end..].chars().next();
            if next.is_none_or(char::is_whitespace) {
                out.push(paragraph[start..end].trim());
                start = end;
            }
        }
    }
    if start < paragraph.len() {
        out.push(paragraph[start..].trim());
    }
    out.retain(|sentence| !sentence.is_empty());
    out
}

/// Indexes of the texts to keep: exact and near copies of an earlier text are dropped.
#[must_use]
pub fn unique(texts: &[&str]) -> Vec<usize> {
    let mut kept: Vec<HashSet<String>> = Vec::new();
    let mut out = Vec::new();
    for (index, text) in texts.iter().enumerate() {
        let set: HashSet<String> = words(text).into_iter().collect();
        if set.is_empty() {
            continue;
        }
        let copy = kept.iter().any(|other| {
            let shared = set.intersection(other).count();
            let all = set.union(other).count();
            #[allow(clippy::cast_precision_loss)]
            let similar = shared as f32 / all as f32;
            similar >= NEAR_DUPLICATE
        });
        if !copy {
            kept.push(set);
            out.push(index);
        }
    }
    out
}

/// Numbers in the text, each with the word that says what it counts: the
/// word after it, such as "taka" in "122 taka", or else the word before it.
#[must_use]
pub fn numbers(text: &str) -> Vec<(String, String)> {
    let text = ascii_digits(text).to_lowercase();
    let tokens: Vec<&str> = text
        .split(|c: char| !(is_word_char(c) || c == '.' || c == ','))
        .map(|token| token.trim_matches(|c| c == '.' || c == ','))
        .filter(|token| !token.is_empty())
        .collect();
    let mut out = Vec::new();
    let mut previous = "";
    for (at, token) in tokens.iter().enumerate() {
        let Some(number) = as_number(token) else {
            if !STOP_WORDS.contains(token) {
                previous = token;
            }
            continue;
        };
        let next = tokens
            .get(at + 1)
            .filter(|next| !STOP_WORDS.contains(*next) && as_number(next).is_none());
        out.push(((*next.unwrap_or(&previous)).to_owned(), number));
    }
    out
}

fn as_number(token: &str) -> Option<String> {
    let number: String = token.chars().filter(|c| *c != ',').collect();
    let ok = number.chars().any(|c| c.is_ascii_digit())
        && number.chars().all(|c| c.is_ascii_digit() || c == '.')
        && number.matches('.').count() <= 1;
    if !ok {
        return None;
    }
    Some(if number.contains('.') {
        number
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    } else {
        number
    })
}

#[must_use]
pub fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let mut short: String = text.chars().take(max).collect();
    short.push('…');
    short
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_work_for_both_languages() {
        assert_eq!(words("What is the Dollar rate?"), ["dollar", "rate"]);
        assert_eq!(
            words("আজ ডলারের দাম কত? ১২০ টাকা।"),
            ["আজ", "ডলারের", "দাম", "120", "টাকা"]
        );
    }

    #[test]
    fn chunks_end_at_sentences_and_skip_crumbs() {
        let long = "This sentence is about forty letters long. ".repeat(40);
        let pieces = chunks(&format!("Menu\n{long}"));
        assert!(pieces.len() >= 2);
        assert!(
            pieces
                .iter()
                .all(|piece| piece.chars().count() <= CHUNK_CHARS + 50)
        );
        assert!(pieces[0].starts_with("Menu"));
        assert!(chunks("Home\nAbout").is_empty());
    }

    #[test]
    fn days_in_the_coming_weeks_are_found() {
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 6).unwrap();
        for text in [
            "Next up, the 3rd ODI on Dec 07 2026, Mon - 05:00 PM",
            "Sun, 13 Dec · 1st T20I",
            "starts on 2nd January",
            "kick-off 2026-12-20",
        ] {
            assert!(mentions_soon(text, today), "{text}");
        }
        for text in [
            "Sun, 19 Jul '26 · 3rd T20I",
            "played on Dec 1",
            "May I have 5 apples",
            "2026-11-30",
        ] {
            assert!(!mentions_soon(text, today), "{text}");
        }
        assert!(mentions_recent("SA won by 123 runs on Dec 4", today));
        assert!(mentions_recent("played 28 November", today));
        assert!(!mentions_recent("Dec 7 · 3rd ODI", today));
    }

    #[test]
    fn plurals_match_their_singular() {
        assert_eq!(
            words("Highest scores, matches and centuries"),
            ["highest", "score", "match", "century"]
        );
        assert_eq!(
            words("class status bus news"),
            ["class", "status", "bus", "new"]
        );
        assert_eq!(words("ডলারের দাম"), ["ডলারের", "দাম"]);
    }

    #[test]
    fn copies_are_removed() {
        let texts = [
            "The dollar costs 122 taka today in Dhaka banks",
            "Weather is sunny",
            "the dollar costs 122 taka today in dhaka banks!",
        ];
        assert_eq!(unique(&texts), [0, 1]);
    }

    #[test]
    fn numbers_keep_their_unit() {
        assert_eq!(
            numbers("Dollar rate 1,22.50 taka; ডলার ১২০"),
            [
                ("taka".to_owned(), "122.5".to_owned()),
                ("ডলার".to_owned(), "120".to_owned())
            ]
        );
    }
}
