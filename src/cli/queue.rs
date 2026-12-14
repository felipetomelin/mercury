//! Explicit typed-text queue commands. No implicit voice or draft submission.
use crate::api::schema::{
    Method, QueueCancelParams, QueueEnqueueParams, QueueListParams, QueueTarget, Request,
};

fn parse(args: &[String]) -> Result<Method, &'static str> {
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["add", target, text] => Ok(Method::QueueEnqueue(QueueEnqueueParams { target: (*target).into(), text: (*text).into(), expected_terminal_id: None })),
        ["list"] => Ok(Method::QueueList(QueueListParams::default())),
        ["list", id] => Ok(Method::QueueList(QueueListParams { queue_id: Some((*id).into()) })),
        ["pause", id] => Ok(Method::QueuePause(QueueTarget { queue_id: (*id).into() })),
        ["resume", id] => Ok(Method::QueueResume(QueueTarget { queue_id: (*id).into() })),
        ["cancel", id, item] => Ok(Method::QueueCancel(QueueCancelParams { queue_id: (*id).into(), item_id: (*item).into() })),
        _ => Err("usage: mercury queue add TARGET TEXT | list [QUEUE_ID] | pause QUEUE_ID | resume QUEUE_ID | cancel QUEUE_ID ITEM_ID"),
    }
}

pub(super) fn run(args: &[String]) -> std::io::Result<i32> {
    let method = match parse(args) {
        Ok(method) => method,
        Err(usage) => {
            eprintln!("{usage}");
            return Ok(2);
        }
    };
    super::print_response(&super::send_request(&Request {
        id: "cli:queue".into(),
        method,
    })?)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn args(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|s| (*s).into()).collect()
    }
    #[test]
    fn queue_cli_preserves_explicit_text() {
        let Method::QueueEnqueue(p) = parse(&args(&["add", "worker", "two words"])).unwrap() else {
            panic!()
        };
        assert_eq!(p.text, "two words");
        assert_eq!(p.target, "worker");
    }
    #[test]
    fn queue_cli_commands_are_exact() {
        for command in [
            vec!["list"],
            vec!["list", "queue-1"],
            vec!["pause", "queue-1"],
            vec!["resume", "queue-1"],
            vec!["cancel", "queue-1", "message-2"],
        ] {
            assert!(parse(&args(&command)).is_ok());
        }
        for command in [
            vec!["add", "worker"],
            vec!["cancel", "queue-1"],
            vec!["pause", "queue-1", "extra"],
        ] {
            assert!(parse(&args(&command)).is_err());
        }
    }
}
