//! `attachment.stage`: stages an uploaded image through the shared clipboard
//! image staging and formats the prompt text per `[attachments]`.

use base64::Engine as _;

use crate::api::schema::{AttachmentInfo, AttachmentStageParams, ResponseResult};
use crate::app::App;
use crate::server::attachment_paste::format_paste_path;
use crate::server::clipboard_image::{stage_attachment, AttachmentError, MAX_STAGED_IMAGE_BYTES};

use super::responses::{encode_error, encode_success};

impl App {
    pub(crate) fn apply_attachments_config(&mut self, config: &crate::config::Config) {
        self.attachments_config = config.attachments.clone();
    }

    pub(super) fn handle_attachment_stage(
        &mut self,
        id: String,
        params: AttachmentStageParams,
    ) -> String {
        let workspace_root = match params.workspace_id.as_deref() {
            None => None,
            Some(workspace_id) => match self
                .parse_workspace_id(workspace_id)
                .and_then(|index| self.state.workspaces.get(index))
            {
                Some(workspace) => Some(workspace.identity_cwd.clone()),
                None => {
                    return encode_error(
                        id,
                        "workspace_not_found",
                        format!("workspace {workspace_id} not found"),
                    )
                }
            },
        };
        // Reject on the encoded length first so an oversized upload is never decoded.
        if params.data_base64.len() > MAX_STAGED_IMAGE_BYTES.div_ceil(3) * 4 {
            return too_large(id, None, MAX_STAGED_IMAGE_BYTES);
        }
        let Ok(data) = base64::engine::general_purpose::STANDARD.decode(&params.data_base64) else {
            return encode_error(
                id,
                "invalid_attachment_data",
                "attachment data is not valid base64",
            );
        };
        let staged = match stage_attachment(&params.message_id, &params.name, &data) {
            Ok(staged) => staged,
            Err(AttachmentError::TooLarge { bytes, max }) => {
                return too_large(id, Some(bytes), max)
            }
            Err(AttachmentError::UnsupportedType) => {
                return encode_error(
                    id,
                    "attachment_unsupported_type",
                    "attachment is not a supported image (PNG, JPEG, GIF, WebP or BMP)",
                )
            }
            Err(AttachmentError::TooManyInMessage { max }) => {
                return encode_error(
                    id,
                    "too_many_attachments",
                    format!("a message accepts at most {max} attachments"),
                )
            }
            Err(AttachmentError::StorageQuotaExceeded) => {
                return encode_error(
                    id,
                    "attachment_storage_full",
                    "attachment staging storage is full; try again later",
                )
            }
            Err(AttachmentError::InvalidMessageId) => {
                return encode_error(
                    id,
                    "invalid_message_id",
                    "message_id must be 1-64 ASCII letters, digits or underscores",
                )
            }
            Err(AttachmentError::Io(err)) => {
                return encode_error(id, "attachment_stage_failed", err.to_string())
            }
        };
        let options = self.attachments_config.paste_for(params.agent.as_deref());
        let paste_text = match format_paste_path(&staged.path, workspace_root.as_deref(), &options)
        {
            Ok(text) => text,
            Err(err) => {
                crate::server::clipboard_image::remove_files(vec![staged.path]);
                return encode_error(id, "attachment_path_unpasteable", err.to_string());
            }
        };
        encode_success(
            id,
            ResponseResult::AttachmentStaged {
                attachment: AttachmentInfo {
                    path: staged.path.to_string_lossy().into_owned(),
                    file_name: staged.file_name,
                    media_type: staged.media_type.into(),
                    bytes: staged.bytes as u64,
                    staged_in_message: staged.staged_in_message as u32,
                    paste_text,
                },
            },
        )
    }
}

