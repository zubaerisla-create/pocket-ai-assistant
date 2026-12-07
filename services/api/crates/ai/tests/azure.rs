#![allow(clippy::unwrap_used)] // Test code: a failed unwrap is a failed test.

use std::sync::Arc;

use ai::{SpeechChain, SpeechProvider, azure::Azure};
use secrecy::SecretString;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{body_string_contains, header, method, path},
};

async fn azure(reply: ResponseTemplate) -> (MockServer, Azure) {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/cognitiveservices/v1"))
        .and(header("Ocp-Apim-Subscription-Key", "key-12345"))
        .and(header(
            "X-Microsoft-OutputFormat",
            "riff-24khz-16bit-mono-pcm",
        ))
        .and(body_string_contains("bn-BD-NabanitaNeural"))
        .respond_with(reply)
        .mount(&server)
        .await;
    let azure = Azure::with_base_url(&SecretString::from("key-12345"), &server.uri()).unwrap();
    (server, azure)
}

#[tokio::test]
async fn bangla_is_spoken_by_the_natural_voice() {
    let (_server, azure) =
        azure(ResponseTemplate::new(200).set_body_bytes(b"RIFFwav".to_vec())).await;
    assert_eq!(azure.speak("আমি ভালো আছি").await.unwrap(), "UklGRndhdg==");
}

#[tokio::test]
async fn when_azure_is_used_up_the_next_voice_speaks() {
    let (_server, azure) = azure(ResponseTemplate::new(429)).await;
    assert_eq!(
        azure.speak("আমি").await,
        Err(ai::ProviderError::RateLimited)
    );
    let backup = MockServer::start().await;
    Mock::given(path("/cognitiveservices/v1"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"RIFFb".to_vec()))
        .mount(&backup)
        .await;
    let other = Azure::with_base_url(&SecretString::from("other-key"), &backup.uri()).unwrap();
    let chain = SpeechChain(vec![Arc::new(azure), Arc::new(other)]);
    assert_eq!(chain.speak("আমি").await.unwrap(), "UklGRmI=");
}
