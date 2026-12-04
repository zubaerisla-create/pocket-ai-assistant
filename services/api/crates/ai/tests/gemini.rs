#![allow(clippy::unwrap_used)] // Test code: a failed unwrap is a failed test.

use ai::{
    ChatEvent, ChatProvider, ChatRequest, Finish, Message, ProviderError, Role, SpeechProvider,
    Usage, gemini::Gemini,
};
use futures_util::StreamExt;
use serde_json::{Value, json};
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{header, method, path},
};

type Events = Vec<Result<ChatEvent, ProviderError>>;

async fn server(reply: ResponseTemplate) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1beta/interactions"))
        .and(header("x-goog-api-key", "test-key"))
        .respond_with(reply)
        .mount(&server)
        .await;
    server
}

fn request() -> ChatRequest {
    let message = |role, text: &str, provider_state| Message {
        role,
        text: text.into(),
        provider_state,
    };
    let thought = json!([{"type": "thought", "signature": "old"}]);
    ChatRequest {
        model: "m".into(),
        system: "be kind".into(),
        messages: vec![
            message(Role::User, "hi", None),
            message(Role::Assistant, "hello", Some(thought)),
            message(Role::User, "next", None),
        ],
        max_output_tokens: 99,
    }
}

async fn run(server: &MockServer) -> Result<Events, ProviderError> {
    let gemini = Gemini::with_base_url(&"test-key".into(), &server.uri())?;
    Ok(gemini.stream(request()).await?.collect().await)
}

fn sse(events: &[Value]) -> ResponseTemplate {
    let body: String = events
        .iter()
        .map(|event| format!("event: x\ndata: {event}\n\n"))
        .collect();
    ResponseTemplate::new(200).set_body_raw(body, "text/event-stream")
}

fn text(text: &str) -> Value {
    json!({"event_type": "step.delta", "index": 1, "delta": {"type": "text", "text": text}})
}

fn completed(status: &str) -> Value {
    json!({"event_type": "interaction.completed", "interaction": {"status": status,
        "usage": {"total_input_tokens": 11, "total_output_tokens": 90,
                  "total_thought_tokens": 245, "total_cached_tokens": 3}}})
}

#[tokio::test]
async fn reads_a_whole_answer() {
    let server = server(sse(&[
        json!({"event_type": "interaction.created", "interaction": {"id": "1"}}),
        json!({"event_type": "step.delta", "delta": {"type": "thought_signature", "signature": "s"}}),
        text("আমি "),
        text("ভালো"),
        json!({"event_type": "something.new"}),
        completed("completed"),
    ]))
    .await;
    let events: Vec<ChatEvent> = run(&server)
        .await
        .unwrap()
        .into_iter()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        events,
        [
            ChatEvent::Text("আমি ".into()),
            ChatEvent::Text("ভালো".into()),
            ChatEvent::Usage(Usage {
                input_tokens: 11,
                cached_tokens: 3,
                output_tokens: 90,
                reasoning_tokens: 245
            }),
            ChatEvent::ProviderState(json!([{"type": "thought", "signature": "s"}])),
            ChatEvent::Finished(Finish::Complete),
        ]
    );
}

#[tokio::test]
async fn sends_full_history_and_never_stores_it() {
    let server = server(sse(&[completed("completed")])).await;
    run(&server).await.unwrap();
    let sent: Value = server.received_requests().await.unwrap()[0]
        .body_json()
        .unwrap();
    assert_eq!(sent["store"], false);
    assert_eq!(sent["stream"], true);
    assert_eq!(sent["system_instruction"], "be kind");
    assert_eq!(sent["generation_config"]["max_output_tokens"], 99);
    let kinds: Vec<&str> = sent["input"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| step["type"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        ["user_input", "thought", "model_output", "user_input"]
    );
}

#[tokio::test]
async fn reports_the_output_limit() {
    let server = server(sse(&[text("a"), completed("incomplete")])).await;
    let last = run(&server).await.unwrap().pop().unwrap();
    assert_eq!(last, Ok(ChatEvent::Finished(Finish::OutputLimit)));
}

#[tokio::test]
async fn bad_streams_end_with_an_error() {
    let error = |code| json!({"event_type": "error", "error": {"code": code, "message": "m"}});
    for (events, expected) in [
        (vec![text("a")], ProviderError::Unavailable),
        (
            vec![text("a"), completed("failed")],
            ProviderError::Unavailable,
        ),
        (vec![error("gateway_timeout")], ProviderError::Unavailable),
        (
            vec![error("resource_exhausted")],
            ProviderError::RateLimited,
        ),
        (
            vec![json!("nonsense"), completed("completed")],
            ProviderError::Protocol,
        ),
    ] {
        let server = server(sse(&events)).await;
        let found = run(&server).await.unwrap();
        assert!(found.contains(&Err(expected.clone())), "{expected:?}");
    }
}

#[tokio::test]
async fn http_errors_are_sorted() {
    for (status, expected) in [
        (400, ProviderError::InvalidRequest),
        (403, ProviderError::Auth),
        (429, ProviderError::RateLimited),
        (503, ProviderError::Unavailable),
        (302, ProviderError::Protocol),
    ] {
        let server = server(ResponseTemplate::new(status)).await;
        assert_eq!(run(&server).await.unwrap_err(), expected);
    }
}

#[tokio::test]
async fn makes_speech_and_rejects_other_formats() {
    for (mime, expected) in [
        ("audio/wav", Ok("UklGRg==".to_owned())),
        ("audio/l16", Err(ProviderError::Protocol)),
    ] {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path(
                "/v1beta/models/gemini-3.8-flash-lite-tts:generateContent",
            ))
            .and(header("x-goog-api-key", "test-key"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(json!({"candidates": [
                    {"content": {"parts": [{"inlineData": {"mimeType": mime, "data": "UklGRg=="}}]}}
                ]})),
            )
            .mount(&server)
            .await;
        let gemini = Gemini::with_base_url(&"test-key".into(), &server.uri()).unwrap();
        assert_eq!(gemini.speak("hi").await, expected);
    }
}
