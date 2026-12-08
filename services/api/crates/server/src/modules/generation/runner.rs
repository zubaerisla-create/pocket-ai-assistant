use std::{
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use ai::{ChatEvent, ChatRequest, ChatStream, Finish, ProviderError, Role, Usage};
use chrono::Utc;
use futures_util::StreamExt;
use serde_json::Value;
use tokio::time::{Instant, MissedTickBehavior, interval, sleep, sleep_until};
use uuid::Uuid;

use super::{
    live::{Live, LiveEvent},
    service::{GenerationService, Job, Owner, refit},
};
use crate::modules::{
    knowledge::service::remember_request,
    learning::{Recall, about_person},
    research::{
        Activity, Found, Report, Request, SourceRef, Step, StepState, evaluate,
        router::{self, Intent, Language},
        text::shorten,
    },
};

/// What was found before writing.
struct Prepared {
    found: Found,
    /// More instructions for the AI.
    extra: String,
    /// An answer learned earlier for the same question.
    reuse: Option<Recall>,
}

/// Under the lease, so research never needs a checkpoint of its own.
const RESEARCH_TIME: Duration = Duration::from_secs(45);
/// Room for the rules around the evidence.
const EVIDENCE_RULES_BYTES: usize = 1200;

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
            // Gemini on a free key may think for most of a minute before its
            // first word, and thinking sends no text.
            silence: Duration::from_secs(90),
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
    Gone,
    Broken,
}

