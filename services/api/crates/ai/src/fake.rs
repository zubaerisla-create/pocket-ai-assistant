//! A pretend AI for tests and local work. Costs nothing, needs no network.

use std::time::Duration;

use async_trait::async_trait;
use futures_util::{StreamExt, stream};

use crate::{ChatEvent, ChatProvider, ChatRequest, ChatStream, Finish, ProviderError, Usage};

pub struct Fake {
    pub delay: Duration,
}

/// The last message chooses what happens, so tests can ask for failures.
#[async_trait]
impl ChatProvider for Fake {
    async fn stream(&self, request: ChatRequest) -> Result<ChatStream, ProviderError> {
        let prompt = request
            .messages
            .last()
            .map(|message| message.text.clone())
            .unwrap_or_default();
        // Out of tokens, but only the first fake model: the next one answers.
        if prompt.contains("[busy]") && request.model == "fake" {
            return Err(ProviderError::RateLimited);
        }
        if prompt.contains("[fail]") {
            return Err(ProviderError::InvalidRequest);
        }

        let mut events: Vec<Result<ChatEvent, ProviderError>> = Vec::new();
        let words: Vec<String> = if prompt.contains("[long]") {
            (0..200).map(|number| format!("word{number} ")).collect()
        } else {
            format!(
                "This is a **test answer**. No real AI is used.\n\nYou wrote: {prompt}\n\nMessages I can see: {}",
                request.messages.len()
            )
            .split_inclusive(' ')
            .map(str::to_owned)
            .collect()
        };
        let output_tokens = words.len() as u64;
        events.extend(words.into_iter().map(|word| Ok(ChatEvent::Text(word))));
        if prompt.contains("[break]") {
            events.push(Err(ProviderError::Unavailable));
        } else {
            events.push(Ok(ChatEvent::Usage(Usage {
                input_tokens: 10,
                output_tokens,
                ..Usage::default()
            })));
            events.push(Ok(ChatEvent::Finished(Finish::Complete)));
        }
        let hang = prompt.contains("[hang]");
        let delay = self.delay;
        Ok(stream::iter(events)
            .then(move |event| async move {
                tokio::time::sleep(if hang {
                    Duration::from_secs(3600)
                } else {
                    delay
                })
                .await;
                event
            })
            .boxed())
    }
}
