use serde_json::Value;

use crate::api::schema::{
    AttentionMarkSeenParams, EmptyParams, Method, Request, ResponseResult, SuccessResponse,
};
use crate::attention::{self, AttentionEntry, SeenCompletions};
use crate::i18n::Language;

#[derive(Debug, Default, PartialEq, Eq)]
struct Args {
    json: bool,
    mark_seen: bool,
}

fn parse_args(args: &[String]) -> Option<Args> {
    let mut parsed = Args::default();
    for arg in args {
        match arg.as_str() {
            "--json" => parsed.json = true,
            "--mark-seen" => parsed.mark_seen = true,
            _ => return None,
        }
    }
    Some(parsed)
}

pub(super) fn run_attention_command(args: &[String]) -> std::io::Result<i32> {
    if matches!(args, [flag] if matches!(flag.as_str(), "help" | "--help" | "-h")) {
        print_attention_help();
        return Ok(0);
    }
    let Some(args) = parse_args(args) else {
        print_attention_help();
        return Ok(2);
    };

    let send = |request: &Request| super::send_request(request);
    let entries = match fetch_entries(&send)? {
        Fetched::Entries(entries) => entries,
        Fetched::ServerError(response) => {
            eprintln!("{}", serde_json::to_string(&response)?);
            return Ok(1);
        }
    };
    if args.json {
        println!("{}", serde_json::to_string(&entries.entries)?);
    } else {
        print!(
            "{}",
            format_text(&entries.entries, crate::i18n::configured_language())
        );
    }
    if args.mark_seen {
        if entries.server_seen {
            let response = mark_seen(&send, &entries.entries)?;
            if response.get("error").is_some() {
                eprintln!("{}", serde_json::to_string(&response)?);
                return Ok(1);
            }
        } else {
            eprintln!("the running server predates `attention.mark_seen`; nothing was marked as seen (restart the server)");
        }
    }
    Ok(0)
}

fn mark_seen(
    send: &dyn Fn(&Request) -> std::io::Result<Value>,
    entries: &[AttentionEntry],
) -> std::io::Result<Value> {
    for entry in entries {
        let Some(seq) = entry.completion_seq else {
            continue;
        };
        let response = send(&Request {
            id: "cli:attention:mark_seen".into(),
            method: Method::AttentionMarkSeen(AttentionMarkSeenParams {
                pane_id: Some(entry.pane_id.clone()),
                all: false,
                completion_seq: Some(seq),
            }),
        })?;
        if response.get("error").is_some() {
            return Ok(response);
        }
    }
    Ok(serde_json::json!({"result":{"type":"ok"}}))
}

struct Fetch {
    entries: Vec<AttentionEntry>,
    /// `false` quando o servidor é antigo e o visto não existe nele.
    server_seen: bool,
}

enum Fetched {
    Entries(Fetch),
    ServerError(Value),
}

/// Usa o "visto" do servidor (`attention.get`). Servidor antigo (método
/// desconhecido, `invalid_request`): comportamento anterior, sem "visto".
fn fetch_entries(send: &dyn Fn(&Request) -> std::io::Result<Value>) -> std::io::Result<Fetched> {
    let response = send(&Request {
        id: "cli:attention".into(),
        method: Method::AttentionGet(EmptyParams::default()),
    })?;
    match response.pointer("/error/code").and_then(Value::as_str) {
        None => {
            let success: SuccessResponse = serde_json::from_value(response)?;
            let ResponseResult::AttentionList { entries } = success.result else {
                return Err(std::io::Error::other(
                    "unexpected response to attention.get",
                ));
            };
            return Ok(Fetched::Entries(Fetch {
                entries,
                server_seen: true,
            }));
        }
        Some("invalid_request") => {}
        Some(_) => return Ok(Fetched::ServerError(response)),
    }

    let response = send(&Request {
        id: "cli:attention".into(),
        method: Method::SessionSnapshot(Default::default()),
    })?;
    if response.get("error").is_some() {
        return Ok(Fetched::ServerError(response));
    }
    let success: SuccessResponse = serde_json::from_value(response)?;
    let ResponseResult::SessionSnapshot { snapshot } = success.result else {
        return Err(std::io::Error::other(
            "unexpected response to session.snapshot",
        ));
    };
    Ok(Fetched::Entries(Fetch {
        entries: attention::reduce(&snapshot.agents, &SeenCompletions::default()),
        server_seen: false,
    }))
}

fn format_text(entries: &[AttentionEntry], lang: Language) -> String {
    entries
        .iter()
        .map(|entry| {
            let who = entry
                .name
                .as_deref()
                .or(entry.agent.as_deref())
                .unwrap_or("-");
            format!(
                "{}\t{}\t{}\n",
                entry.attention.label(lang),
                entry.pane_id,
                who
            )
        })
        .collect()
}

