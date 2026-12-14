//! Ephemeral server-owned messages. Never serialize this service into sessions.
use std::collections::BTreeMap;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

pub(crate) const MAX_TEXT_BYTES: usize = 64 * 1024;
pub(crate) const MAX_QUEUE_ITEMS: usize = 64;
pub(crate) const MAX_ITEMS: usize = 1024;
const TTL: Duration = Duration::from_secs(24 * 60 * 60);
const CONFIRM_TIMEOUT: Duration = Duration::from_secs(30);

type Confirmation = Receiver<std::io::Result<()>>;

use crate::api::schema::{MessageInfo, MessageState, QueueInfo};

struct Item {
    info: MessageInfo,
    created: Instant,
}
struct InFlight {
    id: String,
    since: Instant,
    confirmation: Confirmation,
}
struct Queue {
    pane: String,
    terminal: String,
    paused: bool,
    items: Vec<Item>,
    in_flight: Option<InFlight>,
    // Never send another message into the same stale Idle observation.
    last_submission_seq: Option<u64>,
}

#[derive(Default)]
pub(crate) struct MessageQueues {
    queues: BTreeMap<String, Queue>,
    next_id: u64,
}

pub(crate) struct Destination {
    pub terminal: String,
    pub idle_ready: bool,
    pub state_change_seq: u64,
}

impl MessageQueues {
    pub(crate) fn enqueue(
        &mut self,
        pane: &str,
        terminal: &str,
        text: String,
        now: Instant,
        created_at_ms: i64,
    ) -> Result<String, &'static str> {
        self.expire(now);
        if text.trim().is_empty()
            || text.len() > MAX_TEXT_BYTES
            || text
                .chars()
                .any(|c| c.is_control() && c != '\n' && c != '\t')
        {
            return Err("invalid queue text (1..65536 bytes; no terminal control characters)");
        }
        if self.queues.values().map(|q| q.items.len()).sum::<usize>() >= MAX_ITEMS {
            return Err("server queue item limit reached");
        }
        let existing = self
            .queues
            .iter()
            .find(|(_, q)| q.pane == pane && q.terminal == terminal)
            .map(|(id, _)| id.clone());
        if existing
            .as_ref()
            .is_some_and(|id| self.queues[id].items.len() >= MAX_QUEUE_ITEMS)
        {
            return Err("queue item limit reached");
        }
        self.next_id += 1;
        let id = existing.unwrap_or_else(|| format!("queue-{}", self.next_id));
        let queue = self.queues.entry(id.clone()).or_insert_with(|| Queue {
            pane: pane.into(),
            terminal: terminal.into(),
            paused: false,
            items: Vec::new(),
            in_flight: None,
            last_submission_seq: None,
        });
        queue.items.push(Item {
            info: MessageInfo {
                id: format!("message-{}", self.next_id),
                text,
                created_at_ms,
                state: MessageState::Queued,
            },
            created: now,
        });
        Ok(id)
    }

    pub(crate) fn list(&self, id: Option<&str>) -> Vec<QueueInfo> {
        self.queues
            .iter()
            .filter(|(key, _)| id.is_none_or(|id| id == key.as_str()))
            .map(|(id, q)| QueueInfo {
                id: id.clone(),
                pane_id: q.pane.clone(),
                terminal_id: q.terminal.clone(),
                paused: q.paused,
                items: q.items.iter().map(|i| i.info.clone()).collect(),
            })
            .collect()
    }

    pub(crate) fn pause(&mut self, id: &str, paused: bool) -> Result<(), &'static str> {
        self.queues.get_mut(id).ok_or("queue not found")?.paused = paused;
        Ok(())
    }

    pub(crate) fn cancel(&mut self, id: &str, item: &str) -> Result<(), &'static str> {
        let q = self.queues.get_mut(id).ok_or("queue not found")?;
        let i = q
            .items
            .iter_mut()
            .find(|i| i.info.id == item)
            .ok_or("item not found")?;
        if i.info.state != MessageState::Queued {
            return Err("only queued items can be cancelled");
        }
        finish(i, MessageState::Cancelled);
        Ok(())
    }

    pub(crate) fn active(&self) -> bool {
        !self.queues.is_empty()
    }

    pub(crate) fn expire(&mut self, now: Instant) {
        for q in self.queues.values_mut() {
            if let Some(flight) = &q.in_flight {
                let state = match flight.confirmation.try_recv() {
                    Ok(Ok(())) => Some(MessageState::Sent),
                    Ok(Err(_)) | Err(TryRecvError::Disconnected) => Some(MessageState::Failed),
                    Err(TryRecvError::Empty)
                        if now.saturating_duration_since(flight.since) >= CONFIRM_TIMEOUT =>
                    {
                        Some(MessageState::Failed)
                    }
                    Err(TryRecvError::Empty) => None,
                };
                if let Some(state) = state {
                    if let Some(i) = q.items.iter_mut().find(|i| i.info.id == flight.id) {
                        finish(i, state);
                    }
                    q.in_flight = None;
                }
            }
            q.items
                .retain(|i| now.saturating_duration_since(i.created) < TTL);
        }
        self.queues.retain(|_, q| !q.items.is_empty());
    }

    pub(crate) fn tick(
        &mut self,
        now: Instant,
        mut observe: impl FnMut(&str) -> Option<Destination>,
        mut prompt: impl FnMut(&str, String) -> Result<Confirmation, ()>,
    ) {
        self.expire(now);
        for q in self.queues.values_mut() {
            let destination = observe(&q.pane);
            let Some(d) = destination.filter(|d| d.terminal == q.terminal) else {
                for i in &mut q.items {
                    if matches!(i.info.state, MessageState::Queued | MessageState::Sending) {
                        finish(i, MessageState::Failed);
                    }
                }
                q.in_flight = None;
                continue;
            };
            if q.paused
                || q.in_flight.is_some()
                || !d.idle_ready
                || q.last_submission_seq == Some(d.state_change_seq)
            {
                continue;
            }
            let Some(i) = q
                .items
                .iter_mut()
                .find(|i| i.info.state == MessageState::Queued)
            else {
                continue;
            };
            i.info.state = MessageState::Sending;
            q.last_submission_seq = Some(d.state_change_seq);
            match prompt(&q.pane, std::mem::take(&mut i.info.text)) {
                Ok(confirmation) => {
                    q.in_flight = Some(InFlight {
                        id: i.info.id.clone(),
                        since: now,
                        confirmation,
                    })
                }
                Err(()) => finish(i, MessageState::Failed),
            }
        }
    }
}

