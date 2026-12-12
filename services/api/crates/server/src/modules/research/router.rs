//! Decides, without calling the AI, what a question needs: fast enough for every message.

use chrono::{Datelike, Utc};

use super::text::words;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    Bangla,
    /// Bangla written in English letters, such as "ajke dollar er dam koto".
    Banglish,
    English,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Intent {
    /// Greetings, writing, code, translation: the AI alone is enough.
    Chat,
    /// About the person or their own files.
    Personal,
    /// News, prices, weather, results: changes over time.
    Current,
    /// A question about the world.
    Facts,
    /// "Who are you?": answered by us, so a small model cannot claim to be another company's AI.
    Identity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plan {
    pub language: Language,
    pub intent: Intent,
    pub needs_fresh: bool,
    pub use_web: bool,
}

impl Plan {
    #[must_use]
    pub fn language_rule(self) -> &'static str {
        match self.language {
            Language::Bangla => "Answer in Bangla, in Bangla letters.",
            Language::Banglish => {
                "The person writes Bangla in English letters. Answer the same way, in Bangla \
                 written with English letters. Read their words as Bangla: kobe means when, \
                 koto means how much, kothay means where, ki means what, keno means why."
            }
            Language::English => "Answer in English.",
        }
    }

    /// For an answer read aloud: a Bangla voice needs Bangla letters, so
    /// Banglish is answered in Bangla letters too.
    #[must_use]
    pub fn spoken_language_rule(self) -> &'static str {
        match self.language {
            Language::Banglish => {
                "The person speaks Bangla. Answer in Bangla, in Bangla letters, because a Bangla \
                 voice reads your answer aloud. Read their words as Bangla: kobe means when, \
                 koto means how much, kothay means where, ki means what, keno means why."
            }
            _ => self.language_rule(),
        }
    }

    #[must_use]
    pub fn describe(self) -> String {
        let language = match self.language {
            Language::Bangla => "Bangla",
            Language::Banglish => "Banglish",
            Language::English => "English",
        };
        let intent = match self.intent {
            Intent::Chat => "conversation",
            Intent::Personal => "about you",
            Intent::Current => "current events",
            Intent::Facts => "facts",
            Intent::Identity => "about me",
        };
        let source = if self.use_web {
            "will search the internet"
        } else {
            "will answer from what it knows"
        };
        format!("{language} · {intent} · {source}")
    }
}

const BANGLISH: &[&str] = &[
    "ami", "tumi", "apni", "amar", "tomar", "apnar", "ki", "keno", "kivabe", "kemne", "koto",
    "kothay", "kobe", "kemon", "ache", "achen", "hobe", "korbo", "koro", "korte", "korun", "kore",
    "lagbe", "dao", "den", "bolo", "bolen", "eta", "ota", "seta", "jonno", "theke", "ajke", "aj",
    "ekhon", "dam", "daam", "khobor", "bhai", "valo", "er", "porer", "khela", "khelbe", "agami",
    "kalke", "ajker", "kar", "sathe", "shathe", "kothai", "koyta", "kon", "jitse", "harse", "naki",
    "kintu", "onek", "bhalo", "chai", "jante",
];

/// Bangla question words that are not English words.
const BANGLISH_QUESTIONS: &[&str] = &[
    "kobe", "koto", "kothay", "kothai", "kivabe", "kemne", "keno", "koyta", "kemon", "ki",
];

/// Questions about the assistant itself.
const IDENTITY: &[&str] = &[
    "who are you",
    "what are you",
    "what is your name",
    "whats your name",
    "your name",
    "who made you",
    "who created you",
    "who built you",
    "who developed you",
    "who trained you",
    "which model are you",
    "what model are you",
    "which ai are you",
    "are you chatgpt",
    "are you qwen",
    "are you gemini",
    "are you gpt",
    "introduce yourself",
    "tumi ke",
    "apni ke",
    "tui ke",
    "tomar nam",
    "apnar nam",
    "tomake ke",
    "apnake ke",
    "tumi ki ai",
    "tumi ki qwen",
    "tumi ki chatgpt",
    "tumi ki gemini",
    "tumi ki gpt",
    "apni ki qwen",
    "apni ki chatgpt",
    "tomake ke banaise",
    "tomake ke banaiche",
    "tomake ke baniyeche",
    "তুমি কি qwen",
    "তুমি কি chatgpt",
    "tumi kon ai",
    "tumi kon model",
    "তুমি কে",
    "আপনি কে",
    "তুই কে",
    "তোমার নাম",
    "আপনার নাম",
    "তোমাকে কে",
    "আপনাকে কে",
    "তুমি কোন",
    "আপনি কোন",
];

