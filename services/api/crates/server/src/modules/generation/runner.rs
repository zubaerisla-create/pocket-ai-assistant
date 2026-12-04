use std::{sync::Arc, time::Duration};

use ai::{ChatEvent, ChatRequest, ChatStream, Finish, ProviderError, Usage};
use futures_util::StreamExt;
use serde_json::Value;
use tokio::time::{Instant, MissedTickBehavior, interval, sleep, sleep_until};

use super::{
    live::{Live, LiveEvent},
    service::{GenerationService, Job},
};

/// A local AI without a graphics card reads slowly. Still under `Times::total`.
const SLOW_SILENCE: Duration = Duration::from_secs(240);
const RETRY_WAIT: Duration = Duration::from_millis(800);

#[derive(Clone, Copy)]
pub struct Times {
    pub silence: Duration,
    pub total: Duration,
    pub checkpoint: Duration,
}

impl Default for Times {
    fn default() -> Self {
        Self {
            silence: Duration::from_secs(45),
            total: Duration::from_secs(300),
            checkpoint: Duration::from_secs(1),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Finished(Finish),
    Cancelled,
    Interrupted,
    TimedOut,
    Provider(Failure),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    Busy,
    Refused,
    Broken,
}

impl From<ProviderError> for Failure {
    fn from(error: ProviderError) -> Self {
        match error {
            ProviderError::RateLimited => Self::Busy,
            ProviderError::InvalidRequest => Self::Refused,
            _ => Self::Broken,
        }
    }
}

impl Outcome {
    pub fn status(self) -> &'static str {
        match self {
            Self::Finished(_) => "complete",
            Self::Cancelled => "cancelled",
            Self::Interrupted => "interrupted",
            Self::TimedOut | Self::Provider(_) => "failed",
        }
    }

    pub fn error_code(self) -> Option<&'static str> {
        match self {
            Self::Finished(_) | Self::Cancelled => None,
            Self::Interrupted => Some("interrupted"),
            Self::TimedOut => Some("timeout"),
            Self::Provider(Failure::Busy) => Some("provider_busy"),
            Self::Provider(Failure::Refused) => Some("provider_refused"),
            Self::Provider(Failure::Broken) => Some("provider_failed"),
        }
    }

    pub fn event(self) -> LiveEvent {
        let message = match self {
            Self::Finished(finish) => {
                return LiveEvent::Completed {
                    finish_reason: match finish {
                        Finish::Complete => "complete",
                        Finish::OutputLimit => "output_limit",
                    },
                };
            }
            Self::Cancelled => return LiveEvent::Cancelled {},
            Self::Interrupted => "The server restarted. Please try again.",
            Self::TimedOut => "The AI took too long.",
            Self::Provider(Failure::Busy) => "The AI is busy. Please wait a little.",
            Self::Provider(Failure::Refused) => "The AI could not accept this message.",
            Self::Provider(Failure::Broken) => "The AI stopped working. Please try again.",
        };
        LiveEvent::Error {
            code: self.error_code().unwrap_or("internal"),
            message,
            retryable: self != Self::Provider(Failure::Refused),
        }
    }
}

#[derive(Default)]
pub struct Answer {
    pub text: String,
    pub usage: Option<Usage>,
    pub provider_state: Option<Value>,
    /// False when the provider refused before doing any work.
    pub may_cost: bool,
}

pub async fn run(service: GenerationService, job: Job, live: Arc<Live>) {
    let mut answer = Answer::default();
    let outcome = produce(&service, &job, &live, &mut answer).await;
    if let Some(code) = outcome.error_code() {
        tracing::warn!(generation_id = %job.generation_id, code, "answer did not finish");
    }
    // Saved before the last event, so a reload shows the same thing.
    let mut saved = false;
    for attempt in 1..=5_u32 {
        match service.finish(&job, &answer, outcome).await {
            Ok(()) => {
                saved = true;
                break;
            }
            Err(error) => {
                tracing::error!(%error, attempt, "answer could not be saved");
                sleep(Duration::from_millis(400) * attempt).await;
            }
        }
    }
    live.push(if saved {
        outcome.event()
    } else {
        LiveEvent::Error {
            code: "internal",
            message: "The answer could not be saved.",
            retryable: true,
        }
    });
    service.forget_later(job.generation_id);
}

async fn produce(
    service: &GenerationService,
    job: &Job,
    live: &Live,
    answer: &mut Answer,
) -> Outcome {
    let deadline = Instant::now() + service.times.total;
    let mut retried = false;
    loop {
        let error = tokio::select! {
            () = live.cancel.cancelled() => return stopped(live),
            () = sleep_until(deadline) => return Outcome::TimedOut,
            result = attempt(service, job, live, answer) => match result {
                Ok(outcome) => return outcome,
                Err(error) => error,
            },
        };
        tracing::warn!(%error, generation_id = %job.generation_id, "provider error");
        // Once text was shown, starting again would confuse people.
        if retried || !error.is_retryable() || !answer.text.is_empty() {
            return Outcome::Provider(error.into());
        }
        retried = true;
        tokio::select! {
            () = live.cancel.cancelled() => return stopped(live),
            () = sleep(RETRY_WAIT) => {}
        }
    }
}

fn stopped(live: &Live) -> Outcome {
    if live.is_shutting_down() {
        Outcome::Interrupted
    } else {
        Outcome::Cancelled
    }
}

async fn attempt(
    service: &GenerationService,
    job: &Job,
    live: &Live,
    answer: &mut Answer,
) -> Result<Outcome, ProviderError> {
    let mut stream = connect(service, job, answer).await?;
    let silence = if job.slow {
        service.times.silence.max(SLOW_SILENCE)
    } else {
        service.times.silence
    };
    let mut silence_ends = Instant::now() + silence;
    let mut tick = interval(service.times.checkpoint);
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut saved_bytes = 0;
    loop {
        tokio::select! {
            () = sleep_until(silence_ends) => return Ok(Outcome::TimedOut),
            _ = tick.tick() => {
                let changed = answer.text.len() != saved_bytes;
                // A failed checkpoint is not fatal; the end is saved again.
                if let Err(error) = service.checkpoint(job, answer, changed).await {
                    tracing::warn!(%error, "checkpoint failed");
                } else {
                    saved_bytes = answer.text.len();
                }
            }
            event = stream.next() => match event {
                Some(Ok(ChatEvent::Text(text))) => {
                    silence_ends = Instant::now() + silence;
                    // PostgreSQL cannot store this character.
                    let text = text.replace('\0', "");
                    answer.text.push_str(&text);
                    live.push(LiveEvent::Delta { text });
                }
                Some(Ok(ChatEvent::Usage(usage))) => answer.usage = Some(usage),
                Some(Ok(ChatEvent::ProviderState(state))) => answer.provider_state = Some(state),
                Some(Ok(ChatEvent::Finished(finish))) => return Ok(Outcome::Finished(finish)),
                Some(Err(error)) => return Err(error),
                None => return Err(ProviderError::Protocol),
            }
        }
    }
}

async fn connect(
    service: &GenerationService,
    job: &Job,
    answer: &mut Answer,
) -> Result<ChatStream, ProviderError> {
    let request: ChatRequest = job.request.clone();
    // Assume cost until the provider clearly refuses, even if we are cut off.
    answer.may_cost = true;
    let result = tokio::time::timeout(service.times.silence, job.chat.stream(request))
        .await
        .unwrap_or(Err(ProviderError::Protocol));
    if let Err(ProviderError::RateLimited | ProviderError::InvalidRequest | ProviderError::Auth) =
        &result
    {
        answer.may_cost = false;
    }
    result
}