fn finish(item: &mut Item, state: MessageState) {
    item.info.state = state;
    item.info.text.clear();
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ready(seq: u64) -> Option<Destination> {
        Some(Destination {
            terminal: "terminal".into(),
            idle_ready: true,
            state_change_seq: seq,
        })
    }

    #[test]
    fn queue_fifo_awaits_confirmation_and_fresh_idle() {
        let now = Instant::now();
        let mut q = MessageQueues::default();
        let id = q.enqueue("pane", "terminal", "one".into(), now, 0).unwrap();
        q.enqueue("pane", "terminal", "two".into(), now, 0).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let mut rx = Some(rx);
        let mut sent = Vec::new();
        q.tick(
            now,
            |_| ready(1),
            |_, text| {
                sent.push(text);
                Ok(rx.take().unwrap())
            },
        );
        q.tick(now, |_| ready(2), |_, _| panic!("sending blocks next item"));
        assert_eq!(q.list(Some(&id))[0].items[0].state, MessageState::Sending);
        tx.send(Ok(())).unwrap();
        q.tick(now, |_| ready(1), |_, _| panic!("stale Idle cannot drain"));
        assert_eq!(q.list(Some(&id))[0].items[0].state, MessageState::Sent);
        q.tick(
            now,
            |_| ready(3),
            |_, text| {
                sent.push(text);
                Err(())
            },
        );
        assert_eq!(sent, ["one", "two"]);
        assert!(q.list(Some(&id))[0].items.iter().all(|i| i.text.is_empty()));
    }

    #[test]
    fn queue_pause_cancel_readiness_and_destination() {
        let now = Instant::now();
        let mut q = MessageQueues::default();
        let id = q.enqueue("pane", "terminal", "one".into(), now, 0).unwrap();
        q.pause(&id, true).unwrap();
        q.tick(now, |_| ready(1), |_, _| panic!("paused"));
        q.pause(&id, false).unwrap();
        q.tick(
            now,
            |_| {
                Some(Destination {
                    idle_ready: false,
                    ..ready(1).unwrap()
                })
            },
            |_, _| panic!("not ready"),
        );
        let item = q.list(Some(&id))[0].items[0].id.clone();
        q.cancel(&id, &item).unwrap();
        assert!(q.cancel(&id, &item).is_err());
        q.tick(now, |_| ready(1), |_, _| panic!("cancelled"));
        q.enqueue("pane", "terminal", "two".into(), now, 0).unwrap();
        q.tick(
            now,
            |_| {
                Some(Destination {
                    terminal: "replacement".into(),
                    ..ready(1).unwrap()
                })
            },
            |_, _| panic!("replaced destination"),
        );
        let items = &q.list(Some(&id))[0].items;
        assert_eq!(items[0].state, MessageState::Cancelled);
        assert_eq!(items[1].state, MessageState::Failed);
    }

    #[test]
    fn queue_ttl_limits_and_restart() {
        let now = Instant::now();
        let mut q = MessageQueues::default();
        for text in ["".into(), "\u{1b}[A".into(), "x".repeat(MAX_TEXT_BYTES + 1)] {
            assert!(q.enqueue("pane", "terminal", text, now, 0).is_err());
        }
        for _ in 0..MAX_QUEUE_ITEMS {
            q.enqueue("pane", "terminal", "x".into(), now, 0).unwrap();
        }
        assert!(q.enqueue("pane", "terminal", "x".into(), now, 0).is_err());
        assert!(MessageQueues::default().list(None).is_empty());
        q.tick(now + TTL, |_| ready(1), |_, _| panic!("expired"));
        assert!(q.list(None).is_empty());
        for n in 0..MAX_ITEMS {
            q.enqueue(&format!("pane-{n}"), "terminal", "x".into(), now, 0)
                .unwrap();
        }
        assert!(q.enqueue("extra", "terminal", "x".into(), now, 0).is_err());
    }

    #[test]
    fn queue_lost_confirmation_never_resends() {
        let now = Instant::now();
        for disconnect in [true, false] {
            let mut q = MessageQueues::default();
            let id = q
                .enqueue("pane", "terminal", "secret".into(), now, 0)
                .unwrap();
            let (tx, rx) = std::sync::mpsc::channel();
            let mut rx = Some(rx);
            q.tick(now, |_| ready(1), |_, _| Ok(rx.take().unwrap()));
            assert!(q.cancel(&id, &q.list(Some(&id))[0].items[0].id).is_err());
            let _retained_sender = if disconnect {
                drop(tx);
                None
            } else {
                Some(tx)
            };
            q.tick(
                now + CONFIRM_TIMEOUT,
                |_| ready(2),
                |_, _| panic!("must never retry"),
            );
            assert_eq!(q.list(Some(&id))[0].items[0].state, MessageState::Failed);
            q.tick(
                now + CONFIRM_TIMEOUT * 2,
                |_| ready(3),
                |_, _| panic!("must never retry"),
            );
        }
    }

    #[test]
    fn queue_independent_destinations_progress_without_waiting() {
        let now = Instant::now();
        let mut q = MessageQueues::default();
        q.enqueue("one", "terminal", "first".into(), now, 0)
            .unwrap();
        q.enqueue("two", "terminal", "second".into(), now, 0)
            .unwrap();
        let mut senders = Vec::new();
        let mut sent = Vec::new();
        q.tick(
            now,
            |_| ready(1),
            |pane, _| {
                let (tx, rx) = std::sync::mpsc::channel();
                senders.push(tx);
                sent.push(pane.to_owned());
                Ok(rx)
            },
        );
        assert_eq!(sent.len(), 2);
        senders[1].send(Ok(())).unwrap();
        q.tick(now, |_| ready(2), |_, _| panic!());
        assert_eq!(q.list(None)[0].items[0].state, MessageState::Sending);
        assert_eq!(q.list(None)[1].items[0].state, MessageState::Sent);
    }

    #[test]
    fn queue_accepts_explicit_text() {
        let mut queues = MessageQueues::default();
        assert!(queues
            .enqueue("pane", "terminal", "hello".into(), Instant::now(), 0)
            .is_ok());
    }
}