const FRESH: &[&str] = &[
    "today",
    "tonight",
    "now",
    "current",
    "currently",
    "latest",
    "recent",
    "recently",
    "news",
    "price",
    "prices",
    "rate",
    "rates",
    "score",
    "weather",
    "yesterday",
    "tomorrow",
    "stock",
    "election",
    "trending",
    "this week",
    "this month",
    "আজ",
    "আজকে",
    "এখন",
    "বর্তমান",
    "সর্বশেষ",
    "সাম্প্রতিক",
    "খবর",
    "দাম",
    "রেট",
    "আবহাওয়া",
    "স্কোর",
    "গতকাল",
    "আগামীকাল",
    "চলতি",
    "লাইভ",
    "নির্বাচন",
    "ফলাফল",
    "ajke",
    "aj",
    "ekhon",
    "khobor",
    "dam",
    "daam",
    "kalke",
    "rate koto",
    // Sports and events: what comes next changes every day.
    "next match",
    "next game",
    "next series",
    "next tour",
    "next fixture",
    "next election",
    "next holiday",
    "next release",
    "next event",
    "upcoming",
    "schedule",
    "fixture",
    "fixtures",
    "match",
    "matches",
    "live",
    "result",
    "results",
    "tournament",
    "ranking",
    "rankings",
    "points table",
    "squad",
    "release date",
    "porer",
    "agami",
    "agamikal",
    "khela",
    "khelbe",
    "jitse",
    "jitlo",
    "harse",
    "harlo",
    "ম্যাচ",
    "খেলা",
    "খেলবে",
    "পরের",
    "আগামী",
    "সূচি",
    "সময়সূচি",
    "জিতেছে",
    "হেরেছে",
    "জয়",
];

const PERSONAL: &[&str] = &[
    "my",
    "mine",
    "remember",
    "আমার",
    "আমাকে",
    "মনে রাখ",
    "amar",
    "amake",
    "mone rakh",
];

const CHAT: &[&str] = &[
    "hi",
    "hello",
    "hey",
    "thanks",
    "thank you",
    "good morning",
    "good night",
    "write",
    "poem",
    "story",
    "translate",
    "code",
    "function",
    "debug",
    "fix this",
    "explain this code",
    "summarize this",
    "rewrite",
    "email",
    "joke",
    "হাই",
    "হ্যালো",
    "ধন্যবাদ",
    "লেখো",
    "কবিতা",
    "গল্প",
    "অনুবাদ",
    "কোড",
    "salam",
    "assalamualaikum",
    "আসসালামু",
    "kemon acho",
    "kemon achen",
    "likho",
];

const QUESTION: &[&str] = &[
    "what",
    "who",
    "when",
    "where",
    "which",
    "how many",
    "how much",
    "is it true",
    "?",
    "কী",
    "কি",
    "কে",
    "কখন",
    "কোথায়",
    "কোন",
    "কত",
    "ki",
    "ke",
    "kobe",
    "kothay",
    "kon",
    "koto",
];

/// Asking for stories rather than one fact: answered from dated headlines.
const NEWS: &[&str] = &[
    "news",
    "headline",
    "headlines",
    "update",
    "updates",
    "happening",
    "happened",
    "developments",
    "breaking",
    "khobor",
    "khabar",
    "songbad",
    "shongbad",
    "ghotona",
    "খবর",
    "সংবাদ",
    "শিরোনাম",
    "আপডেট",
    "ঘটনা",
    "নিউজ",
];

