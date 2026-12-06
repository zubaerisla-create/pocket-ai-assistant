//! The AI companies the admin can give a key to, and how to reach each one.

use std::sync::Arc;

use ai::{
    ChatProvider, ModelLister, ProviderError,
    anthropic::Anthropic,
    gemini::Gemini,
    openai::{Dialect, ListFormat, OpenAiCompatible},
};
use secrecy::SecretString;

/// Where to get a key, shown on the admin page.
#[must_use]
pub fn key_page(code: &str) -> Option<&'static str> {
    Some(match code {
        "openai" => "https://platform.openai.com/api-keys",
        "anthropic" => "https://console.anthropic.com/settings/keys",
        "xai" => "https://console.x.ai",
        "deepseek" => "https://platform.deepseek.com/api_keys",
        "mistral" => "https://console.mistral.ai/api-keys",
        "groq" => "https://console.groq.com/keys",
        "openrouter" => "https://openrouter.ai/keys",
        "zai" => "https://z.ai/manage-apikey/apikey-list",
        "cohere" => "https://dashboard.cohere.com/api-keys",
        "cloudflare" => "https://dash.cloudflare.com/profile/api-tokens",
        "gemini" => "https://aistudio.google.com/apikey",
        _ => return None,
    })
}

/// True when the company is reached with a key from the admin page.
#[must_use]
pub fn takes_key(code: &str) -> bool {
    key_page(code).is_some()
}

/// True when the key works only with an account ID, as at Cloudflare.
#[must_use]
pub fn needs_account(code: &str) -> bool {
    code == "cloudflare"
}

pub struct Connection {
    pub chat: Arc<dyn ChatProvider>,
    pub lister: Arc<dyn ModelLister>,
}

/// `None` for a company that takes no key, such as our own server, or for
/// Cloudflare without an account ID.
pub fn connect(
    code: &str,
    key: &SecretString,
    account: Option<&str>,
) -> Option<Result<Connection, ProviderError>> {
    let listed = |base: &str, dialect: Dialect, list: Option<(String, ListFormat)>| {
        OpenAiCompatible::new(key, base, dialect).map(|provider| {
            let provider = match list {
                Some((url, format)) => provider.with_model_list(&url, format),
                None => provider,
            };
            let provider = Arc::new(provider);
            Connection {
                chat: provider.clone(),
                lister: provider,
            }
        })
    };
    let compatible = |base: &str, dialect: Dialect| listed(base, dialect, None);
    Some(match code {
        "openai" => compatible("https://api.openai.com/v1", Dialect::OPENAI),
        "xai" => compatible("https://api.x.ai/v1", Dialect::COMMON),
        "deepseek" => compatible("https://api.deepseek.com/v1", Dialect::COMMON),
        "groq" => compatible("https://api.groq.com/openai/v1", Dialect::COMMON),
        "openrouter" => compatible("https://openrouter.ai/api/v1", Dialect::COMMON),
        "mistral" => compatible("https://api.mistral.ai/v1", Dialect::STRICT),
        "zai" => compatible("https://api.z.ai/api/paas/v4", Dialect::STRICT),
        "cohere" => listed(
            "https://api.cohere.ai/compatibility/v1",
            Dialect::STRICT,
            Some((
                "https://api.cohere.com/v1/models?endpoint=chat&page_size=1000".to_owned(),
                ListFormat::Cohere,
            )),
        ),
        "cloudflare" => {
            let account = account?;
            let base = format!("https://api.cloudflare.com/client/v4/accounts/{account}/ai");
            listed(
                &format!("{base}/v1"),
                Dialect::STRICT,
                Some((
                    format!("{base}/models/search?task=Text%20Generation&per_page=1000"),
                    ListFormat::Cloudflare,
                )),
            )
        }
        "anthropic" => Anthropic::new(key).map(|provider| {
            let provider = Arc::new(provider);
            Connection {
                chat: provider.clone(),
                lister: provider,
            }
        }),
        "gemini" => Gemini::new(key).map(|provider| {
            let provider = Arc::new(provider);
            Connection {
                chat: provider.clone(),
                lister: provider,
            }
        }),
        _ => return None,
    })
}

/// "sk-…abcd": enough to tell keys apart, not enough to use one.
#[must_use]
pub fn hint(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    let end: String = chars[chars.len().saturating_sub(4)..].iter().collect();
    // A short key would show too much of itself.
    let start: String = if chars.len() >= 12 {
        chars.iter().take(3).collect()
    } else {
        String::new()
    };
    format!("{start}…{end}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_company_with_a_key_page_connects() {
        for code in [
            "openai",
            "anthropic",
            "xai",
            "deepseek",
            "mistral",
            "groq",
            "openrouter",
            "gemini",
            "zai",
            "cohere",
            "cloudflare",
        ] {
            assert!(takes_key(code));
            let connected = connect(code, &SecretString::from("sk-test-1234"), Some("abc12345"));
            assert!(connected.is_some_and(|c| c.is_ok()), "{code}");
        }
        assert!(connect("cloudflare", &SecretString::from("sk-test-1234"), None).is_none());
        assert!(!takes_key("local"));
        assert!(connect("local", &SecretString::from("x"), None).is_none());
    }

    #[test]
    fn hints_hide_the_key() {
        assert_eq!(hint("sk-proj-abcdefghijklmnop"), "sk-…mnop");
        assert_eq!(hint("abcd"), "…abcd");
    }
}
