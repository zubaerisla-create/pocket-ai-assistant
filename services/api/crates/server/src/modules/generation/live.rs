//! Events of running answers, kept in memory so clients can reconnect.

use std::sync::{
    Mutex, MutexGuard, PoisonError,
    atomic::{AtomicBool, Ordering},
};

use serde::Serialize;
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::modules::research::{SourceRef, Step};

#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum LiveEvent {
    Started {
        generation_id: Uuid,
        user_message_id: Option<Uuid>,
        assistant_message_id: Option<Uuid>,
    },
    /// The whole text so far, for a client that missed the live events.
    Snapshot {
        text: String,
    },
    Delta {
        text: String,
    },
    /// A research step started or changed. Same `id`: replaces the older one.
    Step(Step),
    Sources {
        items: Vec<SourceRef>,
    },
    Completed {
        finish_reason: &'static str,
    },
    Cancelled {},
    Error {
        code: &'static str,
        message: &'static str,
        retryable: bool,
    },
}

impl LiveEvent {
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self {
            Self::Started { .. } => "started",
            Self::Snapshot { .. } => "snapshot",
            Self::Delta { .. } => "delta",
            Self::Step(_) => "step",
            Self::Sources { .. } => "sources",
            Self::Completed { .. } => "completed",
            Self::Cancelled {} => "cancelled",
            Self::Error { .. } => "error",
        }
    }

    #[must_use]
    pub fn is_last(&self) -> bool {
        matches!(
            self,
            Self::Completed { .. } | Self::Cancelled {} | Self::Error { .. }
        )
    }
}

pub struct Live {
    events: Mutex<Vec<LiveEvent>>,
    count: watch::Sender<usize>,
    pub cancel: CancellationToken,
    shutting_down: AtomicBool,
}

impl Live {
    #[must_use]
    pub fn new(first: LiveEvent) -> Self {
        Self {
            events: Mutex::new(vec![first]),
            count: watch::Sender::new(1),
            cancel: CancellationToken::new(),
            shutting_down: AtomicBool::new(false),
        }
    }

    pub fn push(&self, event: LiveEvent) {
        let mut events = self.lock();
        events.push(event);
        self.count.send_replace(events.len());
    }

    /// Events from number `seen` on.
    #[must_use]
    pub fn since(&self, seen: usize) -> Vec<LiveEvent> {
        self.lock().get(seen..).unwrap_or_default().to_vec()
    }

    #[must_use]
    pub fn subscribe(&self) -> watch::Receiver<usize> {
        self.count.subscribe()
    }

    pub fn stop_for_shutdown(&self) {
        self.shutting_down.store(true, Ordering::Release);
        self.cancel.cancel();
    }

    #[must_use]
    pub fn is_shutting_down(&self) -> bool {
        self.shutting_down.load(Ordering::Acquire)
    }

    fn lock(&self) -> MutexGuard<'_, Vec<LiveEvent>> {
        self.events.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
