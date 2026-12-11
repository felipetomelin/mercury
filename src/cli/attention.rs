use crate::api::schema::{ResponseResult, SuccessResponse};
use crate::attention::{self, AttentionEntry, SeenCompletions};

pub(super) fn run_attention_command(args: &[String]) -> std::io::Result<i32> {
    let json = match args {
        [] => false,
        [flag] if flag == "--json" => true,
        [flag] if matches!(flag.as_str(), "help" | "--help" | "-h") => {
            print_attention_help();
            return Ok(0);
        }
        _ => {
            print_attention_help();
            return Ok(2);
        }
    };

    let response = super::send_request(&crate::api::schema::Request {
        id: "cli:attention".into(),
        method: crate::api::schema::Method::SessionSnapshot(Default::default()),
    })?;
    if response.get("error").is_some() {
        eprintln!("{}", serde_json::to_string(&response)?);
        return Ok(1);
    }
    let success: SuccessResponse = serde_json::from_value(response)?;
    let ResponseResult::SessionSnapshot { snapshot } = success.result else {
        return Err(std::io::Error::other(
            "unexpected response to session.snapshot",
        ));
    };

    // Sem estado persistido entre execuções: toda conclusão atual conta como não vista.
    let entries = attention::reduce(&snapshot.agents, &SeenCompletions::default());
    if json {
        println!("{}", serde_json::to_string(&entries)?);
    } else {
        print!("{}", format_text(&entries));
    }
    Ok(0)
}

fn format_text(entries: &[AttentionEntry]) -> String {
    entries
        .iter()
        .map(|entry| {
            let who = entry
                .name
                .as_deref()
                .or(entry.agent.as_deref())
                .unwrap_or("-");
            format!("{}\t{}\t{}\n", entry.attention.label(), entry.pane_id, who)
        })
        .collect()
}

fn print_attention_help() {
    eprintln!("usage: mercury attention [--json]");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::attention::Attention;

    #[test]
    fn text_has_label_pane_and_name() {
        let entry = AttentionEntry {
            attention: Attention::NeedsYou,
            pane_id: "p1".into(),
            terminal_id: "t1".into(),
            workspace_id: "w1".into(),
            tab_id: "w1:1".into(),
            name: None,
            agent: Some("claude".into()),
            completion_seq: None,
        };
        assert_eq!(format_text(&[entry]), "precisa de você\tp1\tclaude\n");
    }

    #[test]
    fn rejects_unknown_args() {
        assert_eq!(run_attention_command(&["--nope".into()]).unwrap(), 2);
    }
}
