//! `[voice]`: local dictation. Off by default; the model is never bundled or
//! downloaded, so the paths below come only from the user's config.

use std::path::{Path, PathBuf};

use serde::{de, Deserialize, Deserializer};

use super::io::resolve_config_relative_path;

const MAX_PROMPT_CHARS: usize = 1000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceConfig {
    pub enabled: bool,
    /// Whisper model file (ggml). Required before dictation can start.
    pub model_path: Option<PathBuf>,
    /// `whisper-cli` binary. When unset, `whisper-cli` is looked up in `PATH`.
    pub whisper_cli_path: Option<PathBuf>,
    /// Spoken language passed to the engine, e.g. `pt`, or `auto`.
    pub language: String,
    /// Optional generic vocabulary hint (project terms, tools, file names).
    pub prompt: Option<String>,
}

impl Default for VoiceConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            model_path: None,
            whisper_cli_path: None,
            language: "pt".into(),
            prompt: None,
        }
    }
}

impl VoiceConfig {
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn resolved_model_path(&self) -> Option<PathBuf> {
        self.model_path
            .as_deref()
            .map(|path| resolve_config_relative_path(Path::new(path)))
    }

    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn resolved_whisper_cli_path(&self) -> Option<PathBuf> {
        self.whisper_cli_path
            .as_deref()
            .map(|path| resolve_config_relative_path(Path::new(path)))
    }

    fn validate(&self) -> Result<(), &'static str> {
        let language_ok = !self.language.is_empty()
            && self.language.len() <= 16
            // Never let a value be read as an option by whisper-cli.
            && self.language.starts_with(|c: char| c.is_ascii_alphanumeric())
            && self
                .language
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
        if !language_ok {
            return Err("voice.language must be a short language code such as pt or auto");
        }
        if let Some(prompt) = &self.prompt {
            if prompt.chars().count() > MAX_PROMPT_CHARS || prompt.chars().any(char::is_control) {
                return Err("voice.prompt must be single-line text up to 1000 characters");
            }
        }
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawVoiceConfig {
    enabled: bool,
    model_path: Option<PathBuf>,
    whisper_cli_path: Option<PathBuf>,
    language: String,
    prompt: Option<String>,
}

impl Default for RawVoiceConfig {
    fn default() -> Self {
        let config = VoiceConfig::default();
        Self {
            enabled: config.enabled,
            model_path: config.model_path,
            whisper_cli_path: config.whisper_cli_path,
            language: config.language,
            prompt: config.prompt,
        }
    }
}

impl<'de> Deserialize<'de> for VoiceConfig {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = RawVoiceConfig::deserialize(deserializer)?;
        let config = Self {
            enabled: raw.enabled,
            model_path: raw.model_path,
            whisper_cli_path: raw.whisper_cli_path,
            language: raw.language,
            prompt: raw.prompt.filter(|prompt| !prompt.trim().is_empty()),
        };
        config.validate().map_err(de::Error::custom)?;
        Ok(config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<VoiceConfig, toml::de::Error> {
        toml::from_str(text)
    }

    #[test]
    fn dictation_is_off_by_default_with_no_model() {
        let config = VoiceConfig::default();
        assert!(!config.enabled);
        assert_eq!(config.model_path, None);
        assert_eq!(config.language, "pt");
        assert_eq!(parse("").unwrap(), config);
    }

    #[test]
    fn parses_paths_language_and_prompt() {
        let config = parse(
            "enabled = true\nmodel_path = '/m/ggml.bin'\nwhisper_cli_path = '/b/whisper-cli'\nlanguage = 'en'\nprompt = 'cargo, clippy'",
        )
        .unwrap();
        assert!(config.enabled);
        assert_eq!(config.model_path, Some("/m/ggml.bin".into()));
        assert_eq!(config.whisper_cli_path, Some("/b/whisper-cli".into()));
        assert_eq!(config.language, "en");
        assert_eq!(config.prompt.as_deref(), Some("cargo, clippy"));
        assert_eq!(config.resolved_model_path(), Some("/m/ggml.bin".into()));
    }

    #[test]
    fn rejects_unknown_keys_and_unsafe_values() {
        assert!(parse("model = 'x'").is_err());
        assert!(parse("language = '--help'").is_err());
        assert!(parse("language = ''").is_err());
        assert!(parse("prompt = \"a\\nb\"").is_err());
        assert!(parse(&format!("prompt = '{}'", "a".repeat(1001))).is_err());
        assert_eq!(parse("prompt = '   '").unwrap().prompt, None);
    }
}