/// Words that ask for news but name no topic, left out of the search.
const FILLER: &[&str] = &[
    "a",
    "an",
    "the",
    "hey",
    "hello",
    "idea",
    "have",
    "has",
    "had",
    "as",
    "want",
    "wanna",
    "both",
    "also",
    "just",
    "need",
    "really",
    "ok",
    "okay",
    "bro",
    "vai",
    "bhai",
    "will",
    "happen",
    "held",
    "going",
    "with",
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
    "about",
    "any",
    "some",
    "me",
    "us",
    "i",
    "you",
    "can",
    "could",
    "would",
    "please",
    "plz",
    "pls",
    "tell",
    "give",
    "show",
    "find",
    "search",
    "get",
    "share",
    "know",
    "what",
    "whats",
    "which",
    "who",
    "how",
    "why",
    "when",
    "where",
    "there",
    "do",
    "does",
    "did",
    "latest",
    "recent",
    "recently",
    "new",
    "newest",
    "today",
    "todays",
    "tonight",
    "now",
    "current",
    "currently",
    "this",
    "week",
    "month",
    "year",
    "yesterday",
    "top",
    "big",
    "biggest",
    "main",
    "important",
    "major",
    "news",
    "headline",
    "headlines",
    "update",
    "updates",
    "happening",
    "happened",
    "developments",
    "breaking",
    "world",
    "information",
    "info",
    "ajke",
    "aj",
    "ajker",
    "ekhon",
    "kalke",
    "gotokal",
    "sorboshesh",
    "notun",
    "khobor",
    "khabar",
    "songbad",
    "shongbad",
    "ghotona",
    "ki",
    "kii",
    "ke",
    "koto",
    "কত",
    "keno",
    "kivabe",
    "kemon",
    "ache",
    "achhe",
    "acche",
    "hoise",
    "hoyeche",
    "holo",
    "hocche",
    "dao",
    "den",
    "bolo",
    "bolen",
    "janao",
    "janan",
    "amake",
    "amader",
    "er",
    "r",
    "re",
    "ta",
    "ti",
    "gula",
    "gulo",
    "kono",
    "kichu",
    "ekta",
    "niye",
    "somporke",
    "bishoye",
    "update",
    "apdet",
    "আজ",
    "আজকে",
    "আজকের",
    "এখন",
    "গতকাল",
    "সর্বশেষ",
    "সাম্প্রতিক",
    "নতুন",
    "খবর",
    "সংবাদ",
    "শিরোনাম",
    "আপডেট",
    "ঘটনা",
    "নিউজ",
    "কী",
    "কি",
    "কে",
    "কেন",
    "কেমন",
    "আছে",
    "হয়েছে",
    "হলো",
    "দাও",
    "দিন",
    "বলো",
    "বলুন",
    "জানাও",
    "জানান",
    "আমাকে",
    "কোনো",
    "কিছু",
    "নিয়ে",
    "সম্পর্কে",
    "বিষয়ে",
    "এর",
    "র",
    "টা",
    "টি",
    "গুলো",
    "প্রধান",
    "বড়",
];

/// Asking what comes next: answered from schedules, not from headlines.
const UPCOMING: &[&str] = &[
    "next",
    "upcoming",
    "when",
    "schedule",
    "fixture",
    "fixtures",
    "kobe",
    "kokhon",
    "porer",
    "agami",
    "কবে",
    "কখন",
    "পরের",
    "আগামী",
    "সূচি",
];

/// Asking for a number, such as a record, a price or a count.
const NUMBERS: &[&str] = &[
    "highest",
    "lowest",
    "most",
    "least",
    "best",
    "record",
    "records",
    "score",
    "scores",
    "how many",
    "how much",
    "price",
    "rate",
    "population",
    "total",
    "koto",
    "koyta",
    "কত",
    "কতজন",
    "সর্বোচ্চ",
    "সর্বনিম্ন",
];

/// True when the answer is a number, so pieces with numbers matter most.
#[must_use]
pub fn wants_numbers(question: &str) -> bool {
    has(&question.to_lowercase(), NUMBERS)
}

/// Asking about what already happened, such as the last match or a result.
const LOOKING_BACK: &[&str] = &[
    "previous",
    "last",
    "result",
    "results",
    "won",
    "lost",
    "score",
    "scorecard",
    "ager",
    "sesh",
    "gotokal",
    "jitse",
    "harse",
    "আগের",
    "শেষ",
    "ফলাফল",
    "গতকাল",
    "জিতেছে",
    "হেরেছে",
];

/// True when the question asks about something already over, such as "what
/// was the last match?". "When is the next match?" looks ahead instead.
#[must_use]
pub fn looks_back(question: &str) -> bool {
    let lower = question.to_lowercase();
    let ahead = has(
        &lower,
        &["next", "upcoming", "porer", "agami", "পরের", "আগামী"],
    );
    has(&lower, LOOKING_BACK) && !ahead
}

