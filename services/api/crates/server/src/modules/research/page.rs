//! Reads web pages found by search. Pages are outside text and their addresses
//! come from strangers, so only public internet addresses are ever contacted.

use std::{
    net::{IpAddr, SocketAddr},
    time::Duration,
};

use chrono::NaiveDate;
use futures_util::StreamExt;
use url::Url;

const TIMEOUT: Duration = Duration::from_secs(6);
const MAX_PAGE_BYTES: usize = 1536 * 1024;
const MAX_REDIRECTS: usize = 3;
const MAX_TEXT_CHARS: usize = 20_000;
const MIN_LINE_CHARS: usize = 40;
/// A table row, such as one match in a schedule, is short but worth keeping.
const MIN_ROW_CHARS: usize = 16;
const CELL: &str = " · ";
const MAX_ROW_CHARS: usize = 240;

pub struct Page {
    pub url: String,
    pub title: String,
    pub text: String,
    /// The date the page says it was published, when it says one.
    pub published: Option<NaiveDate>,
}

#[derive(Clone)]
pub struct Reader {
    /// Tests read from their own machine.
    allow_private: bool,
}

impl Reader {
    #[must_use]
    pub fn new() -> Self {
        Self {
            allow_private: false,
        }
    }

    #[cfg(test)]
    pub fn for_tests() -> Self {
        Self {
            allow_private: true,
        }
    }

    pub async fn read(&self, address: &str) -> Result<Page, &'static str> {
        let mut url = Url::parse(address).map_err(|_| "bad address")?;
        for _ in 0..=MAX_REDIRECTS {
            let target = self.check(&url).await?;
            let response = client(&url, target)?
                .get(url.clone())
                .send()
                .await
                .map_err(|_| "no reply")?;
            if response.status().is_redirection() {
                let next = response
                    .headers()
                    .get(reqwest::header::LOCATION)
                    .and_then(|value| value.to_str().ok())
                    .ok_or("bad redirect")?;
                url = url.join(next).map_err(|_| "bad redirect")?;
                continue;
            }
            if !response.status().is_success() {
                return Err("error status");
            }
            let kind = response
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok())
                .unwrap_or("")
                .to_lowercase();
            if !kind.starts_with("text/html") && !kind.starts_with("text/plain") {
                return Err("not text");
            }
            let bytes = download(response).await?;
            let html = String::from_utf8_lossy(&bytes);
            return Ok(if kind.starts_with("text/plain") {
                Page {
                    url: url.to_string(),
                    title: String::new(),
                    text: html.chars().take(MAX_TEXT_CHARS).collect(),
                    published: None,
                }
            } else {
                clean(url.as_str(), &html)
            });
        }
        Err("too many redirects")
    }

    /// The one address the request may go to. Checked before connecting, and
    /// pinned, so a name cannot change to a private address in between.
    async fn check(&self, url: &Url) -> Result<SocketAddr, &'static str> {
        if !matches!(url.scheme(), "http" | "https") || !url.username().is_empty() {
            return Err("bad address");
        }
        let host = url.host_str().ok_or("bad address")?;
        let port = url.port_or_known_default().ok_or("bad address")?;
        if !self.allow_private && port != 80 && port != 443 {
            return Err("bad port");
        }
        let found = tokio::time::timeout(TIMEOUT, tokio::net::lookup_host((host, port)))
            .await
            .map_err(|_| "no address")?
            .map_err(|_| "no address")?
            .collect::<Vec<_>>();
        if found.is_empty() {
            return Err("no address");
        }
        if !self.allow_private && found.iter().any(|address| !is_public(address.ip())) {
            return Err("private address");
        }
        Ok(found[0])
    }
}

impl Default for Reader {
    fn default() -> Self {
        Self::new()
    }
}

fn client(url: &Url, target: SocketAddr) -> Result<reqwest::Client, &'static str> {
    let mut builder = reqwest::Client::builder()
        .timeout(TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("Mozilla/5.0 (compatible; PocketReader/1.0)");
    if let Some(host) = url.domain() {
        builder = builder.resolve(host, target);
    }
    builder.build().map_err(|_| "no client")
}

