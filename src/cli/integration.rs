use crate::api::schema::IntegrationTarget;

pub(super) fn run_integration_command(args: &[String]) -> std::io::Result<i32> {
    let Some(subcommand) = args.first().map(|arg| arg.as_str()) else {
        print_integration_help();
        return Ok(2);
    };

    match subcommand {
        "install" => integration_install(&args[1..]),
        "uninstall" => integration_uninstall(&args[1..]),
        "status" => integration_status(&args[1..]),
        "skills" => integration_skills(&args[1..]),
        "help" | "--help" | "-h" => {
            print_integration_help();
            Ok(0)
        }
        _ => {
            print_integration_help();
            Ok(2)
        }
    }
}

fn integration_status(args: &[String]) -> std::io::Result<i32> {
    let outdated_only = match args {
        [] => false,
        [flag] if flag == "--outdated-only" => true,
        _ => {
            eprintln!("usage: mercury integration status [--outdated-only]");
            return Ok(2);
        }
    };

    if outdated_only {
        crate::integration::print_outdated_update_notice();
        return Ok(0);
    }

    for status in crate::integration::installed_integration_statuses() {
        let target = crate::integration::integration_target_label(status.target);
        let state = describe_integration_state(
            status.state,
            status.installed_version,
            status.expected_version,
        );
        println!("{target}: {state} ({})", status.path.display());
    }

    if let Some(status) = crate::integration::experimental_letta_integration_status() {
        let state = describe_integration_state(
            status.state,
            status.installed_version,
            status.expected_version,
        );
        println!(
            "{} (experimental): {state} ({})",
            status.label,
            status.path.display()
        );
    }

    Ok(0)
}

fn describe_integration_state(
    state: crate::integration::IntegrationStatusKind,
    installed_version: Option<u32>,
    expected_version: u32,
) -> String {
    let version = match installed_version {
        Some(version) => format!("v{version}"),
        None => "legacy".to_string(),
    };
    match state {
        crate::integration::IntegrationStatusKind::NotInstalled => "not installed".to_string(),
        crate::integration::IntegrationStatusKind::Current => format!("current ({version})"),
        crate::integration::IntegrationStatusKind::Outdated
            if installed_version.is_some_and(|installed| installed >= expected_version) =>
        {
            format!("needs repair ({version})")
        }
        crate::integration::IntegrationStatusKind::Outdated => {
            format!("outdated ({version} < v{expected_version})")
        }
    }
}

fn integration_install(args: &[String]) -> std::io::Result<i32> {
    let Some(target) = parse_integration_target(args, "install")? else {
        return Ok(2);
    };

    let installed = match target {
        IntegrationCommandTarget::Builtin(target) => crate::integration::install_target(target),
        IntegrationCommandTarget::Letta => crate::integration::install_experimental_letta(),
    };
    match installed {
        Ok(messages) => {
            print_integration_messages(messages);
            Ok(0)
        }
        Err(err) => {
            eprintln!("{err}");
            Ok(1)
        }
    }
}

fn integration_uninstall(args: &[String]) -> std::io::Result<i32> {
    let Some(target) = parse_integration_target(args, "uninstall")? else {
        return Ok(2);
    };

    let removed = match target {
        IntegrationCommandTarget::Builtin(target) => crate::integration::uninstall_target(target),
        IntegrationCommandTarget::Letta => crate::integration::uninstall_experimental_letta(),
    };
    match removed {
        Ok(messages) => {
            print_integration_messages(messages);
            Ok(0)
        }
        Err(err) => {
            eprintln!("{err}");
            Ok(1)
        }
    }
}

fn print_integration_messages(messages: Vec<String>) {
    for message in messages {
        println!("{message}");
    }
}

/// Integration target accepted by the CLI. Letta is deliberately kept out of
/// the frozen client endpoint `IntegrationTarget` enum and is handled as an
/// experimental CLI-only target until the agent registry replaces it.
enum IntegrationCommandTarget {
    Builtin(IntegrationTarget),
    Letta,
}