/// Another way to search when the first found nothing dated for a question
/// about what comes next or what just happened. None for other questions.
#[must_use]
pub fn second_search(question: &str, plan: Plan) -> Option<String> {
    let lower = question.to_lowercase();
    let back = looks_back(question);
    if !plan.needs_fresh || !(back || has(&lower, UPCOMING)) {
        return None;
    }
    let words: Vec<String> = topic(question)
        .split_whitespace()
        .filter(|word| !NOT_TOPIC.contains(&word.to_lowercase().as_str()))
        .map(str::to_owned)
        .collect();
    if words.is_empty() {
        return None;
    }
    let ending = if back {
        "results scorecard"
    } else {
        "schedule fixtures"
    };
    Some(format!("{} {ending}", words.join(" ")))
}

/// For a question asking for a record or an amount ("highest scores of ipl"),
/// another search when the pages read hold none: "<topic> records".
#[must_use]
pub fn numbers_search(question: &str, plan: Plan) -> Option<String> {
    if plan.needs_fresh || !wants_numbers(question) {
        return None;
    }
    let topic = topic(question);
    (topic.split_whitespace().count() >= 2).then(|| format!("{topic} records"))
}

/// The words of a question that ask for a number, such as "highest" and "score".
#[must_use]
pub fn number_words(question: &str) -> Vec<String> {
    words(question)
        .into_iter()
        .filter(|word| NUMBERS.iter().any(|asked| words(asked).contains(word)))
        .collect()
}

/// True when the person asks for news stories, and not for what comes next:
/// "when will the next match happen?" is not news.
#[must_use]
pub fn wants_news(question: &str) -> bool {
    let lower = question.to_lowercase();
    has(&lower, NEWS) && !has(&lower, UPCOMING)
}

