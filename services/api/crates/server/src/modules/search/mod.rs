//! Internet search through our own SearXNG server.

use std::{fmt::Write, time::Duration};

use futures_util::StreamExt;
use serde::Deserialize;

const TIMEOUT: Duration = Duration::from_secs(8);
const MAX_QUERY_CHARS: usize = 200;
const MAX_REPLY_BYTES: usize = 1024 * 1024;
const MAX_RESULTS: usize = 5;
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

    /// Results as text for the AI. None when nothing could be found.
    pub async fn find(&self, question: &str) -> Option<String> {
        match self.ask(question).await {
            Ok(reply) => write(&reply),
            Err(reason) => {
                // Never log the question: it is private.
                tracing::warn!(reason, "internet search failed");
                None
            }
        }
    }

    async fn ask(&self, question: &str) -> Result<Reply, &'static str> {
        let words: Vec<&str> = question.split_whitespace().collect();
        let query: String = words.join(" ").chars().take(MAX_QUERY_CHARS).collect();
        let response = self
            .client
            .get(&self.url)
            .query(&[("q", query.as_str()), ("format", "json")])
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

fn write(reply: &Reply) -> Option<String> {
    let mut text = String::new();
    let usable = reply.results.iter().filter(|found| {
        (found.url.starts_with("https://") || found.url.starts_with("http://"))
            && found.url.len() <= MAX_LINK_BYTES
            && !found
                .url
                .contains(|c: char| c.is_whitespace() || c.is_control() || c == '<' || c == '>')
    });
    for found in usable.take(MAX_RESULTS) {
        let _ = writeln!(
            text,
            "- {} | {} | {} | {}",
            clean(&found.title, TITLE_CHARS),
            clean(found.published.as_deref().unwrap_or(""), 10),
            clean(found.content.as_deref().unwrap_or(""), SUMMARY_CHARS),
            found.url
        );
    }
    (!text.is_empty()).then_some(text)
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
                     "publishedDate": "2026-12-03T10:00:00"}]}"#,
            ))
            .mount(&server)
            .await;
        let search = Search::new(&server.uri());
        assert_eq!(
            search.find(" আজ\nকী ").await.unwrap(),
            "- One /results |  |  | https://a.co/1\n- Two | 2026-12-03 | text | https://a.co/2\n"
        );
        assert!(search.find("other").await.is_none());
        assert!(Search::new("http://127.0.0.1:1").find("x").await.is_none());
    }
}
