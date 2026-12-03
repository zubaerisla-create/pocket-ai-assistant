//! Today's headlines from fixed public feeds. No key and no account.

use std::{
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use chrono::DateTime;
use futures_util::{StreamExt, future::join_all};

const FEEDS: [(&str, &str); 5] = [
    ("BBC Bangla", "https://feeds.bbci.co.uk/bengali/rss.xml"),
    ("Prothom Alo English", "https://en.prothomalo.com/feed/"),
    (
        "The Daily Star",
        "https://www.thedailystar.net/frontpage/rss.xml",
    ),
    ("BBC World", "https://feeds.bbci.co.uk/news/world/rss.xml"),
    (
        "BBC Technology",
        "https://feeds.bbci.co.uk/news/technology/rss.xml",
    ),
];
const FEED_TIMEOUT: Duration = Duration::from_secs(6);
const KEEP: Duration = Duration::from_secs(600);
const MAX_FEED_BYTES: usize = 1024 * 1024;
const ITEMS_PER_FEED: usize = 8;
const TITLE_CHARS: usize = 160;
const SUMMARY_CHARS: usize = 220;

type Cache = Mutex<Option<(Instant, Arc<str>)>>;

#[derive(Clone)]
pub struct News {
    client: reqwest::Client,
    cache: Arc<Cache>,
    feeds: Arc<[(String, String)]>,
}

impl News {
    #[must_use]
    pub fn new() -> Self {
        Self::with_feeds(
            FEEDS
                .map(|(name, url)| (name.to_owned(), url.to_owned()))
                .to_vec(),
        )
    }

    #[must_use]
    pub fn with_feeds(feeds: Vec<(String, String)>) -> Self {
        Self {
            client: reqwest::Client::builder()
                .timeout(FEED_TIMEOUT)
                .redirect(reqwest::redirect::Policy::limited(2))
                .user_agent("news-reader/1.0")
                .build()
                .unwrap_or_default(),
            cache: Arc::default(),
            feeds: feeds.into(),
        }
    }

    /// Headlines as text for the AI. None when no feed could be read.
    pub async fn headlines(&self) -> Option<Arc<str>> {
        if let Some(text) = self.cached() {
            return Some(text);
        }
        let found = join_all(self.feeds.iter().map(|(name, url)| self.read(name, url))).await;
        let text: String = found.into_iter().flatten().collect();
        if text.is_empty() {
            return None;
        }
        let text: Arc<str> = text.into();
        *self.cache.lock().unwrap_or_else(PoisonError::into_inner) =
            Some((Instant::now(), text.clone()));
        Some(text)
    }

    fn cached(&self) -> Option<Arc<str>> {
        let cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        cache
            .as_ref()
            .filter(|(time, _)| time.elapsed() < KEEP)
            .map(|(_, text)| text.clone())
    }

    async fn read(&self, name: &str, url: &str) -> Option<String> {
        match self.download(url).await {
            Ok(bytes) => parse(name, &bytes),
            Err(reason) => {
                tracing::warn!(feed = name, reason, "news feed could not be read");
                None
            }
        }
    }

    async fn download(&self, url: &str) -> Result<Vec<u8>, &'static str> {
        let response = self.client.get(url).send().await.map_err(|_| "no reply")?;
        if !response.status().is_success() {
            return Err("error status");
        }
        let mut bytes = Vec::new();
        let mut stream = response.bytes_stream();
        while let Some(chunk) = stream.next().await {
            bytes.extend_from_slice(&chunk.map_err(|_| "cut off")?);
            if bytes.len() > MAX_FEED_BYTES {
                return Err("too large");
            }
        }
        Ok(bytes)
    }
}

impl Default for News {
    fn default() -> Self {
        Self::new()
    }
}

fn parse(name: &str, bytes: &[u8]) -> Option<String> {
    let mut feed = feed_rs::parser::parse(bytes).ok()?;
    feed.entries.sort_by_key(|entry| {
        let time = entry.published.as_ref().or(entry.updated.as_ref());
        std::cmp::Reverse(time.map(|time| time.timestamp()))
    });
    let items: String = feed
        .entries
        .iter()
        .filter_map(|entry| {
            let title = clean(&entry.title.as_ref()?.content, TITLE_CHARS);
            let link = &entry.links.first()?.href;
            if !link.starts_with("https://") || link.contains(char::is_whitespace) {
                return None;
            }
            let time = entry
                .published
                .as_ref()
                .or(entry.updated.as_ref())
                .and_then(|time| DateTime::from_timestamp(time.timestamp().as_second(), 0))
                .map_or_else(String::new, |time| {
                    time.format("%Y-%m-%d %H:%M UTC").to_string()
                });
            let summary = entry
                .summary
                .as_ref()
                .map_or_else(String::new, |text| clean(&text.content, SUMMARY_CHARS));
            Some(format!("- {title} | {time} | {summary} | {link}\n"))
        })
        .take(ITEMS_PER_FEED)
        .collect();
    (!items.is_empty()).then(|| format!("{name}:\n{items}"))
}

/// Removes HTML tags and extra spaces.
fn clean(text: &str, max: usize) -> String {
    let mut plain = String::new();
    let mut in_tag = false;
    for letter in text.chars() {
        match letter {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                plain.push(' ');
            }
            _ if !in_tag => plain.push(letter),
            _ => {}
        }
    }
    let plain = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    plain.chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEED: &str = r#"<rss version="2.0"><channel><title>t</title>
        <item><title>Old</title><link>https://a.co/1</link><pubDate>Tue, 01 Dec 2026 08:00:00 GMT</pubDate></item>
        <item><title>নতুন খবর</title><link>https://a.co/2</link><description>&lt;p&gt;Hello &lt;b&gt;you&lt;/b&gt;&lt;/p&gt;</description><pubDate>Thu, 03 Dec 2026 08:00:00 GMT</pubDate></item>
        <item><title>Bad link</title><link>javascript:alert(1)</link></item>
        </channel></rss>"#;

    #[test]
    fn newest_comes_first_without_html_or_bad_links() {
        let text = parse("Test", FEED.as_bytes()).unwrap();
        assert_eq!(
            text,
            "Test:\n- নতুন খবর | 2026-12-03 08:00 UTC | Hello you | https://a.co/2\n\
             - Old | 2026-12-01 08:00 UTC |  | https://a.co/1\n"
        );
        assert!(parse("Test", b"<html>no").is_none());
    }

    #[tokio::test]
    async fn broken_feeds_are_survived() {
        let news = News::with_feeds(vec![("Down".into(), "https://127.0.0.1:1/".into())]);
        assert!(news.headlines().await.is_none());
    }
}
