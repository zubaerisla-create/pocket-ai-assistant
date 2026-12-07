//! Azure AI Speech: neural voices that sound like people, Bangla included.
//! The free tier speaks half a million characters a month.

use std::time::Duration;

use async_trait::async_trait;
use base64::{Engine, engine::general_purpose::STANDARD};
use reqwest::header::HeaderValue;
use secrecy::{ExposeSecret, SecretString};

use crate::{ProviderError, SpeechProvider, status_error};

pub const BANGLA_VOICE: &str = "bn-BD-NabanitaNeural";
pub const ENGLISH_VOICE: &str = "en-US-AvaMultilingualNeural";

pub struct Azure {
    client: reqwest::Client,
    key: HeaderValue,
    url: String,
}

impl Azure {
    /// `region` is the Speech resource's region, such as "southeastasia".
    pub fn new(key: &SecretString, region: &str) -> Result<Self, ProviderError> {
        let region = region.trim();
        if region.is_empty() || !region.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(ProviderError::InvalidRequest);
        }
        Self::with_base_url(key, &format!("https://{region}.tts.speech.microsoft.com"))
    }

    pub fn with_base_url(key: &SecretString, base_url: &str) -> Result<Self, ProviderError> {
        let mut key =
            HeaderValue::from_str(key.expose_secret().trim()).map_err(|_| ProviderError::Auth)?;
        key.set_sensitive(true);
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(20))
            // Never send our key to another address.
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| ProviderError::Unavailable)?;
        Ok(Self {
            client,
            key,
            url: format!("{}/cognitiveservices/v1", base_url.trim_end_matches('/')),
        })
    }
}

/// The text inside SSML, with its special characters made safe.
fn ssml(text: &str) -> String {
    let is_bangla = text.chars().any(|c| ('\u{980}'..='\u{9ff}').contains(&c));
    let (voice, language) = if is_bangla {
        (BANGLA_VOICE, "bn-BD")
    } else {
        (ENGLISH_VOICE, "en-US")
    };
    let mut safe = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => safe.push_str("&amp;"),
            '<' => safe.push_str("&lt;"),
            '>' => safe.push_str("&gt;"),
            '"' => safe.push_str("&quot;"),
            '\'' => safe.push_str("&apos;"),
            c if c.is_control() && c != '\n' => safe.push(' '),
            c => safe.push(c),
        }
    }
    format!(
        "<speak version=\"1.0\" xml:lang=\"{language}\"><voice name=\"{voice}\">{safe}</voice></speak>"
    )
}

#[async_trait]
impl SpeechProvider for Azure {
    async fn speak(&self, text: &str) -> Result<String, ProviderError> {
        let response = self
            .client
            .post(&self.url)
            .header("Ocp-Apim-Subscription-Key", self.key.clone())
            .header("Content-Type", "application/ssml+xml")
            // A WAV file, which every browser can play.
            .header("X-Microsoft-OutputFormat", "riff-24khz-16bit-mono-pcm")
            .header("User-Agent", "pocket-assistant")
            .body(ssml(text))
            .send()
            .await
            .map_err(|_| ProviderError::Unavailable)?;
        if !response.status().is_success() {
            let error = status_error(response.status());
            tracing::warn!(status = response.status().as_u16(), "Azure speech said no");
            return Err(error);
        }
        let wav = response
            .bytes()
            .await
            .map_err(|_| ProviderError::Protocol)?;
        if !wav.starts_with(b"RIFF") {
            return Err(ProviderError::Protocol);
        }
        Ok(STANDARD.encode(wav))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_voice_by_script_and_escapes_marks() {
        let bangla = ssml("আমি <ভালো> & তুমি");
        assert!(bangla.contains(BANGLA_VOICE));
        assert!(bangla.contains("আমি &lt;ভালো&gt; &amp; তুমি"));
        assert!(ssml("Hi \"you\"").contains(&format!("{ENGLISH_VOICE}\">Hi &quot;you&quot;")));
    }

    #[test]
    fn a_strange_region_is_refused() {
        let key = SecretString::from("key-12345");
        assert!(Azure::new(&key, "eastus").is_ok());
        assert!(Azure::new(&key, "evil.com/x").is_err());
        assert!(Azure::new(&key, "").is_err());
    }
}
