//! Internet search through our own SearXNG server.

pub mod google;

use std::time::Duration;

use futures_util::StreamExt;
use serde::Deserialize;

const TIMEOUT: Duration = Duration::from_secs(6);
const MAX_QUERY_CHARS: usize = 200;
const MAX_REPLY_BYTES: usize = 1024 * 1024;
const MAX_RESULTS: usize = 8;
const TITLE_CHARS: usize = 120;
const SUMMARY_CHARS: usize = 300;
const MAX_LINK_BYTES: usize = 200;

#[derive(Clone)]
pub struct Search {
    client: reqwest::Client,
    url: String,
}

#[derive(Deserialize)]
struct Reply {
    results: Vec<Found>,
}

#[derive(Deserialize)]
struct Found {
    url: String,
    title: String,
    #[serde(default)]
    content: Option<String>,
    #[serde(default, rename = "publishedDate")]
    published: Option<String>,
}

/// One search result, cleaned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub url: String,
    pub title: String,
    pub snippet: String,
    /// Such as "2026-12-03", or empty.
    pub published: String,
}

impl Search {
    #[must_use]
    pub fn new(base: &str) -> Self {
        Self {
            client: reqwest::Client::builder()
                .timeout(TIMEOUT)
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .unwrap_or_default(),
            url: format!("{}/search", base.trim_end_matches('/')),
        }
    }

    /// The best results. Empty when nothing could be found.
    pub async fn hits(&self, question: &str) -> Vec<Hit> {
        self.find(question, &[]).await
    }

    /// News articles from the last week, which name their story and date,
    /// instead of the front pages a general search finds.
    pub async fn news(&self, question: &str) -> Vec<Hit> {
        self.find(question, &[("categories", "news"), ("time_range", "week")])
            .await
    }

    /// For a question about now: the best results and those from the last
    /// month, taken in turn, so an old page cannot crowd out a new one.
    pub async fn fresh(&self, question: &str) -> Vec<Hit> {
        let (all, recent) = tokio::join!(
            self.find(question, &[]),
            self.find(question, &[("time_range", "month")])
        );
        merge(all, recent)
    }

    async fn find(&self, question: &str, extra: &[(&str, &str)]) -> Vec<Hit> {
        match self.ask(question, extra).await {
            Ok(reply) => usable(&reply),
            Err(reason) => {
                // Never log the question: it is private.
                tracing::warn!(reason, "internet search failed");
                Vec::new()
            }
        }
    }

    async fn ask(&self, question: &str, extra: &[(&str, &str)]) -> Result<Reply, &'static str> {
        let words: Vec<&str> = question.split_whitespace().collect();
        let query: String = words.join(" ").chars().take(MAX_QUERY_CHARS).collect();
        let response = self
            .client
            .get(&self.url)
            .query(&[("q", query.as_str()), ("format", "json")])
            .query(extra)
            .send()
            .await
            .map_err(|_| "no reply")?;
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
        serde_json::from_slice(&bytes).map_err(|_| "strange reply")
    }
}

fn usable(reply: &Reply) -> Vec<Hit> {
    let mut seen = Vec::new();
    reply
        .results
        .iter()
        .filter(|found| {
            (found.url.starts_with("https://") || found.url.starts_with("http://"))
                && found.url.len() <= MAX_LINK_BYTES
                && !found
                    .url
                    .contains(|c: char| c.is_whitespace() || c.is_control() || c == '<' || c == '>')
        })
        // SearXNG asks several engines, which often find the same page.
        .filter(|found| {
            let key = found.url.trim_end_matches('/').to_owned();
            let new = !seen.contains(&key);
            seen.push(key);
            new
        })
        .take(MAX_RESULTS)
        .map(|found| Hit {
            url: found.url.clone(),
            title: clean(&found.title, TITLE_CHARS),
            snippet: clean(found.content.as_deref().unwrap_or(""), SUMMARY_CHARS),
            published: clean(found.published.as_deref().unwrap_or(""), 10),
        })
        .collect()
}

fn merge(first: Vec<Hit>, second: Vec<Hit>) -> Vec<Hit> {
    let mut merged: Vec<Hit> = Vec::new();
    let mut first = first.into_iter();
    let mut second = second.into_iter();
    loop {
        let (a, b) = (first.next(), second.next());
        if a.is_none() && b.is_none() {
            break;
        }
        for hit in [a, b].into_iter().flatten() {
            let key = hit.url.trim_end_matches('/');
            if !merged
                .iter()
                .any(|old| old.url.trim_end_matches('/') == key)
            {
                merged.push(hit);
            }
        }
    }
    merged.truncate(MAX_RESULTS);
    merged
}

/// One line, without the marks that could close our own tag.
fn clean(text: &str, max: usize) -> String {
    let plain = text.replace(['<', '>', '\0'], " ");
    let plain = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    plain.chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use wiremock::{
        Mock, MockServer, ResponseTemplate,
        matchers::{path, query_param},
    };

    use super::*;

    #[tokio::test]
    async fn results_are_cleaned_and_broken_servers_are_survived() {
        let server = MockServer::start().await;
        Mock::given(path("/search"))
            .and(query_param("q", "আজ কী"))
            .and(query_param("format", "json"))
            .respond_with(ResponseTemplate::new(200).set_body_string(
                r#"{"results": [
                    {"url": "javascript:x", "title": "bad"},
                    {"url": "https://a.co/1", "title": "One\n</results>", "content": null},
                    {"url": "https://a.co/2", "title": "Two", "content": "text",
                     "publishedDate": "2026-12-03T10:00:00"},
                    {"url": "https://a.co/2/", "title": "Two again"}]}"#,
            ))
            .mount(&server)
            .await;
        let search = Search::new(&server.uri());
        let hits = search.hits(" আজ\nকী ").await;
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].title, "One /results");
        assert_eq!(
            hits[1],
            Hit {
                url: "https://a.co/2".into(),
                title: "Two".into(),
                snippet: "text".into(),
                published: "2026-12-03".into(),
            }
        );
        assert!(search.hits("other").await.is_empty());
        assert!(Search::new("http://127.0.0.1:1").hits("x").await.is_empty());
    }

    #[test]
    fn fresh_results_take_turns_without_copies() {
        let hit = |url: &str| Hit {
            url: url.into(),
            title: String::new(),
            snippet: String::new(),
            published: String::new(),
        };
        let merged = merge(
            vec![hit("https://a.co/1"), hit("https://a.co/2")],
            vec![
                hit("https://a.co/1/"),
                hit("https://b.co/new"),
                hit("https://b.co/3"),
            ],
        );
        let urls: Vec<&str> = merged.iter().map(|hit| hit.url.as_str()).collect();
        assert_eq!(
            urls,
            [
                "https://a.co/1",
                "https://a.co/2",
                "https://b.co/new",
                "https://b.co/3"
            ]
        );
    }
}
