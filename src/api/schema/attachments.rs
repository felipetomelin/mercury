use serde::{Deserialize, Serialize};

/// `attachment.stage`: stages one image of a message in the private staging
/// directory shared with clipboard-image paste (24 h retention) and returns the
/// text to paste into the agent prompt.
///
/// Limits: 16 MiB per image, 20 attachments per `message_id`. The type is
/// detected from the bytes; `name` only seeds a sanitized file name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AttachmentStageParams {
    /// Groups attachments of one message (the 20-file limit applies per id).
    /// ASCII letters, digits and `_`, at most 64 characters.
    pub message_id: String,
    /// Client-side file name, used only as a hint for the staged file name.
    pub name: String,
    /// Standard base64 of the file bytes.
    pub data_base64: String,
    /// Workspace whose root the pasted path is made relative to. When absent
    /// the path is pasted absolute.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_id: Option<String>,
    /// Agent name selecting the `[attachments.agents.<name>]` paste options.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AttachmentInfo {
    /// Absolute path of the staged file.
    pub path: String,
    pub file_name: String,
    pub media_type: String,
    pub bytes: u64,
    /// Attachments of this message staged so far, including this one.
    pub staged_in_message: u32,
    /// Exactly what to insert into the prompt, formatted per `[attachments]`.
    pub paste_text: String,
}