fn too_large(id: String, bytes: Option<usize>, max: usize) -> String {
    let limit = max / (1024 * 1024);
    let message = match bytes {
        Some(bytes) => format!("attachment is {bytes} bytes; the limit is {limit} MiB per image"),
        None => format!("attachment exceeds the {limit} MiB per-image limit"),
    };
    encode_error(id, "attachment_too_large", message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::schema::{Method, Request};
    use crate::app::AppPolicy;
    use crate::config::Config;
    use serde_json::Value;
    use std::path::{Path, PathBuf};

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

    fn app_with_workspace(root: &Path, config: &Config) -> App {
        let (_tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let mut app = App::new(
            config,
            AppPolicy::TEST,
            None,
            rx,
            crate::api::EventHub::default(),
        );
        let mut workspace = crate::workspace::Workspace::test_new("ws");
        workspace.identity_cwd = root.to_path_buf();
        app.state.workspaces = vec![workspace];
        app
    }

    fn stage(app: &mut App, params: AttachmentStageParams) -> Value {
        let response = app.handle_api_request(Request {
            id: "r1".into(),
            method: Method::AttachmentStage(params),
        });
        serde_json::from_str(&response).unwrap()
    }

    fn params(message: &str, name: &str, data: &[u8]) -> AttachmentStageParams {
        AttachmentStageParams {
            message_id: message.into(),
            name: name.into(),
            data_base64: base64::engine::general_purpose::STANDARD.encode(data),
            workspace_id: None,
            agent: None,
        }
    }

    fn unique(tag: &str) -> String {
        format!(
            "{tag}{}x{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        )
    }

    fn cleanup(value: &Value) {
        if let Some(path) = value["result"]["attachment"]["path"].as_str() {
            let _ = std::fs::remove_file(path);
        }
    }

    #[test]
    fn stage_returns_private_file_with_absolute_at_path_when_workspace_is_elsewhere() {
        let mut app = app_with_workspace(Path::new("/nonexistent-ws-root"), &Config::default());
        let mut p = params(&unique("a"), "shot one.PNG", PNG);
        p.workspace_id = Some("1".into());
        let value = stage(&mut app, p);
        let info = &value["result"]["attachment"];
        assert_eq!(value["result"]["type"], "attachment_staged", "{value}");
        let path = PathBuf::from(info["path"].as_str().unwrap());
        assert_eq!(std::fs::read(&path).unwrap(), PNG);
        assert_eq!(info["media_type"], "image/png");
        assert_eq!(info["bytes"], PNG.len());
        assert_eq!(info["staged_in_message"], 1);
        let escaped = info["path"].as_str().unwrap().replace(' ', "\\ ");
        assert_eq!(info["paste_text"], format!("@{escaped}"));
        assert!(path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .contains("shot_one"));
        cleanup(&value);
    }

    #[test]
    fn paste_text_is_relative_to_the_workspace_and_follows_agent_config() {
        let staging_parent = std::env::temp_dir();
        let config: Config = toml::from_str(
            "[attachments]\nprefix = '@'\n[attachments.agents.codex]\nprefix = ''\nquote = true\n[attachments.agents.pi]\nabsolute = true\n",
        )
        .unwrap();
        // Workspace root is the temp dir that contains the staging directory.
        let mut app = app_with_workspace(&staging_parent, &config);
        let message = unique("b");

        let mut default = params(&message, "a.png", PNG);
        default.workspace_id = Some("1".into());
        let value = stage(&mut app, default);
        let text = value["result"]["attachment"]["paste_text"]
            .as_str()
            .unwrap();
        assert!(text.starts_with("@mercury-clipboard-images-"), "{text}");
        assert!(!text.contains(staging_parent.to_str().unwrap()), "{text}");
        cleanup(&value);

        let mut codex = params(&message, "a.png", PNG);
        codex.workspace_id = Some("1".into());
        codex.agent = Some("codex".into());
        let value = stage(&mut app, codex);
        let text = value["result"]["attachment"]["paste_text"]
            .as_str()
            .unwrap();
        assert!(
            text.starts_with("\"mercury-clipboard-images-") && text.ends_with('"'),
            "{text}"
        );
        cleanup(&value);

        let mut pi = params(&message, "a.png", PNG);
        pi.workspace_id = Some("1".into());
        pi.agent = Some("pi".into());
        let value = stage(&mut app, pi);
        let text = value["result"]["attachment"]["paste_text"]
            .as_str()
            .unwrap();
        assert!(
            text.starts_with(&format!("@{}", staging_parent.to_str().unwrap())),
            "{text}"
        );
        cleanup(&value);
    }

    #[test]
    fn without_workspace_the_path_is_absolute() {
        let mut app = app_with_workspace(&std::env::temp_dir(), &Config::default());
        let value = stage(&mut app, params(&unique("c"), "a.png", PNG));
        let info = &value["result"]["attachment"];
        assert_eq!(
            info["paste_text"],
            format!("@{}", info["path"].as_str().unwrap())
        );
        cleanup(&value);
    }

    #[test]
    fn rejects_bad_input_with_specific_error_codes() {
        let mut app = app_with_workspace(&std::env::temp_dir(), &Config::default());
        let code = |value: &Value| {
            value["error"]["code"]
                .as_str()
                .unwrap_or_default()
                .to_string()
        };

        let value = stage(
            &mut app,
            params(&unique("d"), "a.png", b"#!/bin/sh\necho hi\n"),
        );
        assert_eq!(code(&value), "attachment_unsupported_type", "{value}");

        let mut bad = params(&unique("d"), "a.png", PNG);
        bad.data_base64 = "***not base64***".into();
        assert_eq!(code(&stage(&mut app, bad)), "invalid_attachment_data");

        assert_eq!(
            code(&stage(&mut app, params("bad id", "a.png", PNG))),
            "invalid_message_id"
        );

        let mut missing = params(&unique("d"), "a.png", PNG);
        missing.workspace_id = Some("w_nope".into());
        assert_eq!(code(&stage(&mut app, missing)), "workspace_not_found");
    }

    #[test]
    fn oversized_attachment_is_refused_with_a_clear_message_before_decoding() {
        let mut app = app_with_workspace(&std::env::temp_dir(), &Config::default());
        let mut data = PNG.to_vec();
        data.resize(16 * 1024 * 1024 + 1, 0);
        let value = stage(&mut app, params(&unique("e"), "big.png", &data));
        assert_eq!(value["error"]["code"], "attachment_too_large", "{value}");
        let message = value["error"]["message"].as_str().unwrap();
        assert!(message.contains("16 MiB"), "{message}");

        // Garbage far above the limit is refused on length alone.
        let mut huge = params(&unique("e"), "big.png", PNG);
        huge.data_base64 = "A".repeat(30 * 1024 * 1024);
        assert_eq!(
            stage(&mut app, huge)["error"]["code"],
            "attachment_too_large"
        );
    }

    #[test]
    fn twenty_one_attachments_in_one_message_fail_on_the_21st() {
        let mut app = app_with_workspace(&std::env::temp_dir(), &Config::default());
        let message = unique("f");
        let mut staged = Vec::new();
        for _ in 0..20 {
            let value = stage(&mut app, params(&message, "a.png", PNG));
            assert_eq!(value["result"]["type"], "attachment_staged", "{value}");
            staged.push(value);
        }
        let value = stage(&mut app, params(&message, "a.png", PNG));
        assert_eq!(value["error"]["code"], "too_many_attachments", "{value}");
        assert!(value["error"]["message"].as_str().unwrap().contains("20"));
        staged.iter().for_each(cleanup);
    }

    #[test]
    fn reload_config_applies_attachment_paste_settings() {
        let mut app = app_with_workspace(&std::env::temp_dir(), &Config::default());
        assert_eq!(app.attachments_config, Default::default());
        let config: Config = toml::from_str("[attachments]\nprefix = '#'").unwrap();
        app.apply_attachments_config(&config);
        assert_eq!(app.attachments_config.paste.prefix, "#");
    }
}
