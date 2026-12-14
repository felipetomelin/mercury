//! Attachment paste settings: the single place that decides how a staged
//! attachment path is written into an agent prompt (see ADR 0005).

use std::collections::BTreeMap;

use serde::{de, Deserialize, Deserializer};

/// How a staged path is written into the prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PastePathConfig {
    /// Always paste the absolute path instead of one relative to the workspace.
    pub absolute: bool,
    /// Wrap the path in double quotes instead of backslash-escaping it.
    pub quote: bool,
    /// Text written right before the path, e.g. `@`. May be empty.
    pub prefix: String,
}

impl Default for PastePathConfig {
    fn default() -> Self {
        Self {
            absolute: false,
            quote: false,
            prefix: "@".into(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct PastePathOverride {
    absolute: Option<bool>,
    quote: Option<bool>,
    #[serde(default, deserialize_with = "deserialize_optional_prefix")]
    prefix: Option<String>,
}

/// `[attachments]`: defaults plus per-agent overrides, keyed by agent name
/// (case-insensitive), e.g. `[attachments.agents.codex]`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AttachmentsConfig {
    pub paste: PastePathConfig,
    agents: BTreeMap<String, PastePathOverride>,
}

impl AttachmentsConfig {
    /// Effective paste options for `agent`; unknown or absent agents get the defaults.
    pub fn paste_for(&self, agent: Option<&str>) -> PastePathConfig {
        let mut effective = self.paste.clone();
        let Some(over) = agent.and_then(|name| self.agents.get(&name.to_ascii_lowercase())) else {
            return effective;
        };
        if let Some(absolute) = over.absolute {
            effective.absolute = absolute;
        }
        if let Some(quote) = over.quote {
            effective.quote = quote;
        }
        if let Some(prefix) = &over.prefix {
            effective.prefix = prefix.clone();
        }
        effective
    }
}

const MAX_PREFIX_CHARS: usize = 8;

fn validate_prefix<E: de::Error>(prefix: &str) -> Result<(), E> {
    if prefix.chars().count() > MAX_PREFIX_CHARS
        || prefix.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(E::custom(
            "attachments prefix must be at most 8 characters without whitespace or control characters",
        ));
    }
    Ok(())
}

fn deserialize_optional_prefix<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<String>, D::Error> {
    let prefix = Option::<String>::deserialize(deserializer)?;
    if let Some(prefix) = &prefix {
        validate_prefix(prefix)?;
    }
    Ok(prefix)
}

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawAttachmentsConfig {
    absolute: bool,
    quote: bool,
    prefix: String,
    agents: BTreeMap<String, PastePathOverride>,
}

impl Default for RawAttachmentsConfig {
    fn default() -> Self {
        let paste = PastePathConfig::default();
        Self {
            absolute: paste.absolute,
            quote: paste.quote,
            prefix: paste.prefix,
            agents: BTreeMap::new(),
        }
    }
}

impl<'de> Deserialize<'de> for AttachmentsConfig {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = RawAttachmentsConfig::deserialize(deserializer)?;
        validate_prefix(&raw.prefix)?;
        Ok(Self {
            paste: PastePathConfig {
                absolute: raw.absolute,
                quote: raw.quote,
                prefix: raw.prefix,
            },
            agents: raw
                .agents
                .into_iter()
                .map(|(name, over)| (name.to_ascii_lowercase(), over))
                .collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(toml_text: &str) -> Result<AttachmentsConfig, toml::de::Error> {
        toml::from_str(toml_text)
    }

    #[test]
    fn defaults_are_relative_with_at_prefix_and_no_quotes() {
        let config = AttachmentsConfig::default();
        assert_eq!(
            config.paste_for(None),
            PastePathConfig {
                absolute: false,
                quote: false,
                prefix: "@".into()
            }
        );
        assert_eq!(config.paste_for(Some("claude")), config.paste);
    }

    #[test]
    fn agent_override_replaces_only_the_fields_it_sets() {
        let config = parse(
            "prefix = '@'\n[agents.Codex]\nabsolute = true\nprefix = ''\n[agents.pi]\nquote = true",
        )
        .unwrap();
        let codex = config.paste_for(Some("codex"));
        assert_eq!(
            codex,
            PastePathConfig {
                absolute: true,
                quote: false,
                prefix: String::new()
            }
        );
        assert_eq!(config.paste_for(Some("CODEX")), codex);
        let pi = config.paste_for(Some("pi"));
        assert!(pi.quote && !pi.absolute && pi.prefix == "@");
        assert_eq!(config.paste_for(Some("claude")), config.paste);
    }

    #[test]
    fn rejects_unsafe_prefix_and_unknown_keys() {
        assert!(parse("prefix = 'a b'").is_err());
        assert!(parse("prefix = 'abcdefghi'").is_err());
        assert!(parse("prefix = \"\\n\"").is_err());
        assert!(parse("[agents.codex]\nprefix = ' '").is_err());
        assert!(parse("bogus = 1").is_err());
        assert!(parse("[agents.codex]\nbogus = 1").is_err());
    }
}
