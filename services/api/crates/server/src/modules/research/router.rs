//! Decides, without calling the AI, what a question needs: fast enough for every message.

use chrono::{Datelike, Utc};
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
                 written with English letters."
            }
            Language::English => "Answer in English.",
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
    "ekhon", "dam", "daam", "khobor", "bhai", "valo",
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

/// True when the person asks for news stories.
#[must_use]
pub fn wants_news(question: &str) -> bool {
    has(&question.to_lowercase(), NEWS)
}

/// The words of the question that name what it is about, for a news search.
/// Empty for "what is the news today?".
#[must_use]
pub fn topic(question: &str) -> String {
    question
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
    if banglish >= 2 || (banglish == 1 && words.len() <= 3) {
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
        assert_eq!(topic("Give me the latest AI news"), "AI");
        assert_eq!(topic("ajke bangladesh er khobor ki?"), "bangladesh");
        assert_eq!(topic("আজকের খবর কী?"), "");
        assert_eq!(topic("What's new with OpenAI in 2026?"), "OpenAI");
        assert_eq!(topic("Recent developments in AI"), "AI");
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