fn parse_integration_target(
    args: &[String],
    action: &str,
) -> std::io::Result<Option<IntegrationCommandTarget>> {
    let Some(target) = args.first().map(|arg| arg.as_str()) else {
        eprintln!(
            "usage: mercury integration {action} <pi|omp|claude|codex|copilot|devin|droid|kimi|opencode|kilo|hermes|qodercli|qwen|letta|cursor|mastracode|grok>"
        );
        return Ok(None);
    };
    if args.len() != 1 {
        eprintln!(
            "usage: mercury integration {action} <pi|omp|claude|codex|copilot|devin|droid|kimi|opencode|kilo|hermes|qodercli|qwen|letta|cursor|mastracode|grok>"
        );
        return Ok(None);
    }

    let parsed = match target {
        "pi" => IntegrationCommandTarget::Builtin(IntegrationTarget::Pi),
        "omp" => IntegrationCommandTarget::Builtin(IntegrationTarget::Omp),
        "claude" => IntegrationCommandTarget::Builtin(IntegrationTarget::Claude),
        "codex" => IntegrationCommandTarget::Builtin(IntegrationTarget::Codex),
        "copilot" => IntegrationCommandTarget::Builtin(IntegrationTarget::Copilot),
        "devin" => IntegrationCommandTarget::Builtin(IntegrationTarget::Devin),
        "droid" => IntegrationCommandTarget::Builtin(IntegrationTarget::Droid),
        "kimi" => IntegrationCommandTarget::Builtin(IntegrationTarget::Kimi),
        "opencode" => IntegrationCommandTarget::Builtin(IntegrationTarget::Opencode),
        "kilo" => IntegrationCommandTarget::Builtin(IntegrationTarget::Kilo),
        "hermes" => IntegrationCommandTarget::Builtin(IntegrationTarget::Hermes),
        "qodercli" => IntegrationCommandTarget::Builtin(IntegrationTarget::Qodercli),
        "qwen" => IntegrationCommandTarget::Builtin(IntegrationTarget::Qwen),
        "letta" => IntegrationCommandTarget::Letta,
        "cursor" => IntegrationCommandTarget::Builtin(IntegrationTarget::Cursor),
        "mastracode" => IntegrationCommandTarget::Builtin(IntegrationTarget::Mastracode),
        "antigravity-cli" | "antigravity_cli" => {
            IntegrationCommandTarget::Builtin(IntegrationTarget::AntigravityCli)
        }
        "grok" => IntegrationCommandTarget::Builtin(IntegrationTarget::Grok),
        _ => {
            eprintln!("unknown integration target: {target}");
            eprintln!(
                "currently supported: pi, omp, claude, codex, copilot, devin, droid, kimi, opencode, kilo, hermes, qodercli, qwen, letta, cursor, mastracode, antigravity-cli, grok"
            );
            return Ok(None);
        }
    };

    Ok(Some(parsed))
}

fn print_integration_help() {
    eprintln!("mercury integration commands:");
    eprintln!("  mercury integration install pi");
    eprintln!("  mercury integration install omp");
    eprintln!("  mercury integration install claude");
    eprintln!("  mercury integration install codex");
    eprintln!("  mercury integration install copilot");
    eprintln!("  mercury integration install devin");
    eprintln!("  mercury integration install droid");
    eprintln!("  mercury integration install kimi");
    eprintln!("  mercury integration install opencode");
    eprintln!("  mercury integration install kilo");
    eprintln!("  mercury integration install hermes");
    eprintln!("  mercury integration install qodercli");
    eprintln!("  mercury integration install qwen");
    eprintln!("  mercury integration install letta");
    eprintln!("  mercury integration install cursor");
    eprintln!("  mercury integration install mastracode");
    eprintln!("  mercury integration install antigravity-cli");
    eprintln!("  mercury integration install grok");
    eprintln!("  mercury integration uninstall pi");
    eprintln!("  mercury integration uninstall omp");
    eprintln!("  mercury integration uninstall claude");
    eprintln!("  mercury integration uninstall codex");
    eprintln!("  mercury integration uninstall copilot");
    eprintln!("  mercury integration uninstall devin");
    eprintln!("  mercury integration uninstall droid");
    eprintln!("  mercury integration uninstall kimi");
    eprintln!("  mercury integration uninstall opencode");
    eprintln!("  mercury integration uninstall kilo");
    eprintln!("  mercury integration uninstall hermes");
    eprintln!("  mercury integration uninstall qodercli");
    eprintln!("  mercury integration uninstall qwen");
    eprintln!("  mercury integration uninstall letta");
    eprintln!("  mercury integration uninstall cursor");
    eprintln!("  mercury integration uninstall mastracode");
    eprintln!("  mercury integration uninstall antigravity-cli");
    eprintln!("  mercury integration uninstall grok");
    eprintln!("  mercury integration status [--outdated-only]");
    eprintln!("  mercury integration skills list [--agent claude|codex]");
    eprintln!("  mercury integration skills plan <pack> [--agent claude|codex]");
    eprintln!(
        "  mercury integration skills install <pack> --source DIR --yes [--agent claude|codex]"
    );
    eprintln!("  mercury integration skills remove <pack> [--agent claude|codex]");
}

const SKILLS_USAGE: &str = "usage: mercury integration skills <list|plan|install|remove> [PACK] [--agent claude|codex] [--source DIR] [--yes]";