async fn download(response: reqwest::Response) -> Result<Vec<u8>, &'static str> {
    let mut bytes = Vec::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        bytes.extend_from_slice(&chunk.map_err(|_| "cut off")?);
        // Enough for the article; the rest is usually footer.
        if bytes.len() > MAX_PAGE_BYTES {
            break;
        }
    }
    Ok(bytes)
}

#[must_use]
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, ..] = ip.octets();
            !(ip.is_private()
                || ip.is_loopback()
                || ip.is_link_local()
                || ip.is_broadcast()
                || ip.is_documentation()
                || ip.is_unspecified()
                || ip.is_multicast()
                || a == 0
                // Shared address space, used inside providers' networks.
                || (a == 100 && (64..128).contains(&b))
                || (a == 198 && (b == 18 || b == 19))
                || a >= 240)
        }
        IpAddr::V6(ip) => {
            if let Some(v4) = ip.to_ipv4_mapped() {
                return is_public(IpAddr::V4(v4));
            }
            let first = ip.segments()[0];
            !(ip.is_loopback()
                || ip.is_unspecified()
                || ip.is_multicast()
                || (first & 0xfe00) == 0xfc00
                || (first & 0xffc0) == 0xfe80
                || first == 0x2001 && ip.segments()[1] == 0xdb8)
        }
    }
}

const DROPPED: [&str; 11] = [
    "script", "style", "noscript", "svg", "nav", "header", "footer", "aside", "form", "iframe",
    "template",
];
const BREAKS: [&str; 17] = [
    "p",
    "div",
    "br",
    "li",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "tr",
    "section",
    "article",
    "blockquote",
    "pre",
    "dd",
    "dt",
];

