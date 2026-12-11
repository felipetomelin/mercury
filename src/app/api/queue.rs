#[cfg(test)]
mod tests;

use std::time::{Duration, Instant};

use super::responses::{encode_error, encode_error_body, encode_success};
use crate::api::schema::{
    AgentPromptParams, AgentStatus, Method, QueueEnqueueParams, ResponseResult,
};
use crate::app::message_queue::Destination;
use crate::app::App;

impl App {
    pub(super) fn handle_queue_enqueue(
        &mut self,
        id: String,
        params: QueueEnqueueParams,
    ) -> String {
        let resolved = match self.resolve_agent_target(&params.target) {
            Ok(resolved) => resolved,
            Err(error) => return encode_error_body(id, self.agent_target_error_body(error)),
        };
        if params
            .expected_terminal_id
            .as_ref()
            .is_some_and(|expected| expected != &resolved.terminal_id)
        {
            return encode_error(
                id,
                "queue_target_changed",
                "queue target changed; refresh before enqueue",
            );
        }
        let Some(pane) = self.public_pane_id(resolved.ws_idx, resolved.pane_id) else {
            return encode_error(id, "queue_target_missing", "queue target missing");
        };
        let now = Instant::now();
        let created_at_ms =
            (time::OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000) as i64;
        match self.message_queues.enqueue(
            &pane,
            &resolved.terminal_id,
            params.text,
            now,
            created_at_ms,
        ) {
            Ok(queue_id) => encode_success(
                id,
                ResponseResult::QueueList {
                    queues: self.message_queues.list(Some(&queue_id)),
                },
            ),
            Err(error) => encode_error(id, "queue_rejected", error),
        }
    }

    pub(super) fn handle_queue(&mut self, id: String, method: Method) -> String {
        self.message_queues.expire(Instant::now());
        let result = match method {
            Method::QueueList(params) => {
                return encode_success(
                    id,
                    ResponseResult::QueueList {
                        queues: self.message_queues.list(params.queue_id.as_deref()),
                    },
                )
            }
            Method::QueuePause(params) => self.message_queues.pause(&params.queue_id, true),
            Method::QueueResume(params) => self.message_queues.pause(&params.queue_id, false),
            Method::QueueCancel(params) => self
                .message_queues
                .cancel(&params.queue_id, &params.item_id),
            _ => unreachable!("queue-only handler"),
        };
        match result {
            Ok(()) => encode_success(id, ResponseResult::Ok {}),
            Err(error) => encode_error(id, "queue_rejected", error),
        }
    }

    pub(crate) fn message_queue_deadline(&self, now: Instant) -> Option<Instant> {
        self.message_queues
            .active()
            .then(|| now + Duration::from_millis(100))
    }

    pub(crate) fn dispatch_message_queues(&mut self, now: Instant) {
        if !self.message_queues.active() {
            return;
        }
        let agents = self.collect_agent_infos();
        let mut queues = std::mem::take(&mut self.message_queues);
        queues.tick(
            now,
            |pane| {
                agents
                    .iter()
                    .find(|a| a.pane_id == pane)
                    .map(|a| Destination {
                        terminal: a.terminal_id.clone(),
                        idle_ready: a.agent_status == AgentStatus::Idle
                            && a.interactive_ready
                            && !a.launch_pending,
                        state_change_seq: a.state_change_seq,
                    })
            },
            |pane, text| {
                self.queue_agent_prompt(
                    "queue:prompt".into(),
                    AgentPromptParams {
                        target: pane.into(),
                        text,
                        wait: None,
                    },
                )
                .map(|(_, _, confirmation)| confirmation)
                .map_err(|_| ())
            },
        );
        self.message_queues = queues;
    }
}