/// The words of the question that name what it is about, for a news search.
/// Empty for "what is the news today?".
#[must_use]
pub fn topic(question: &str) -> String {
    expand(question)
        .replace(['\'', '\u{2019}'], "")
        .split(|c: char| c.is_whitespace() || (c.is_ascii_punctuation() && c != '-' && c != '.'))
        .map(|word| word.trim_matches(|c: char| c == '.' || c == '-' || c == '।' || c == '?'))
        .filter(|word| !word.is_empty())
        .filter(|word| {
            let lower = word.to_lowercase();
            // "আজকের" and "news" alike, and "2026" says nothing a dated search does not.
            !FILLER.contains(&lower.as_str()) && !lower.chars().all(|c| c.is_ascii_digit())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Short names people type, written out so a search finds them.
const SHORT_NAMES: &[(&str, &str)] = &[
    ("bd", "Bangladesh"),
    ("bdesh", "Bangladesh"),
    ("bpl", "Bangladesh Premier League"),
    ("bcb", "Bangladesh Cricket Board"),
    ("ipl", "Indian Premier League"),
];

/// Banglish words searched in English, where most schedules and scores are written.
const IN_ENGLISH: &[(&str, &str)] = &[
    ("porer", "next"),
    ("porerta", "next"),
    ("agami", "upcoming"),
    ("khela", "match"),
    ("khelbe", "match"),
    ("kobe", "when"),
    ("kokhon", "when"),
    ("kothay", "where"),
    ("ajker", "today"),
    ("ajke", "today"),
    ("kalker", "tomorrow"),
    ("dam", "price"),
    ("daam", "price"),
    ("jitse", "won"),
    ("jitlo", "won"),
    ("harse", "lost"),
    ("harlo", "lost"),
    ("sathe", "against"),
    ("abohawa", "weather"),
];

/// The question as typed, with short names such as "bd" written out, and
/// Banglish words in English.
#[must_use]
pub fn expand(question: &str) -> String {
    question
        .split_whitespace()
        .map(|word| {
            let bare = word.trim_matches(|c: char| c.is_ascii_punctuation());
            let lower = bare.to_lowercase();
            SHORT_NAMES
                .iter()
                .chain(IN_ENGLISH)
                .find(|(short, _)| *short == lower)
                .map_or_else(|| word.to_owned(), |(_, long)| word.replacen(bare, long, 1))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Words that point back at the conversation, as in "who won it?".
const POINTING: &[&str] = &[
    "it",
    "that",
    "this",
    "those",
    "these",
    "they",
    "them",
    "their",
    "he",
    "she",
    "his",
    "her",
    "same",
    "oi",
    "ota",
    "eta",
    "seta",
    "tar",
    "tader",
    "oder",
    "ওই",
    "এটা",
    "সেটা",
    "তার",
];

/// Time words that belong to the earlier question, not to the topic.
const NOT_TOPIC: &[&str] = &[
    "next", "upcoming", "when", "schedule", "previous", "last", "first", "result", "results",
];

/// What to search for. A follow-up such as "what was the score?" names no
/// team, so the topic of the turns before is added, newest first: the words of
/// the earlier questions and the names in the last answer, such as
/// "score match South Africa Bangladesh 2nd ODI". `earlier`: (question,
/// answer) pairs, newest first.
#[must_use]
pub fn search_question(question: &str, earlier: &[(&str, &str)]) -> String {
    if earlier.is_empty() || !follow_up(question) {
        return question.to_owned();
    }
    // "it" and "that" are what the earlier topic replaces.
    let now = topic(question)
        .split_whitespace()
        .filter(|word| !POINTING.contains(&word.to_lowercase().as_str()))
        .collect::<Vec<_>>()
        .join(" ");
    let mut parts: Vec<String> = vec![if now.is_empty() {
        question.trim().to_owned()
    } else {
        now
    }];
    let known = |parts: &[String], word: &str| {
        parts
            .iter()
            .flat_map(|part| part.split_whitespace())
            .any(|old| old.eq_ignore_ascii_case(word))
    };
    // Earlier questions, until one names something of its own.
    for (earlier_question, _) in earlier.iter().take(MAX_TURNS_BACK) {
        for word in topic(earlier_question).split_whitespace() {
            let lower = word.to_lowercase();
            if !NOT_TOPIC.contains(&lower.as_str())
                && !POINTING.contains(&lower.as_str())
                && !known(&parts, word)
            {
                parts.push(word.to_owned());
            }
        }
        if !follow_up(earlier_question) {
            break;
        }
    }
    // The names the last answer gave, such as the teams.
    let mut added = 0;
    // The last answer's names help when the last question named nothing itself
    // ("what was the previous result?"), or when this one is all pointing
    // ("what was the score?", "who won it?"). After "highest scores of ipl", the
    // answer's "Chris Gayle" would narrow "and as a team?" to one player.
    let pointing =
        has(&question.to_lowercase(), POINTING) || topic(question).split_whitespace().count() <= 1;
    if !pointing && new_facet(question, earlier[0].0, earlier[0].1) {
        return parts.join(" ");
    }
    // "What was the score?" means the match just named, "2nd ODI" and all;
    // "and the previous match?" means another one, so its number is left out.
    let own_time = has(&question.to_lowercase(), WHICH_ONE);
    for name in names(earlier[0].1, !own_time) {
        if added < MAX_NAMES && !name.split_whitespace().any(|word| known(&parts, word)) {
            parts.push(name);
            added += 1;
        }
    }
    parts.join(" ")
}

const MAX_TURNS_BACK: usize = 3;
/// Words that pick a different one than the answer before named.
const WHICH_ONE: &[&str] = &[
    "next",
    "previous",
    "last",
    "upcoming",
    "first",
    "porer",
    "ager",
    "agami",
    "sesh",
    "পরের",
    "আগের",
    "আগামী",
    "শেষ",
];
const MAX_NAMES: usize = 3;
/// Capitalised words that are not names.
const NOT_NAMES: &[&str] = &[
    "the",
    "a",
    "an",
    "in",
    "on",
    "at",
    "it",
    "its",
    "this",
    "that",
    "there",
    "their",
    "they",
    "sources",
    "source",
    "based",
    "according",
    "however",
    "note",
    "yes",
    "no",
    "i",
    "we",
    "you",
    "am",
    "pm",
    "utc",
    "gmt",
    "ist",
    "today",
    "tomorrow",
    "yesterday",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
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
    "jan",
    "feb",
    "mar",
    "apr",
    "jun",
    "jul",
    "aug",
    "sep",
    "sept",
    "oct",
    "nov",
    "dec",
];

/// Names in the first sentence of an answer: runs of capitalised words, such
/// as "South Africa", with a number before them when `numbered`, as in "2nd
/// ODI". Short names such as "BD" are written out.
fn names(answer: &str, numbered: bool) -> Vec<String> {
    let first = answer
        .split(['.', '\n', '!', '?', '।'])
        .find(|part| !part.trim().is_empty())
        .unwrap_or("");
    let plain: String = first
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' {
                c
            } else {
                ' '
            }
        })
        .collect();
    let words: Vec<&str> = plain.split_whitespace().collect();
    let is_name = |word: &str| {
        word.chars().next().is_some_and(char::is_uppercase)
            && !NOT_NAMES.contains(&word.to_lowercase().as_str())
    };
    let ordinal = |word: &str| {
        let lower = word.to_lowercase();
        ["st", "nd", "rd", "th"].iter().any(|end| {
            lower.strip_suffix(end).is_some_and(|digits| {
                !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())
            })
        })
    };
    let mut found: Vec<String> = Vec::new();
    let mut at = 0;
    while at < words.len() && found.len() < MAX_NAMES * 2 {
        if !is_name(words[at]) {
            at += 1;
            continue;
        }
        let start = if numbered && at > 0 && ordinal(words[at - 1]) {
            at - 1
        } else {
            at
        };
        let mut end = at;
        while end < words.len() && is_name(words[end]) && end - at < 3 {
            end += 1;
        }
        let name = expand(&words[start..end].join(" "));
        if !found.contains(&name) {
            found.push(name);
        }
        at = end;
    }
    found
}

/// True when the question leans on the turn before: it points back, or names
/// nothing of its own (no name, no capital, few words).
fn follow_up(question: &str) -> bool {
    let lower = question.to_lowercase();
    if has(&lower, POINTING) {
        return true;
    }
    let topic = topic(question);
    let bangla = topic.chars().any(|c| ('\u{980}'..='\u{9ff}').contains(&c));
    let few = topic.split_whitespace().count() <= if bangla { 2 } else { 4 };
    !names_something(question) && few
}

/// True when the question brings a word that neither the last question nor its
/// answer used, such as "team" after "highest scores of ipl": it asks about
/// something new, so the names in that answer would lead the search astray.
/// Words such as "previous", "result" and "2nd" pick a different one of the
/// same thing and are not new.
fn new_facet(question: &str, earlier_question: &str, earlier_answer: &str) -> bool {
    let before: std::collections::HashSet<String> =
        words(&format!("{} {earlier_answer}", expand(earlier_question)))
            .into_iter()
            .collect();
    words(&topic(question)).iter().any(|word| {
        !before.contains(word)
            && !NOT_TOPIC.contains(&word.as_str())
            && !WHICH_ONE.contains(&word.as_str())
            && !LOOKING_BACK.contains(&word.as_str())
            && !word.chars().any(|c| c.is_ascii_digit())
    })
}

/// True when the question names something: a capitalised word or a short name
/// such as "bd" or "ipl".
fn names_something(question: &str) -> bool {
    expand(question) != question
        || topic(question)
            .split_whitespace()
            .any(|word| word.chars().next().is_some_and(char::is_uppercase))
}

/// English words match whole words; Bangla matches inside words too, as in "আজকের".
fn has(text: &str, patterns: &[&str]) -> bool {
    let words: Vec<&str> = text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    patterns.iter().any(|pattern| {
        if pattern
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == ' ')
        {
            let wanted: Vec<&str> = pattern.split(' ').collect();
            words
                .windows(wanted.len())
                .any(|run| run == wanted.as_slice())
        } else {
            text.contains(pattern)
        }
    })
}

#[must_use]
pub fn detect_language(text: &str) -> Language {
    let bangla = text
        .chars()
        .filter(|c| ('\u{980}'..='\u{9ff}').contains(c))
        .count();
    let latin = text.chars().filter(char::is_ascii_alphabetic).count();
    if bangla > 0 && bangla * 2 >= latin {
        return Language::Bangla;
    }
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphabetic())
        .filter(|word| !word.is_empty())
        .collect();
    let banglish = words.iter().filter(|word| BANGLISH.contains(word)).count();
    // "bangladesh vs india match kobe?": one Bangla question word is enough.
    let asks = words.iter().any(|word| BANGLISH_QUESTIONS.contains(word));
    if banglish >= 2 || (banglish == 1 && (words.len() <= 3 || asks)) {
        Language::Banglish
    } else {
        Language::English
    }
}

