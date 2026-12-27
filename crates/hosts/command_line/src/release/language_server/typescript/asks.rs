//! The requests this server itself sends the checker, beside those it hands on from the editor.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

use serde_json::value::RawValue;
use tokio::sync::{mpsc, oneshot};

use crate::release::language_server::rpc::{Id, Message};

#[derive(Default)]
pub(super) struct Asks {
    /// Where the answer to each request goes, by its id.
    waiting: Mutex<HashMap<Id, oneshot::Sender<Message>>>,
    asked: AtomicU64,
}

impl Asks {
    /// The checker's `answer`, unless it answers a request of this server, which takes it.
    pub(super) fn answered(&self, answer: Message) -> Option<Message> {
        let waiting = (answer.id.as_ref()).and_then(|id| {
            (self.waiting.lock().unwrap_or_else(PoisonError::into_inner)).remove(id)
        });
        match waiting {
            Some(waiting) => {
                drop(waiting.send(answer));
                None
            }
            None => Some(answer),
        }
    }

    /// Asks the checker for `method` with `parameters`.
    pub(super) fn ask(
        &self,
        method: &'static str,
        parameters: Option<Box<RawValue>>,
        checker: &mpsc::UnboundedSender<Message>,
    ) -> oneshot::Receiver<Message> {
        let id = Id::String(format!(
            "rsvelte/{}",
            self.asked.fetch_add(1, Ordering::Relaxed)
        ));
        let (answer, answered) = oneshot::channel();
        (self.waiting.lock().unwrap_or_else(PoisonError::into_inner)).insert(id.clone(), answer);
        let mut request = Message::notification(method, parameters);
        request.id = Some(id);
        drop(checker.send(request));
        answered
    }
}
