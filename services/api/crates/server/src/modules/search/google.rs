//! Dated headlines on any topic from Google News. No key and no account.

use std::time::Duration;

use chrono::{DateTime, NaiveDate};
use futures_util::StreamExt;

const TIMEOUT: Duration = Duration::from_secs(5);
const MAX_REPLY_BYTES: usize = 2 * 1024 * 1024;
const MAX_HEADLINES: usize = 12;
const TITLE_CHARS: usize = 200;
const MAX_LINK_BYTES: usize = 600;

/// One news story.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Headline {
    pub title: String,
    /// Such as "BBC" or "প্রথম আলো".
    pub publisher: String,
    /// The publisher's own site, such as "bbc.com", or empty.
    pub site: String,
    pub url: String,
    pub published: Option<NaiveDate>,
    /// Such as "2026-12-05 07:45 UTC", or empty.
    pub when: String,
}

#[derive(Clone)]
pub struct GoogleNews {
    client: reqwest::Client,
    base: String,
}

impl Default for GoogleNews {
    fn default() -> Self {
        Self::new("https://news.google.com")
    }
}

impl GoogleNews {
    #[must_use]
    pub fn new(base: &str) -> Self {
        Self {
            client: reqwest::Client::builder()
                .timeout(TIMEOUT)
                .redirect(reqwest::redirect::Policy::limited(3))
                .user_agent("Mozilla/5.0 (compatible; news-reader/1.0)")
                .build()
                .unwrap_or_default(),
            base: base.trim_end_matches('/').to_owned(),
        }
    }

    /// The newest stories about `topic`, or the top stories when it is empty.
    /// Empty when nothing could be read.
    pub async fn headlines(&self, topic: &str, bangla: bool, days: u32) -> Vec<Headline> {
        let locale: &[(&str, &str)] = if bangla {
            &[("hl", "bn"), ("gl", "BD"), ("ceid", "BD:bn")]
        } else {
            &[("hl", "en-US"), ("gl", "US"), ("ceid", "US:en")]
        };
        let topic: String = topic.split_whitespace().collect::<Vec<_>>().join(" ");
        let request = if topic.is_empty() {
            self.client.get(format!("{}/rss", self.base)).query(locale)
        } else {
            let query = format!(
                "{} when:{days}d",
                topic.chars().take(150).collect::<String>()
            );
            self.client
                .get(format!("{}/rss/search", self.base))
                .query(&[("q", query.as_str())])
                .query(locale)
        };
        match download(request).await {
            Ok(bytes) => parse(&bytes),
            Err(reason) => {
                tracing::warn!(reason, "google news could not be read");
                Vec::new()
            }
        }
    }
}

async fn download(request: reqwest::RequestBuilder) -> Result<Vec<u8>, &'static str> {
    let response = request.send().await.map_err(|_| "no reply")?;
    if !response.status().is_success() {
        return Err("error status");
    }
    let mut bytes = Vec::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        bytes.extend_from_slice(&chunk.map_err(|_| "cut off")?);
        if bytes.len() > MAX_REPLY_BYTES {
            return Err("too large");
        }
    }
    Ok(bytes)
}

