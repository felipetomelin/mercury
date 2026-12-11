//! Typed launch presets only, never permission policies or live mutations.
use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentProfile {
    pub kind: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub instructions: Option<String>,
}

impl AgentProfile {
    pub(crate) fn launch_args(&self, kind: crate::detect::Agent) -> Result<Vec<String>, String> {
        use crate::detect::Agent;
        if crate::detect::parse_agent_label(&self.kind) != Some(kind)
            || !matches!(kind, Agent::Claude | Agent::Codex)
        {
            return Err("profile kind mismatch or unsupported profile agent".into());
        }
        let mut args = Vec::new();
        if let Some(model) = &self.model {
            if model.is_empty()
                || model.len() > 128
                || model.starts_with('-')
                || model.chars().any(char::is_control)
            {
                return Err("invalid profile model".into());
            }
            args.extend(["--model".into(), model.clone()]);
        }
        if let Some(effort) = &self.effort {
            if !matches!(effort.as_str(), "low" | "medium" | "high" | "xhigh" | "max") {
                return Err("invalid profile effort".into());
            }
            if kind == Agent::Claude {
                args.extend(["--effort".into(), effort.clone()]);
            } else {
                args.extend([
                    "--config".into(),
                    format!("model_reasoning_effort=\"{effort}\""),
                ]);
            }
        }
        if let Some(instructions) = &self.instructions {
            if kind != Agent::Claude
                || instructions.is_empty()
                || instructions.len() > 8192
                || instructions.starts_with('-')
                || instructions.chars().any(char::is_control)
            {
                return Err("unsupported or invalid profile instructions".into());
            }
            args.extend(["--append-system-prompt".into(), instructions.clone()]);
        }
        Ok(args)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn agent_profiles_config_and_codex_args_are_typed() {
        let c: crate::config::Config = toml::from_str(
            "[agent_profiles.review]\nkind='codex'\nmodel='gpt-test'\neffort='high'\n",
        )
        .unwrap();
        assert_eq!(
            c.agent_profiles["review"]
                .launch_args(crate::detect::Agent::Codex)
                .unwrap(),
            [
                "--model",
                "gpt-test",
                "--config",
                "model_reasoning_effort=\"high\""
            ]
        );
        assert!(toml::from_str::<crate::config::Config>(
            "[agent_profiles.unsafe]\nkind='claude'\nskip_permissions=true"
        )
        .is_err());
    }

    #[test]
    fn agent_profile_rejects_unsupported_and_unsafe_values() {
        use crate::detect::Agent;
        let mut p = AgentProfile {
            kind: "codex".into(),
            model: None,
            effort: Some("high".into()),
            instructions: None,
        };
        assert!(p.launch_args(Agent::Claude).is_err());
        p.instructions = Some("Review first".into());
        assert!(p.launch_args(Agent::Codex).is_err());
        p.instructions = None;
        p.effort = Some("--dangerously-skip-permissions".into());
        assert!(p.launch_args(Agent::Codex).is_err());
        p.effort = None;
        for model in ["", "--dangerously-skip-permissions", "model\nother"] {
            p.model = Some(model.into());
            assert!(p.launch_args(Agent::Codex).is_err());
        }
        p.kind = "pi".into();
        p.model = None;
        assert!(p.launch_args(Agent::Pi).is_err());
    }

    #[test]
    fn agent_profile_is_a_claude_launch_preset() {
        let p: AgentProfile = toml::from_str(
            "kind = 'claude'\nmodel = 'sonnet'\neffort = 'high'\ninstructions = 'Review first'\n",
        )
        .unwrap();
        assert_eq!(
            p.launch_args(crate::detect::Agent::Claude).unwrap(),
            [
                "--model",
                "sonnet",
                "--effort",
                "high",
                "--append-system-prompt",
                "Review first"
            ]
        );
    }
}
