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

/// Lowercase words without common filler words.
#[must_use]
pub fn words(text: &str) -> Vec<String> {
    ascii_digits(text)
        .to_lowercase()
        .split(|c: char| !is_word_char(c))
        // Bangla marks such as "।" are inside the Bangla block but end a sentence.
        .flat_map(|word| word.split(['\u{964}', '\u{965}']))
        .filter(|word| !word.is_empty() && !STOP_WORDS.contains(word))
        .map(str::to_owned)
        .collect()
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