/// `web_wanted`: the person turned on internet search. `can_search`: a search server is set.
#[must_use]
pub fn plan(question: &str, web_wanted: bool, can_search: bool) -> Plan {
    let lower = question.to_lowercase();
    let language = detect_language(question);
    let this_year = Utc::now().year();
    let names_recent_year =
        (this_year - 1..=this_year + 1).any(|year| lower.contains(&year.to_string()));
    let needs_fresh = has(&lower, FRESH) || names_recent_year;
    let is_question = has(&lower, QUESTION);
    let short = lower.split_whitespace().count() <= 12;
    let intent = if short && has(&lower, IDENTITY) {
        Intent::Identity
    } else if needs_fresh {
        Intent::Current
    } else if has(&lower, PERSONAL) {
        Intent::Personal
    } else if has(&lower, CHAT) && !is_question {
        Intent::Chat
    } else if is_question || lower.split_whitespace().count() > 3 {
        Intent::Facts
    } else {
        Intent::Chat
    };
    let use_web = can_search
        && match intent {
            // A small local model knows little, so facts are looked up too.
            Intent::Current | Intent::Facts => true,
            Intent::Personal => web_wanted,
            Intent::Chat | Intent::Identity => false,
        };
    Plan {
        language,
        intent,
        needs_fresh,
        use_web,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_language() {
        assert_eq!(detect_language("আজকের খবর কী?"), Language::Bangla);
        assert_eq!(
            detect_language("ajke dollar er dam koto"),
            Language::Banglish
        );
        assert_eq!(
            detect_language("What is the capital of France?"),
            Language::English
        );
        assert_eq!(
            detect_language("Python e list sort kivabe korbo"),
            Language::Banglish
        );
        // One Bangla question word: "kobe" means "when", not the city.
        assert_eq!(
            detect_language("bangladesh vs india next match kobe?"),
            Language::Banglish
        );
        assert_eq!(
            detect_language("Who is the best player in the world?"),
            Language::English
        );
    }

    #[test]
    fn fresh_questions_go_to_the_internet() {
        let fresh = plan("ajke dollar er rate koto?", false, true);
        assert_eq!(fresh.intent, Intent::Current);
        assert!(fresh.needs_fresh && fresh.use_web);
        assert!(!plan("আজকের আবহাওয়া কেমন?", false, false).use_web);
        assert_eq!(plan("Hello!", true, true).intent, Intent::Chat);
        assert!(!plan("Hello!", true, true).use_web);
        let facts = plan("Who wrote the national anthem of Bangladesh?", false, true);
        assert_eq!(facts.intent, Intent::Facts);
        assert!(facts.use_web);
        assert!(!plan("Who wrote the national anthem of Bangladesh?", true, false).use_web);
        assert_eq!(
            plan("What is my sister's name?", false, true).intent,
            Intent::Personal
        );
    }

    #[test]
    fn news_questions_name_their_topic() {
        assert!(wants_news("latest AI news"));
        assert!(wants_news("ajke bangladesh er khobor ki?"));
        assert!(wants_news("আজকের খবর কী?"));
        assert!(!wants_news("ajke dollar er rate koto?"));
        assert!(!wants_news(
            "when the next bd cricket match will happened ?"
        ));
        assert_eq!(
            topic("when the next bd cricket match will happened ?"),
            "next Bangladesh cricket match"
        );
        assert_eq!(topic("Give me the latest AI news"), "AI");
        assert_eq!(topic("ajke bangladesh er khobor ki?"), "bangladesh");
        assert_eq!(topic("আজকের খবর কী?"), "");
        assert_eq!(topic("What's new with OpenAI in 2026?"), "OpenAI");
        assert_eq!(topic("Recent developments in AI"), "AI");
        assert_eq!(
            topic("when is the next match of bd cricket team?"),
            "next match Bangladesh cricket team"
        );
    }

    #[test]
    fn a_second_search_asks_another_way() {
        let again = |q: &str| second_search(q, plan(q, false, true));
        assert_eq!(
            again("next bd match?").as_deref(),
            Some("Bangladesh match schedule fixtures")
        );
        assert_eq!(
            again("what was the previous match of bd cricket").as_deref(),
            Some("match Bangladesh cricket results scorecard")
        );
        assert_eq!(again("ajke dollar er rate koto?"), None);
        assert_eq!(again("Who wrote the national anthem?"), None);
    }

    #[test]
    fn chatty_words_are_not_searched() {
        assert_eq!(
            topic("do you have any idea about the highest scores of ipl"),
            "highest scores Indian Premier League"
        );
        assert_eq!(
            topic("hey do you know about next bd cricket match"),
            "next Bangladesh cricket match"
        );
        assert!(wants_numbers("highest scores of ipl"));
        assert_eq!(
            number_words("the highest scores of ipl"),
            ["highest", "score"]
        );
        assert_eq!(
            numbers_search(
                "highest scores of ipl",
                plan("highest scores of ipl", false, true)
            ),
            Some("highest scores Indian Premier League records".to_owned())
        );
        assert!(!wants_numbers("who is the captain"));
        // "Both" and "as a team" lean on the question before.
        let earlier = [(
            "do you have any idea about the highest scores of ipl",
            "The highest IPL score is 287/3 by Sunrisers Hyderabad.",
        )];
        assert_eq!(
            search_question(
                "what was the individual and as a team , i want to know both",
                &earlier
            ),
            "individual team highest scores Indian Premier League"
        );
    }

    #[test]
    fn results_look_back() {
        assert!(looks_back("what was the previous match of bd cricket"));
        assert!(looks_back("result of the 2nd odi"));
        assert!(!looks_back("when is the next match?"));
        assert!(!looks_back("bd er porer khela kobe?"));
    }

    #[test]
    fn follow_ups_borrow_the_topic_before() {
        let first = (
            "when the next bd cricket match will happened ?",
            "The next BD cricket match will be on **December 7, 2026** at Newlands, in the 3rd \
             ODI against South Africa [1, 5].",
        );
        assert_eq!(
            search_question("what was the result of the 2nd odi", &[first]),
            "result 2nd odi Bangladesh cricket match Newlands South Africa"
        );
        assert_eq!(
            search_question("who won it?", &[first]),
            "won Bangladesh cricket match Newlands 3rd ODI South Africa"
        );
        // Two follow-ups in a row still reach the teams.
        let second = (
            "what was the previous match result",
            "In the previous match on December 4, 2026, South Africa defeated Bangladesh in \
             the 2nd ODI [5]. Sources disagree.",
        );
        assert_eq!(
            search_question("what was the score", &[second, first]),
            "score match Bangladesh cricket South Africa 2nd ODI"
        );
        // "Previous" picks another match: the number of the one before is left out.
        assert_eq!(
            search_question("what was the previous match result", &[first]),
            "previous match result Bangladesh cricket Newlands ODI South Africa"
        );
        // "next bd match?" names little; its answer's teams carry the search.
        let short = (
            "next bd match?",
            "The next Bangladesh match is the 3rd ODI against South Africa on 7 December.",
        );
        assert_eq!(
            search_question("what was the previous match result", &[short]),
            "previous match result Bangladesh ODI South Africa"
        );
        // Names its own topic: searched as asked.
        let own = "what was the previous match of bd cricket";
        assert_eq!(search_question(own, &[first]), own);
        assert_eq!(
            search_question("What is the capital of France?", &[first]),
            "What is the capital of France?"
        );
        assert_eq!(search_question("result 2nd odi", &[]), "result 2nd odi");
    }

    #[test]
    fn schedules_and_results_are_fresh() {
        assert_eq!(
            detect_language("bd er porer khela kobe?"),
            Language::Banglish
        );
        for question in [
            "when is the next game of bd cricket match",
            "Bangladesh cricket schedule",
            "bd er porer khela kobe?",
            "বাংলাদেশের পরের ম্যাচ কবে?",
            "BPL live score",
        ] {
            let found = plan(question, false, true);
            assert!(found.needs_fresh, "{question}");
            assert!(found.use_web, "{question}");
        }
        assert_eq!(expand("bd vs ind, bd!"), "Bangladesh vs ind, Bangladesh!");
        assert_eq!(
            expand("bd er porer khela kobe?"),
            "Bangladesh er next match when?"
        );
        assert_eq!(topic("bd er porer khela kobe?"), "Bangladesh next match");
    }

    #[test]
    fn questions_about_the_assistant_are_ours() {
        for question in [
            "Who are you?",
            "tumi ke?",
            "তুমি কে?",
            "tumi ki qwen?",
            "Are you Qwen?",
            "tomar nam ki",
        ] {
            let found = plan(question, true, true);
            assert_eq!(found.intent, Intent::Identity, "{question}");
            assert!(!found.use_web);
        }
        assert_ne!(
            plan(
                "Who are you going to vote for in the long election next year?",
                false,
                true
            )
            .intent,
            Intent::Identity
        );
    }
}