fn parse(bytes: &[u8]) -> Vec<Headline> {
    let Ok(feed) = feed_rs::parser::parse(bytes) else {
        return Vec::new();
    };
    // Each item names its publisher's site in <source url="...">, which the
    // feed parser drops. Used only when there is one per item.
    let sites = source_sites(&String::from_utf8_lossy(bytes));
    let sites = (sites.len() == feed.entries.len()).then_some(sites);
    let mut found: Vec<Headline> = feed
        .entries
        .iter()
        .enumerate()
        .filter_map(|(at, entry)| {
            let full = clean(&entry.title.as_ref()?.content);
            let url = entry.links.first()?.href.clone();
            if !url.starts_with("https://")
                || url.len() > MAX_LINK_BYTES
                || url.contains(|c: char| c.is_whitespace() || c == '<' || c == '>')
            {
                return None;
            }
            // Titles end with " - Publisher".
            let (title, publisher) = match full.rsplit_once(" - ") {
                Some((title, publisher)) if !title.is_empty() => {
                    (title.to_owned(), publisher.to_owned())
                }
                _ => (full.clone(), String::new()),
            };
            let time = entry
                .published
                .as_ref()
                .or(entry.updated.as_ref())
                .and_then(|time| DateTime::from_timestamp(time.timestamp().as_second(), 0));
            Some(Headline {
                title: title.chars().take(TITLE_CHARS).collect(),
                publisher,
                site: sites
                    .as_ref()
                    .and_then(|sites| sites.get(at).cloned())
                    .unwrap_or_default(),
                url,
                published: time.map(|time| time.date_naive()),
                when: time.map_or_else(String::new, |time| {
                    time.format("%Y-%m-%d %H:%M UTC").to_string()
                }),
            })
        })
        .collect();
    // Newest first; stories without a date last.
    found.sort_by(|a, b| b.when.cmp(&a.when));
    let mut seen: Vec<String> = Vec::new();
    found.retain(|headline| {
        let key: String = headline
            .title
            .to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric())
            .take(40)
            .collect();
        let new = !seen.contains(&key);
        seen.push(key);
        new
    });
    found.truncate(MAX_HEADLINES);
    found
}

/// The host of each `<source url="...">`, in order.
fn source_sites(xml: &str) -> Vec<String> {
    xml.split("<source url=\"")
        .skip(1)
        .map(|rest| {
            let link = rest.split('"').next().unwrap_or("");
            url::Url::parse(link)
                .ok()
                .and_then(|url| {
                    url.host_str()
                        .map(|host| host.trim_start_matches("www.").to_owned())
                })
                .unwrap_or_default()
        })
        .collect()
}

/// One line, without the marks that could close our own tag.
fn clean(text: &str) -> String {
    let plain = text.replace(['<', '>', '\0'], " ");
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use wiremock::{
        Mock, MockServer, ResponseTemplate,
        matchers::{path, query_param},
    };

    use super::*;

    const FEED: &str = r#"<?xml version="1.0"?><rss version="2.0"><channel><title>t</title>
        <item><title>Old story - Daily Star</title><link>https://news.google.com/a/1</link>
          <pubDate>Thu, 03 Dec 2026 08:00:00 GMT</pubDate><source url="https://www.thedailystar.net">Daily Star</source></item>
        <item><title>New AI law passed - BBC</title><link>https://news.google.com/a/2</link>
          <pubDate>Sat, 05 Dec 2026 06:01:17 GMT</pubDate><source url="https://www.bbc.com">BBC</source></item>
        <item><title>New AI law passed - Reuters</title><link>https://news.google.com/a/3</link>
          <pubDate>Sat, 05 Dec 2026 05:00:00 GMT</pubDate><source url="https://www.reuters.com">Reuters</source></item>
        <item><title>Bad - X</title><link>javascript:alert(1)</link><source url="https://x.com">X</source></item>
        </channel></rss>"#;

    #[tokio::test]
    async fn newest_stories_without_copies() {
        let server = MockServer::start().await;
        Mock::given(path("/rss/search"))
            .and(query_param("q", "AI when:2d"))
            .and(query_param("hl", "en-US"))
            .respond_with(ResponseTemplate::new(200).set_body_string(FEED))
            .mount(&server)
            .await;
        let news = GoogleNews::new(&server.uri());
        let found = news.headlines(" AI ", false, 2).await;
        assert_eq!(found.len(), 2);
        assert_eq!(
            found[0],
            Headline {
                title: "New AI law passed".into(),
                publisher: "BBC".into(),
                site: "bbc.com".into(),
                url: "https://news.google.com/a/2".into(),
                published: NaiveDate::from_ymd_opt(2026, 12, 5),
                when: "2026-12-05 06:01 UTC".into(),
            }
        );
        assert_eq!(found[1].site, "thedailystar.net");
        assert!(news.headlines("", true, 1).await.is_empty());
        assert!(
            GoogleNews::new("http://127.0.0.1:1")
                .headlines("x", false, 1)
                .await
                .is_empty()
        );
    }
}