impl From<ProviderError> for Failure {
    fn from(error: ProviderError) -> Self {
        match error {
            ProviderError::RateLimited => Self::Busy,
            ProviderError::InvalidRequest => Self::Refused,
            ProviderError::ModelNotFound => Self::Gone,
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
            Self::Provider(Failure::Gone) => Some("model_gone"),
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
            Self::Provider(Failure::Refused) => {
                "The AI company refused this message. Try another model."
            }
            Self::Provider(Failure::Gone) => {
                "Its company no longer offers this model, so it was removed. Pick another model."
            }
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

/// Shows each step live and keeps them for saving.
struct Tracker {
    live: Arc<Live>,
    activity: Mutex<Activity>,
}

impl Tracker {
    fn activity(&self) -> MutexGuard<'_, Activity> {
        self.activity.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Report for Tracker {
    fn step(&self, step: Step) {
        self.activity().upsert(step.clone());
        self.live.push(LiveEvent::Step(step));
    }

    fn sources(&self, sources: Vec<SourceRef>) {
        self.activity().sources.clone_from(&sources);
        self.live.push(LiveEvent::Sources { items: sources });
    }
}

pub async fn run(service: GenerationService, mut job: Job, live: Arc<Live>) {
    let tracker = Tracker {
        live: live.clone(),
        activity: Mutex::default(),
    };
    let mut answer = Answer::default();
    let prepared = tokio::select! {
        () = live.cancel.cancelled() => None,
        prepared = prepare(&service, &job, &tracker) => Some(prepared),
    };
    // Learned answers to note, or a new one to keep.
    let mut reused: Option<Uuid> = None;
    let mut keep: Option<Vec<SourceRef>> = None;
    let outcome = match prepared {
        None => stopped(&live),
        Some(_) if job.plan.intent == Intent::Identity => {
            let text = service.identity.answer(job.plan.language);
            give(&live, &tracker, &mut answer, text, "Answered who I am")
        }
        Some(Prepared {
            reuse: Some(recall),
            ..
        }) if recall.same => {
            tracker.sources(recall.sources.clone());
            reused = Some(recall.id);
            give(
                &live,
                &tracker,
                &mut answer,
                recall.answer,
                "Gave the answer it learned earlier",
            )
        }
        Some(Prepared { found, extra, .. }) => {
            job.request.system.push_str(&extra);
            tracker.step(Step::new(
                "write",
                StepState::Running,
                "Writing the answer",
                "",
            ));
            let outcome = produce(&service, &mut job, &live, &tracker, &mut answer).await;
            tracker.step(match outcome {
                Outcome::Finished(_) => Step::new("write", StepState::Done, "Wrote the answer", ""),
                Outcome::Cancelled => Step::new("write", StepState::Skipped, "Stopped", ""),
                _ => Step::new("write", StepState::Warning, "The answer stopped early", ""),
            });
            if matches!(outcome, Outcome::Finished(_)) && !found.sources.is_empty() {
                let (checked, cited, unsupported) = check(&job, &answer.text, &found);
                // A number no source has is likely made up: say so under the answer.
                if !unsupported.is_empty() {
                    let note = unsupported_note(&unsupported, job.plan.language);
                    answer.text.push_str(&note);
                    live.push(LiveEvent::Delta { text: note });
                }
                // Kept for everyone only when the answer mostly holds up, and not
                // from a small local model, which misreads evidence more often.
                // A follow-up means something only in its conversation.
                if job.plan.use_web
                    && !job.slow
                    && cited > 0
                    && unsupported.is_empty()
                    && !follows_up(&job)
                    && checked.items.len() <= 1
                {
                    keep = Some(found.sources.clone());
                }
                tracker.step(checked);
            }
            outcome
        }
    };
    if let Some(code) = outcome.error_code() {
        tracing::warn!(generation_id = %job.generation_id, code, "answer did not finish");
    }
    let activity = tracker.activity().clone();
    // Saved before the last event, so a reload shows the same thing.
    let mut saved = false;
    for attempt in 1..=5_u32 {
        match service.finish(&job, &answer, outcome, &activity).await {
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
    if saved {
        learn_later(&service, &job, &answer.text, reused, keep);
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

/// Gives an answer we already have, without the AI.
fn give(live: &Live, tracker: &Tracker, answer: &mut Answer, text: String, title: &str) -> Outcome {
    tracker.step(Step::new("write", StepState::Done, title, ""));
    answer.usage = Some(Usage::default());
    answer.text.clone_from(&text);
    live.push(LiveEvent::Delta { text });
    Outcome::Finished(Finish::Complete)
}

/// Saves what this answer taught, after it is shown.
fn learn_later(
    service: &GenerationService,
    job: &Job,
    answer: &str,
    reused: Option<Uuid>,
    keep: Option<Vec<SourceRef>>,
) {
    let Owner::User {
        assistant_message_id: message_id,
        ..
    } = job.owner
    else {
        return;
    };
    if reused.is_none() && keep.is_none() {
        return;
    }
    let learning = service.learning.clone();
    let (question, answer, plan) = (job.question.clone(), answer.to_owned(), job.plan);
    tokio::spawn(async move {
        let result = match (reused, keep) {
            (Some(id), _) => learning.used(message_id, id).await,
            (None, Some(sources)) => {
                learning
                    .keep(message_id, &question, &answer, &sources, plan)
                    .await
            }
            (None, None) => Ok(()),
        };
        if let Err(error) = result {
            tracing::warn!(%error, "what the answer taught could not be saved");
        }
    });
}

/// Keeps lasting facts the person tells about themselves.
async fn learn_about_person(
    service: &GenerationService,
    user_id: Uuid,
    question: &str,
    tracker: &Tracker,
) {
    let mut saved = Vec::new();
    for fact in about_person(question) {
        match service.knowledge.remember_once(user_id, &fact).await {
            Ok(true) => saved.push(fact),
            Ok(false) => {}
            Err(error) => tracing::warn!(%error, "a fact about the person could not be saved"),
        }
    }
    if !saved.is_empty() {
        tracker.step(
            Step::new(
                "learn",
                StepState::Done,
                "Learned something about you",
                shorten(&saved.join(" · "), 160),
            )
            .with_items(vec![
                "Saved to your memory. You can remove it in Settings.".to_owned(),
            ]),
        );
    }
}

/// Understands the question, then finds evidence.
async fn prepare(service: &GenerationService, job: &Job, tracker: &Tracker) -> Prepared {
    tracker.step(Step::new(
        "route",
        StepState::Done,
        "Understood the question",
        job.plan.describe(),
    ));
    let mut extra = String::new();
    let user_id = match job.owner {
        Owner::User { user_id, .. } => Some(user_id),
        Owner::Guest { .. } => None,
    };
    if let Some(user_id) = user_id {
        if let Some(fact) = remember_request(&job.question) {
            match service.knowledge.remember(user_id, &fact).await {
                Ok(_) => {
                    tracker.step(Step::new(
                        "memory",
                        StepState::Done,
                        "Saved to your memory",
                        shorten(&fact, 120),
                    ));
                    extra = format!(
                        "\n\nThis was just saved to the person's memory: \"{}\". Confirm it in \
                         one short sentence.",
                        fact.replace(['<', '>', '"'], " ")
                    );
                }
                Err(error) => {
                    tracing::warn!(%error, "memory could not be saved");
                    tracker.step(Step::new(
                        "memory",
                        StepState::Warning,
                        "Could not save to your memory",
                        "It may be full. Remove old items in Settings.",
                    ));
                }
            }
        } else {
            learn_about_person(service, user_id, &job.question, tracker).await;
        }
    }
    if job.evidence_bytes == 0 {
        return Prepared {
            found: Found::default(),
            extra,
            reuse: None,
        };
    }
    let mut known = match user_id {
        Some(user_id) => service
            .knowledge
            .items(user_id)
            .await
            .unwrap_or_else(|error| {
                tracing::warn!(%error, "saved knowledge could not be read");
                Vec::new()
            }),
        None => Vec::new(),
    };
    // Questions about the world may have been answered before.
    if job.plan.use_web {
        match service.learning.recall(&job.question, job.plan).await {
            // Asking the same again means the last answer did not help: look again.
            Ok(Some(recall)) if recall.same && !asked_before(job) && !follows_up(job) => {
                tracker.step(Step::new(
                    "recall",
                    StepState::Done,
                    "Found this in what it learned before",
                    format!("Asked before: {}", shorten(&recall.question, 100)),
                ));
                return Prepared {
                    found: Found::default(),
                    extra,
                    reuse: Some(recall),
                };
            }
            Ok(Some(recall)) => {
                tracker.step(Step::new(
                    "recall",
                    StepState::Done,
                    "Found related research it did before",
                    shorten(&recall.question, 100),
                ));
                known.push(recall.as_known());
            }
            Ok(None) => {}
            Err(error) => tracing::warn!(%error, "learned answers could not be read"),
        }
    }
    // Only an internet search needs the topic spelled out; memory is matched as asked.
    let searched = if job.plan.use_web {
        router::search_question(&job.question, &earlier_turns(job))
    } else {
        job.question.clone()
    };
    if searched != job.question {
        tracker.step(Step::new(
            "context",
            StepState::Done,
            "Used the conversation so far",
            shorten(&searched, 120),
        ));
    }
    let request = Request {
        question: &searched,
        plan: job.plan,
        known,
        budget_bytes: job.evidence_bytes.saturating_sub(EVIDENCE_RULES_BYTES),
        today: Utc::now().date_naive(),
    };
    let found = match tokio::time::timeout(RESEARCH_TIME, service.research.gather(request, tracker))
        .await
    {
        Ok(found) => found,
        Err(_) => {
            tracker.step(Step::new(
                "research",
                StepState::Warning,
                "Research took too long",
                "Answering without it",
            ));
            Found::default()
        }
    };
    extra.push_str(&found.prompt);
    // Without evidence a small model fills the gap from memory, such as a score
    // for a match it never saw.
    if job.plan.use_web
        && found.sources.is_empty()
        && (job.plan.needs_fresh || router::wants_numbers(&job.question))
    {
        extra.push_str(NOTHING_FOUND);
    }
    Prepared {
        found,
        extra,
        reuse: None,
    }
}

/// The quality check of a finished answer.
/// The earlier (question, answer) pairs of the conversation, newest first.
fn earlier_turns(job: &Job) -> Vec<(&str, &str)> {
    let messages = &job.request.messages;
    let before = &messages[..messages.len().saturating_sub(1)];
    let mut turns = Vec::new();
    let mut answer: Option<&str> = None;
    for message in before.iter().rev() {
        match (message.role, answer) {
            (Role::Assistant, _) => answer = Some(message.text.as_str()),
            (Role::User, Some(text)) => {
                turns.push((message.text.as_str(), text));
                answer = None;
            }
            (Role::User, None) => {}
        }
    }
    turns
}

/// True when the question leans on the turn before, as "and the 2nd one?" does.
fn follows_up(job: &Job) -> bool {
    router::search_question(&job.question, &earlier_turns(job)) != job.question
}

/// True when the person asked exactly this earlier in the conversation.
fn asked_before(job: &Job) -> bool {
    let wanted = job.question.trim().to_lowercase();
    let messages = &job.request.messages;
    messages[..messages.len().saturating_sub(1)]
        .iter()
        .any(|message| message.role == Role::User && message.text.trim().to_lowercase() == wanted)
}

/// The step to show, and how many sources the answer cites.
fn check(job: &Job, answer: &str, found: &Found) -> (Step, usize, Vec<String>) {
    // Numbers from earlier in the conversation are known too.
    let mut known = found.evidence.clone();
    for (question, earlier) in earlier_turns(job) {
        known.push('\n');
        known.push_str(question);
        known.push('\n');
        known.push_str(earlier);
    }
    let review = evaluate::review(
        &job.question,
        answer,
        found.sources.len(),
        &known,
        &found.disputed,
    );
    let cited = format!(
        "{} of {} sources cited",
        review.cited.min(found.sources.len()),
        found.sources.len()
    );
    let step = if review.notes.is_empty() {
        Step::new(
            "check",
            StepState::Done,
            "Checked the answer against the sources",
            format!("{cited} · no problems found"),
        )
    } else {
        Step::new(
            "check",
            StepState::Warning,
            format!(
                "Checked the answer: {} things to look at",
                review.notes.len()
            ),
            cited,
        )
        .with_items(review.notes)
    };
    (step, review.cited, review.unsupported)
}

const NOTHING_FOUND: &str = "\n\nThe internet search found nothing for the newest \
question just now. Do not give scores, results, dates, prices or names from memory: \
they may be wrong or old. Say in one short sentence that you could not find it right \
now and suggest asking again in a moment.";

/// Said under an answer whose numbers no source has, in the person's language.
fn unsupported_note(numbers: &[String], language: Language) -> String {
    let list = numbers.join(", ");
    match language {
        Language::Bangla => {
            format!("\n\n> ⚠️ উৎসগুলোতে {list} খুঁজে পাইনি, তাই এটি ভুল হতে পারে। একটু যাচাই করে নিন।")
        }
        Language::Banglish => format!(
            "\n\n> ⚠️ Source gulote {list} khuje paini, tai eta vul hote pare. Ektu check kore nin."
        ),
        Language::English => format!(
            "\n\n> ⚠️ I could not find {list} in the sources, so it may be wrong. Please check."
        ),
    }
}

async fn produce(
    service: &GenerationService,
    job: &mut Job,
    live: &Live,
    tracker: &Tracker,
    answer: &mut Answer,
) -> Outcome {
    let deadline = Instant::now() + service.times.total;
    let mut retried = false;
    // The model answering now; `job.model_id` keeps the one the person chose.
    let mut current = job.model_id;
    let mut tried = vec![current];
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
        // The company retired the model: hide it, so nobody picks it again.
        if error == ProviderError::ModelNotFound {
            let hidden = sqlx::query!(
                "UPDATE ai_models SET enabled = false WHERE id = $1",
                current
            )
            .execute(&service.pool)
            .await;
            if let Err(error) = hidden {
                tracing::warn!(%error, "a retired model could not be hidden");
            }
        }
        // Once text was shown, starting again would confuse people.
        if !answer.text.is_empty() {
            return Outcome::Provider(error.into());
        }
        // A short hiccup: the same model once more. Out of tokens or broken:
        // the next model at once.
        if error == ProviderError::Unavailable && !retried {
            retried = true;
            tokio::select! {
                () = live.cancel.cancelled() => return stopped(live),
                () = sleep(RETRY_WAIT) => {}
            }
            continue;
        }
        let fallback = match job.owner {
            Owner::User { user_id, .. } => {
                service.catalog.fallback(user_id, &tried, Utc::now()).await
            }
            Owner::Guest { .. } => {
                service
                    .catalog
                    .fallback_for_plan("free", &tried, Utc::now())
                    .await
            }
        };
        let Some((route, name)) = fallback else {
            return Outcome::Provider(error.into());
        };
        tracker.step(Step::new(
            &format!("switch-{}", tried.len()),
            StepState::Done,
            format!("Switched to {name}"),
            match error {
                ProviderError::RateLimited => "The last model ran out of tokens for now",
                _ => "The last model could not answer",
            },
        ));
        current = route.model_id;
        tried.push(current);
        retried = false;
        refit(&mut job.request, &route);
        job.chat = route.chat;
        job.slow = route.slow;
        job.price = route.price;
        // Its private data is saved with the answer: mark whose it is.
        if let Owner::User {
            assistant_message_id,
            ..
        } = job.owner
        {
            let marked = sqlx::query!(
                "UPDATE messages SET model_id = $1 WHERE id = $2",
                current,
                assistant_message_id
            )
            .execute(&service.pool)
            .await;
            if let Err(error) = marked {
                tracing::warn!(%error, "the answering model could not be saved");
            }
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
    if let Err(
        ProviderError::RateLimited
        | ProviderError::InvalidRequest
        | ProviderError::Auth
        | ProviderError::ModelNotFound,
    ) = &result
    {
        answer.may_cost = false;
    }
    result
}