/// The readable text of a page, its title and its date.
#[must_use]
pub fn clean(url: &str, html: &str) -> Page {
    let lower = html.to_ascii_lowercase();
    let title = meta(&lower, html, "og:title")
        .or_else(|| between(&lower, html, "<title", "</title>").map(|t| strip_open_tag(&t)))
        .map(|title| {
            decode(&title)
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default();
    let published = date(&lower, html);
    // The article alone, when the page marks it and it holds most of the page.
    // A schedule page may mark only a small "questions" box as its article.
    let whole = readable(html);
    let text = between(&lower, html, "<article", "</article>")
        .or_else(|| between(&lower, html, "<main", "</main>"))
        .map(|body| readable(&body))
        .filter(|part| part.chars().count() * 2 >= whole.chars().count())
        .unwrap_or(whole);
    Page {
        url: url.to_owned(),
        title: title.chars().take(200).collect(),
        text,
        published,
    }
}

fn readable(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    let mut skipping: Option<String> = None;
    while let Some(start) = rest.find('<') {
        let (text, after) = rest.split_at(start);
        if skipping.is_none() {
            out.push_str(text);
        }
        let Some(end) = after.find('>') else { break };
        let tag = after[1..end].trim().to_lowercase();
        rest = &after[end + 1..];
        if tag.starts_with("!--") {
            if let Some(close) = after.find("-->") {
                rest = &after[close + 3..];
            }
            continue;
        }
        let closing = tag.starts_with('/');
        let name: String = tag
            .trim_start_matches('/')
            .chars()
            .take_while(char::is_ascii_alphanumeric)
            .collect();
        match &skipping {
            Some(open) if closing && *open == name => skipping = None,
            Some(_) => {}
            None if !closing && !tag.ends_with('/') && DROPPED.contains(&name.as_str()) => {
                skipping = Some(name);
            }
            // Cells of one row stay on one line: a schedule reads row by row.
            None if !closing && (name == "td" || name == "th") => out.push_str(CELL),
            None if BREAKS.contains(&name.as_str()) => out.push('\n'),
            None => out.push(' '),
        }
    }
    if skipping.is_none() {
        out.push_str(rest);
    }
    let text = decode(&out);
    // Menus and buttons are short; sentences are long. Short lines next to each
    // other are joined, so a schedule built of small boxes ("Dec 13", "SA vs
    // BAN", "6:30 PM") stays one row; a row is kept when it holds a number.
    let mut lines: Vec<String> = Vec::new();
    let mut run: Vec<String> = Vec::new();
    for line in text.lines() {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        let line = line.trim_start_matches(CELL.trim()).trim().to_owned();
        if line.is_empty() {
            continue;
        }
        if line.chars().count() >= MIN_LINE_CHARS {
            keep_row(&mut run, &mut lines);
            lines.push(line);
        } else if line.contains(CELL) {
            // A table row of its own.
            keep_row(&mut run, &mut lines);
            run.push(line);
            keep_row(&mut run, &mut lines);
        } else {
            run.push(line);
            if run.iter().map(String::len).sum::<usize>() > MAX_ROW_CHARS {
                keep_row(&mut run, &mut lines);
            }
        }
    }
    keep_row(&mut run, &mut lines);
    lines.join("\n").chars().take(MAX_TEXT_CHARS).collect()
}

/// Short lines joined as one row, kept when they say something with a number.
fn keep_row(run: &mut Vec<String>, lines: &mut Vec<String>) {
    let row = run.join(CELL);
    run.clear();
    if row.chars().count() >= MIN_ROW_CHARS
        && row.contains(CELL)
        && row.chars().any(|c| c.is_ascii_digit())
    {
        lines.push(row);
    }
}

fn between(lower: &str, html: &str, open: &str, close: &str) -> Option<String> {
    let start = lower.find(open)?;
    let end = lower[start..].find(close)? + start;
    html.get(start..end).map(str::to_owned)
}

fn strip_open_tag(text: &str) -> String {
    text.split_once('>').map_or("", |(_, rest)| rest).to_owned()
}

/// The `content` of `<meta property="name">` or `<meta name="name">`.
fn meta(lower: &str, html: &str, name: &str) -> Option<String> {
    for quote in ['"', '\''] {
        for key in ["property", "name", "itemprop"] {
            let marker = format!("{key}={quote}{name}{quote}");
            let Some(at) = lower.find(&marker) else {
                continue;
            };
            let tag_start = lower[..at].rfind('<')?;
            let tag_end = lower[at..].find('>')? + at;
            let tag = html.get(tag_start..tag_end)?;
            let tag_lower = lower.get(tag_start..tag_end)?;
            for q in ['"', '\''] {
                let content = format!("content={q}");
                if let Some(c) = tag_lower.find(&content) {
                    let value = tag.get(c + content.len()..)?;
                    return value.split(q).next().map(str::to_owned);
                }
            }
        }
    }
    None
}

fn date(lower: &str, html: &str) -> Option<NaiveDate> {
    let found = meta(lower, html, "article:published_time")
        .or_else(|| meta(lower, html, "datepublished"))
        .or_else(|| meta(lower, html, "date"))
        .or_else(|| {
            let at = lower.find("\"datepublished\"")?;
            let rest = html.get(at + 15..)?;
            let start = rest.find('"')? + 1;
            Some(rest.get(start..)?.chars().take(25).collect())
        })
        .or_else(|| {
            let at = lower.find("<time")?;
            let rest = &html[at..];
            let attr = rest.to_ascii_lowercase().find("datetime=")?;
            Some(rest.get(attr + 10..)?.chars().take(25).collect())
        })?;
    NaiveDate::parse_from_str(found.get(..10)?, "%Y-%m-%d").ok()
}

fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let after = &rest[at..];
        let end = after.find(';').filter(|end| *end <= 10);
        let Some(end) = end else {
            out.push('&');
            rest = &after[1..];
            continue;
        };
        let name = &after[1..end];
        let letter = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ if name.starts_with("#x") || name.starts_with("#X") => {
                u32::from_str_radix(&name[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
            }
            _ if name.starts_with('#') => name[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match letter {
            Some(letter) => {
                out.push(letter);
                rest = &after[end + 1..];
            }
            None => {
                out.push('&');
                rest = &after[1..];
            }
        }
    }
    out.push_str(rest);
    out.replace('\0', "")
}

#[cfg(test)]
mod tests {
    use std::net::Ipv6Addr;

    use wiremock::{Mock, MockServer, ResponseTemplate, matchers::path};

    use super::*;

    const PAGE: &str = r#"<html><head><title>Ignored</title>
        <meta property="og:title" content="Dollar &amp; taka">
        <meta property="article:published_time" content="2026-12-03T08:00:00+06:00">
        <style>.a{}</style><script>var x = "<p>not text</p>";</script></head>
        <body><nav><a>Home</a> <a>Sports</a></nav>
        <article><h1>Dollar rate</h1><p>The dollar sold for 122 taka at banks in Dhaka on Thursday.</p>
        <!-- <p>hidden comment text that is long enough</p> -->
        <p>Short</p><p>বাংলাদেশ ব্যাংক বলেছে ডলারের দাম স্থিতিশীল থাকবে&nbsp;বলে আশা করা যায়।</p></article>
        <footer>Copyright text that is long enough to be a line here.</footer></body></html>"#;

    #[test]
    fn keeps_only_the_article() {
        let page = clean("https://a.co/x", PAGE);
        assert_eq!(page.title, "Dollar & taka");
        assert_eq!(page.published, NaiveDate::from_ymd_opt(2026, 12, 3));
        assert_eq!(
            page.text,
            "The dollar sold for 122 taka at banks in Dhaka on Thursday.\n\
             বাংলাদেশ ব্যাংক বলেছে ডলারের দাম স্থিতিশীল থাকবে বলে আশা করা যায়।"
        );
    }

    #[test]
    fn schedule_rows_are_kept() {
        let html = "<main><table><tr><th>Date</th><th>Match</th></tr>\
            <tr><td>Sun, 13 Dec</td><td>1st T20I</td><td>BAN v SA</td></tr>\
            <tr><td>Home</td><td>About</td></tr></table></main>";
        assert_eq!(
            clean("https://a.co/s", html).text,
            "Sun, 13 Dec · 1st T20I · BAN v SA"
        );
    }

    #[test]
    fn small_boxes_become_one_row() {
        let html = "<main><div><span>Menu</span></div><div><span>Shop</span></div>\
            <div class='match'><div>Dec 13</div><div>SA vs BAN</div><div>6:30 PM</div></div></main>";
        assert_eq!(
            clean("https://a.co/s", html).text,
            "Menu · Shop · Dec 13 · SA vs BAN · 6:30 PM"
        );
        assert_eq!(
            clean("https://a.co/m", "<div>Home</div><div>About</div>").text,
            ""
        );
    }

    #[test]
    fn private_addresses_are_refused() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "172.18.0.5",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
        ] {
            assert!(!is_public(ip.parse().unwrap()), "{ip}");
        }
        assert!(!is_public(IpAddr::V6(Ipv6Addr::LOCALHOST)));
        assert!(!is_public("fd00::1".parse().unwrap()));
        assert!(!is_public("::ffff:127.0.0.1".parse().unwrap()));
        assert!(is_public("8.8.8.8".parse().unwrap()));
        assert!(is_public("2606:4700::1111".parse().unwrap()));
    }

    #[tokio::test]
    async fn reads_pages_and_refuses_inside_addresses() {
        let server = MockServer::start().await;
        Mock::given(path("/a"))
            .respond_with(ResponseTemplate::new(302).insert_header("location", "/b"))
            .mount(&server)
            .await;
        Mock::given(path("/b"))
            .respond_with(ResponseTemplate::new(200).set_body_raw(PAGE, "text/html; charset=utf-8"))
            .mount(&server)
            .await;
        Mock::given(path("/pdf"))
            .respond_with(ResponseTemplate::new(200).set_body_raw("x", "application/pdf"))
            .mount(&server)
            .await;
        let page = Reader::for_tests()
            .read(&format!("{}/a", server.uri()))
            .await
            .unwrap();
        assert!(page.url.ends_with("/b"));
        assert_eq!(page.title, "Dollar & taka");
        let pdf = Reader::for_tests()
            .read(&format!("{}/pdf", server.uri()))
            .await;
        assert_eq!(pdf.err(), Some("not text"));
        let inside = Reader::new().read(&format!("{}/b", server.uri())).await;
        assert!(inside.is_err());
        assert_eq!(
            Reader::new().read("file:///etc/passwd").await.err(),
            Some("bad address")
        );
    }
}
