//! Install-local prerequisites for reliable conversation restoration. This does
//! not execute agents, authenticate, select conversations or enable inference.
use super::{
    command::hook_command,
    config_file,
    env::{claude_dir, codex_dir},
    registry,
};
use crate::{api::schema::IntegrationTarget, config::SessionConfig};
use std::{
    fs, io,
    path::{Path, PathBuf},
};
const DISABLED: &str = ".mercury-session-restore-disabled";
fn home(target: IntegrationTarget) -> io::Result<Option<PathBuf>> {
    match target {
        IntegrationTarget::Claude => claude_dir().map(Some),
        IntegrationTarget::Codex => codex_dir().map(Some),
        _ => Ok(None),
    }
}
pub(super) fn set_disabled(target: IntegrationTarget, disabled: bool) -> io::Result<()> {
    let Some(root) = home(target)? else {
        return Ok(());
    };
    let marker = root.join(DISABLED);
    if !disabled {
        return match fs::remove_file(marker) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        };
    }
    fs::create_dir_all(&root)?;
    if let Ok(metadata) = fs::symlink_metadata(&marker) {
        if !metadata.is_file() || metadata.file_type().is_symlink() {
            return Err(io::Error::other("unsafe session-restore preference"));
        }
    }
    config_file::write_config(
        &marker,
        "Automatic session-restore integration disabled by explicit uninstall.\n",
    )
}
fn disabled(target: IntegrationTarget) -> io::Result<bool> {
    let root = home(target)?.ok_or_else(|| io::Error::other("unsupported restore integration"))?;
    match fs::symlink_metadata(root.join(DISABLED)) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}
fn asset(target: IntegrationTarget) -> &'static str {
    match target {
        IntegrationTarget::Claude => super::CLAUDE_HOOK_ASSET,
        IntegrationTarget::Codex => super::CODEX_HOOK_ASSET,
        _ => "",
    }
}
fn hook_path(target: IntegrationTarget, root: &Path) -> PathBuf {
    match target {
        IntegrationTarget::Claude => root.join("hooks").join(super::CLAUDE_HOOK_INSTALL_NAME),
        _ => root.join(super::CODEX_HOOK_INSTALL_NAME),
    }
}
/// Effective global registration, rather than just the version marker on disk.
pub(super) fn registration_current(target: IntegrationTarget, path: &Path) -> bool {
    let result = (|| -> Option<bool> {
        let root = if target == IntegrationTarget::Claude {
            path.parent()?.parent()?
        } else {
            path.parent()?
        };
        let settings = root.join(if target == IntegrationTarget::Claude {
            "settings.json"
        } else {
            "hooks.json"
        });
        let content = fs::read_to_string(&settings).ok()?;
        if content.len() > 1024 * 1024 {
            return Some(false);
        }
        let current: serde_json::Value = serde_json::from_str(&content).ok()?;
        if target == IntegrationTarget::Claude {
            let desired = super::claude_settings::install(&content, &settings, path).ok()?;
            Some(serde_json::from_str::<serde_json::Value>(&desired).ok()? == current)
        } else {
            let config: toml::Value =
                toml::from_str(&fs::read_to_string(root.join("config.toml")).ok()?).ok()?;
            if config.get("features")?.get("hooks")?.as_bool() != Some(true) {
                return Some(false);
            }
            let command = hook_command(path, Some("session"));
            Some(
                current["hooks"]["SessionStart"]
                    .as_array()?
                    .iter()
                    .any(|entry| {
                        entry.get("matcher").is_none()
                            && entry["hooks"].as_array().is_some_and(|hooks| {
                                hooks.iter().any(|hook| {
                                    hook["type"] == "command"
                                        && hook["command"].as_str() == Some(&command)
                                })
                            })
                    }),
            )
        }
    })();
    result.unwrap_or(false)
}
fn prepare(target: IntegrationTarget) -> io::Result<bool> {
    let root = home(target)?.ok_or_else(|| io::Error::other("unsupported restore integration"))?;
    if target == IntegrationTarget::Codex {
        match fs::read_to_string(root.join("config.toml")) {
            Ok(content) => {
                toml::from_str::<toml::Value>(&content).map_err(|_| {
                    io::Error::other("invalid Codex config.toml; repair TOML before retrying")
                })?;
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    let hook = hook_path(target, &root);
    if let Ok(metadata) = fs::symlink_metadata(&hook) {
        if !metadata.is_file() || metadata.file_type().is_symlink() {
            return Err(io::Error::other("managed hook must be a regular file"));
        }
        config_file::check_config_target(&hook)?;
        let current = fs::read_to_string(&hook)?;
        if current == asset(target) && registration_current(target, &hook) {
            return Ok(false);
        }
        let marker = format!(
            "MERCURY_INTEGRATION_ID={}",
            registry::integration_target_label(target)
        );
        if !current.contains(&marker) {
            return Err(io::Error::other("hook path contains an unmanaged file; install integration explicitly after reviewing it"));
        }
    }
    fs::create_dir_all(&root)?;
    if target == IntegrationTarget::Claude {
        super::targets::install_claude_hooks(false)?;
    } else {
        super::install_target(target)?;
    }
    if !registration_current(target, &hook) {
        return Err(io::Error::other(
            "session-start hook registration is incomplete",
        ));
    }
    Ok(true)
}
/// Startup only. Warnings are also sent to the existing client diagnostic bar.
pub(crate) fn ensure(config: &SessionConfig) -> Vec<String> {
    if !config.resume_agents_on_restore || !config.auto_install_agent_integrations {
        return vec![];
    }
    let mut warnings = Vec::new();
    for target in [IntegrationTarget::Claude, IntegrationTarget::Codex] {
        if !registry::integration_target_available(target) {
            continue;
        }
        let label = registry::integration_target_label(target);
        let result = (|| {
            if disabled(target)? {
                return Ok(false);
            }
            #[cfg(unix)]
            if !registry::command_available("python3") || !registry::command_available("bash") {
                return Err(io::Error::other(
                    "python3 and bash are required for the session-start hook",
                ));
            }
            prepare(target)
        })();
        match result {
            Ok(true) => tracing::info!(agent = label, "prepared conversation-restore integration"),
            Ok(false) => {}
            Err(error) => {
                tracing::warn!(agent=label,%error,"conversation-restore setup failed");
                let detail: String = error
                    .to_string()
                    .chars()
                    .filter(|ch| !ch.is_control())
                    .take(200)
                    .collect();
                warnings.push(format!(
                    "{label} session restore unavailable: {detail}; run mercury integration install {label}"
                ));
            }
        }
    }
    warnings
}

#[cfg(test)]
mod tests;