#[derive(Debug, PartialEq)]
struct SkillsArgs {
    action: String,
    pack: Option<String>,
    agent: crate::integration::third_party_skills::SkillAgent,
    source: Option<std::path::PathBuf>,
    yes: bool,
}

fn parse_skills_args(args: &[String]) -> Result<SkillsArgs, String> {
    use crate::integration::third_party_skills::SkillAgent;

    let mut iter = args.iter();
    let action = iter.next().ok_or_else(|| SKILLS_USAGE.to_string())?.clone();
    if !matches!(action.as_str(), "list" | "plan" | "install" | "remove") {
        return Err(SKILLS_USAGE.to_string());
    }
    let (mut pack, mut agent, mut source, mut yes) = (None, SkillAgent::Claude, None, false);
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--yes" | "-y" => yes = true,
            "--agent" => {
                let value = iter.next().ok_or("--agent needs a value")?;
                agent = SkillAgent::parse(value)
                    .ok_or_else(|| format!("unsupported agent '{value}' (claude, codex)"))?;
            }
            "--source" => {
                let value = iter.next().ok_or("--source needs a directory")?;
                source = Some(std::path::PathBuf::from(value));
            }
            flag if flag.starts_with('-') => return Err(format!("unknown option {flag}")),
            value if pack.is_none() => pack = Some(value.to_string()),
            _ => return Err(SKILLS_USAGE.to_string()),
        }
    }
    if action != "list" && pack.is_none() {
        return Err(format!("{action} needs a PACK\n{SKILLS_USAGE}"));
    }
    if action == "list" && pack.is_some() {
        return Err(SKILLS_USAGE.to_string());
    }
    if action == "install" && source.is_none() {
        return Err(
            "install needs --source DIR (a local checkout of the pinned tag); remote fetch is not implemented"
                .to_string(),
        );
    }
    Ok(SkillsArgs {
        action,
        pack,
        agent,
        source,
        yes,
    })
}

fn integration_skills(args: &[String]) -> std::io::Result<i32> {
    use crate::integration::third_party_skills as skills;

    let parsed = match parse_skills_args(args) {
        Ok(parsed) => parsed,
        Err(message) => {
            eprintln!("{message}");
            return Ok(2);
        }
    };
    let env = skills::SkillEnv::resolve(parsed.agent)?;
    let catalog = skills::pinned_catalog();
    let pack = parsed.pack.as_deref().unwrap_or_default();
    let outcome = match parsed.action.as_str() {
        "list" => Ok(skills::list(&catalog, &env)),
        "plan" => skills::plan(&catalog, &env, pack).map(|text| vec![text]),
        "install" => {
            // Always show what is about to happen; --yes confirms it.
            skills::plan(&catalog, &env, pack)
                .map(|text| print!("{text}"))
                .and_then(|()| {
                    skills::install(
                        &catalog,
                        &env,
                        pack,
                        parsed
                            .source
                            .as_deref()
                            .unwrap_or_else(|| std::path::Path::new("")),
                        parsed.yes,
                    )
                })
        }
        _ => skills::remove(&env, pack),
    };
    match outcome {
        Ok(lines) => {
            print_integration_messages(lines);
            Ok(0)
        }
        Err(err) => {
            eprintln!("{err}");
            Ok(1)
        }
    }
}

#[cfg(test)]
mod skills_args_tests {
    use super::*;
    use crate::integration::third_party_skills::SkillAgent;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn install_requires_source_pack_and_defaults_to_unconfirmed() {
        assert!(parse_skills_args(&args(&["install", "grilling"])).is_err());
        assert!(parse_skills_args(&args(&["install", "--source", "/x"])).is_err());
        let parsed = parse_skills_args(&args(&["install", "grilling", "--source", "/x"])).unwrap();
        assert!(!parsed.yes);
        assert_eq!(parsed.agent, SkillAgent::Claude);
    }

    #[test]
    fn parses_agent_yes_and_rejects_unknown_input() {
        let parsed = parse_skills_args(&args(&[
            "install", "grilling", "--source", "/x", "--agent", "codex", "--yes",
        ]))
        .unwrap();
        assert!(parsed.yes);
        assert_eq!(parsed.agent, SkillAgent::Codex);
        assert!(parse_skills_args(&args(&["plan", "x", "--agent", "pi"])).is_err());
        assert!(parse_skills_args(&args(&["plan", "x", "--bogus"])).is_err());
        assert!(parse_skills_args(&args(&["plan"])).is_err());
        assert!(parse_skills_args(&args(&["list", "x"])).is_err());
        assert!(parse_skills_args(&args(&["nope"])).is_err());
        assert!(parse_skills_args(&[]).is_err());
    }
}
