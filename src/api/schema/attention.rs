use serde::{Deserialize, Serialize};

/// `attention.mark_seen`: marks the current completions as seen in the server's
/// in-memory "seen" store. Exactly one of `pane_id` or `all = true`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, Default)]
pub struct AttentionMarkSeenParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pane_id: Option<String>,
    #[serde(default, skip_serializing_if = "super::is_false")]
    pub all: bool,
    /// Acknowledge only the completion actually displayed, not a newer one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completion_seq: Option<u64>,
}
