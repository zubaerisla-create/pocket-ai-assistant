#![allow(clippy::unwrap_used)] // Test code: a failed unwrap is a failed test.

use ai::{
    ChatEvent, ChatProvider, ChatRequest, EmbeddingProvider, Finish, HearingProvider, Message,
    ProviderError, Role, SpeechProvider, Usage,
    local::{Ollama, OllamaEmbed, Piper, Whisper},
};
use futures_util::StreamExt;
use serde_json::json;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{body_partial_json, body_string_contains, path},
};

async fn chat(reply: ResponseTemplate) -> Vec<Result<ChatEvent, ProviderError>> {
    let server = MockServer::start().await;
    Mock::given(path("/api/chat"))
        .and(body_partial_json(json!({
            "model": "m", "stream": true, "think": false,
            "messages": [{"role": "system", "content": "be kind"}, {"role": "user", "content": "hi"}],
            "options": {"num_ctx": 8192, "num_predict": 99},
        })))
        .respond_with(reply)
        .mount(&server)
        .await;
    let request = ChatRequest {
        model: "local".into(),
        system: "be kind".into(),
        messages: vec![Message {
            role: Role::User,
            text: "hi".into(),
            provider_state: None,
        }],
        max_output_tokens: 99,
    };
    let ollama = Ollama::new(&server.uri(), "m", 8192).unwrap();
    ollama.stream(request).await.unwrap().collect().await
}

fn lines(text: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_string(text)
}

#[tokio::test]
async fn reads_a_whole_answer() {
    let events = chat(lines(
        "{\"message\":{\"content\":\"আমি\"},\"done\":false}\n\
         {\"message\":{\"content\":\"\"},\"done\":true,\"done_reason\":\"length\",\
          \"prompt_eval_count\":7,\"eval_count\":2}\n",
    ))
    .await;
    assert_eq!(
        events,
        [
            Ok(ChatEvent::Text("আমি".into())),
            Ok(ChatEvent::Usage(Usage {
                input_tokens: 7,
                output_tokens: 2,
                ..Usage::default()
            })),
            Ok(ChatEvent::Finished(Finish::OutputLimit)),
        ]
    );
}

#[tokio::test]
async fn problems_become_errors() {
    for (reply, error) in [
        (ResponseTemplate::new(503), ProviderError::RateLimited),
        (ResponseTemplate::new(500), ProviderError::Unavailable),
        (ResponseTemplate::new(404), ProviderError::InvalidRequest),
        (lines("junk\n"), ProviderError::Protocol),
        (lines("{\"error\":\"x\"}\n"), ProviderError::Unavailable),
        (lines(""), ProviderError::Unavailable),
    ] {
        assert_eq!(chat(reply).await, [Err(error)]);
    }
}

#[tokio::test]
async fn speaks_each_language_with_its_own_voice() {
    let server = MockServer::start().await;
    for (voice, wav) in [
        ("bn_BD-google-medium", "RIFFb"),
        ("en_US-lessac-medium", "RIFFe"),
    ] {
        Mock::given(path("/synthesize"))
            .and(body_partial_json(json!({"voice": voice})))
            .respond_with(lines(wav))
            .mount(&server)
            .await;
    }
    let piper = Piper::new(&server.uri()).unwrap();
    assert_eq!(piper.speak("আমি").await.unwrap(), "UklGRmI=");
    assert_eq!(piper.speak("I").await.unwrap(), "UklGRmU=");
}

#[tokio::test]
async fn hears_text() {
    let server = MockServer::start().await;
    Mock::given(path("/inference"))
        .and(body_string_contains("bn"))
        .respond_with(lines("{\"text\":\" আমি\\n ভালো \"}"))
        .mount(&server)
        .await;
    let whisper = Whisper::new(&server.uri()).unwrap();
    assert_eq!(whisper.hear(vec![1], "bn").await.unwrap(), "আমি ভালো");
}

#[tokio::test]
async fn embeds_texts_as_unit_vectors() {
    let server = MockServer::start().await;
    Mock::given(path("/api/embed"))
        .and(body_partial_json(
            json!({"model": "e", "input": ["a", "b"]}),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "embeddings": [[3.0, 4.0], [0.0, 2.0]]
        })))
        .mount(&server)
        .await;
    let embed = OllamaEmbed::new(&server.uri(), "e").unwrap();
    let vectors = embed.embed(&["a".into(), "b".into()]).await.unwrap();
    assert_eq!(vectors, vec![vec![0.6, 0.8], vec![0.0, 1.0]]);
    assert!(embed.embed(&["only one".into()]).await.is_err());
}