fn print_attention_help() {
    eprintln!("usage: mercury attention [--json] [--mark-seen]");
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
        assert_eq!(
            format_text(std::slice::from_ref(&entry), Language::En),
            "needs you\tp1\tclaude\n"
        );
        assert_eq!(
            format_text(&[entry], Language::PtBr),
            "precisa de você\tp1\tclaude\n"
        );
    }

    #[test]
    fn json_keeps_stable_english_keys_in_every_language() {
        let entry: AttentionEntry = serde_json::from_value(entry_json()).unwrap();
        let value = serde_json::to_value([entry]).unwrap();
        assert_eq!(value[0]["attention"], "finished_unseen");
        assert!(value[0].get("pane_id").is_some());
    }

    #[test]
    fn text_labels_follow_the_language_for_every_state() {
        for (attention, en, pt) in [
            (Attention::NeedsYou, "needs you", "precisa de você"),
            (
                Attention::FinishedUnseen,
                "finished, not yet seen",
                "terminou e ainda não foi visto",
            ),
            (
                Attention::Working,
                "working on its own",
                "trabalhando sozinho",
            ),
        ] {
            assert_eq!(attention.label(Language::En), en);
            assert_eq!(attention.label(Language::PtBr), pt);
        }
    }

    fn entry_json() -> Value {
        serde_json::json!({
            "attention": "finished_unseen", "pane_id": "p1", "terminal_id": "t1",
            "workspace_id": "w1", "tab_id": "w1:1", "completion_seq": 3,
        })
    }

    #[test]
    fn parses_flags() {
        let args =
            |list: &[&str]| parse_args(&list.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(args(&[]), Some(Args::default()));
        assert_eq!(
            args(&["--mark-seen", "--json"]),
            Some(Args {
                json: true,
                mark_seen: true
            })
        );
        assert_eq!(args(&["--nope"]), None);
    }

    #[test]
    fn mark_seen_sends_only_the_displayed_sequence_to_the_server() {
        let send = |request: &Request| {
            assert_eq!(request.id, "cli:attention:mark_seen");
            assert_eq!(
                request.method,
                Method::AttentionMarkSeen(AttentionMarkSeenParams {
                    pane_id: Some("p1".into()),
                    all: false,
                    completion_seq: Some(3),
                })
            );
            Ok(
                serde_json::json!({"id": request.id, "result": {"type": "attention_list", "entries": []}}),
            )
        };
        let entry = serde_json::from_value(entry_json()).unwrap();
        assert!(mark_seen(&send, &[entry]).unwrap().get("error").is_none());
    }

    #[test]
    fn uses_the_server_seen_store() {
        let send = |request: &Request| {
            assert!(matches!(request.method, Method::AttentionGet(_)));
            Ok(
                serde_json::json!({"id": "x", "result": {"type": "attention_list", "entries": [entry_json()]}}),
            )
        };
        let Fetched::Entries(fetch) = fetch_entries(&send).unwrap() else {
            panic!("expected entries");
        };
        assert!(fetch.server_seen);
        assert_eq!(fetch.entries.len(), 1);
    }

    #[test]
    fn old_server_falls_back_to_snapshot_without_seen() {
        let send = |request: &Request| match request.method {
            Method::AttentionGet(_) => Ok(serde_json::json!(
                {"id": "x", "error": {"code": "invalid_request", "message": "unknown variant"}}
            )),
            Method::SessionSnapshot(_) => Ok(serde_json::json!({"id": "x", "result": {
            "type": "session_snapshot", "snapshot": {
                "version": "0", "protocol": 1, "workspaces": [], "tabs": [], "panes": [],
                "layouts": [], "agents": [{
                    "terminal_id": "t1", "agent_status": "blocked", "workspace_id": "w1",
                    "tab_id": "w1:1", "pane_id": "p1", "focused": false, "revision": 1,
                }],
            }}})),
            _ => panic!("unexpected method"),
        };
        let Fetched::Entries(fetch) = fetch_entries(&send).unwrap() else {
            panic!("expected entries");
        };
        assert!(!fetch.server_seen);
        assert_eq!(fetch.entries[0].pane_id, "p1");
    }

    #[test]
    fn other_server_errors_are_reported() {
        let send = |_: &Request| {
            Ok(serde_json::json!({"id": "x", "error": {"code": "boom", "message": "m"}}))
        };
        assert!(matches!(
            fetch_entries(&send).unwrap(),
            Fetched::ServerError(_)
        ));
    }

    #[test]
    fn rejects_unknown_args() {
        assert_eq!(run_attention_command(&["--nope".into()]).unwrap(), 2);
    }
}
