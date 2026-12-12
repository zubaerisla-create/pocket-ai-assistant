//! Banglish (Bangla in English letters) rewritten in Bangla letters, so a
//! Bangla voice reads it like a Bangla speaker instead of an English one.

use std::time::Duration;

use ai::{ChatEvent, ChatRequest, Message, Role};
use chrono::Utc;
use futures_util::StreamExt;
use uuid::Uuid;

use crate::modules::{
    catalog::Catalog,
    research::router::{Language, detect_language},
};

/// Reading aloud must start quickly: a slow rewrite is skipped.
const REWRITE_TIME: Duration = Duration::from_secs(4);
const MAX_OUTPUT_TOKENS: u32 = 600;
const RULES: &str = "Rewrite the text in Bangla letters (Bengali script) so a Bangla voice can \
     read it aloud. It is Bangla written in English letters. Keep every word and the meaning; \
     do not translate, answer or add anything. Write English words the way a Bangladeshi says \
     them, in Bangla letters (dollar = ডলার, rate = রেট). Keep numbers as they are. Reply with \
     the rewritten text only.";

/// The text in Bangla letters, or `None` when it is not Banglish or no free
/// model could rewrite it in time. Paid models are never used: this call is
/// not counted against the person's quota.
pub async fn letters(catalog: &Catalog, user_id: Uuid, text: &str) -> Option<String> {
    if detect_language(text) != Language::Banglish {
        return None;
    }
    let (route, _) = catalog.fallback(user_id, &[], Utc::now()).await?;
    let free = route.price.input == 0 && route.price.cached == 0 && route.price.output == 0;
    if !free {
        return None;
    }
    let request = ChatRequest {
        model: route.remote_id.clone(),
        system: RULES.to_owned(),
        messages: vec![Message {
            role: Role::User,
            text: text.to_owned(),
            provider_state: None,
        }],
        max_output_tokens: MAX_OUTPUT_TOKENS.min(u32::try_from(route.max_output_tokens).ok()?),
    };
    let rewrite = async {
        let mut stream = route.chat.stream(request).await.ok()?;
        let mut out = String::new();
        while let Some(event) = stream.next().await {
            match event.ok()? {
                ChatEvent::Text(part) => out.push_str(&part),
                ChatEvent::Finished(_) => break,
                _ => {}
            }
        }
        Some(out)
    };
    let out = tokio::time::timeout(REWRITE_TIME, rewrite).await.ok()??;
    let out = out.trim();
    is_bangla(out).then(|| out.to_owned())
}

/// Mostly Bangla letters: a model that answered in English is not used.
fn is_bangla(text: &str) -> bool {
    let bangla = text
        .chars()
        .filter(|c| ('\u{980}'..='\u{9ff}').contains(c))
        .count();
    let latin = text.chars().filter(char::is_ascii_alphabetic).count();
    bangla > 0 && bangla >= latin
}

#[cfg(test)]
mod tests {
    use super::is_bangla;

    #[test]
    fn only_a_bangla_rewrite_is_used() {
        assert!(is_bangla("আজকে ১ US ডলার প্রায় ১২৪.৭৫ টাকা"));
        assert!(!is_bangla("Ajke 1 US dollar prai 124.75 taka"));
        assert!(!is_bangla(""));
    }
}
