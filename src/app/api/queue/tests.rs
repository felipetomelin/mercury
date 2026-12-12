use super::*;
use crate::api::schema::{AgentStartParams, QueueListParams, QueueTarget};
use crate::detect::{Agent, AgentState};

fn app() -> App {
    let (_tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let mut app = App::new(
        &crate::config::Config::default(),
        crate::app::AppPolicy::TEST,
        None,
        rx,
        crate::api::EventHub::default(),
    );
    app.state.workspaces = vec![crate::workspace::Workspace::test_new("queue")];
    app.state.ensure_test_terminals();
    app.state.active = Some(0);
    app.state.selected = 0;
    app
}

fn api(app: &mut App, method: Method) -> serde_json::Value {
    serde_json::from_str(&app.handle_api_request(crate::api::schema::Request {
        id: "test:queue".into(),
        method,
    }))
    .unwrap()
}

#[tokio::test]
async fn queue_api_dispatches_only_idle_ready_through_agent_prompt() {
    let mut app = app();
    let pane = app.state.workspaces[0].tabs[0].root_pane;
    let terminal_id = app.state.workspaces[0].terminal_id(pane).unwrap().clone();
    let (runtime, mut input) = crate::terminal::TerminalRuntime::test_with_channel(80, 24);
    runtime.test_process_pty_bytes(b"\x1b[?2004h");
    app.state.insert_test_runtime(pane, runtime);
    let now = Instant::now();
    let terminal = app.state.terminals.get_mut(&terminal_id).unwrap();
    terminal.begin_managed_agent(
        "worker".into(),
        Agent::Claude,
        now,
        Duration::ZERO,
        Duration::from_secs(30),
    );
    terminal.set_detected_state(Some(Agent::Claude), AgentState::Idle);
    app.state.workspaces[0].tabs[0]
        .panes
        .get_mut(&pane)
        .unwrap()
        .seen = true;
    let public = app.public_pane_id(0, pane).unwrap();
    let response = api(
        &mut app,
        Method::QueueEnqueue(QueueEnqueueParams {
            target: public,
            text: "hello".into(),
            expected_terminal_id: Some(terminal_id.to_string()),
        }),
    );
    let id = response["result"]["queues"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    app.dispatch_message_queues(now);
    assert!(input.try_recv().is_err(), "launch pending cannot receive");
    let terminal = app.state.terminals.get_mut(&terminal_id).unwrap();
    terminal.reconcile_managed_agent_at(now + Duration::from_secs(4), false);
    assert!(terminal.managed_agent_interactive_ready());
    terminal.set_detected_state(Some(Agent::Claude), AgentState::Working);
    app.dispatch_message_queues(now);
    assert!(input.try_recv().is_err(), "working cannot receive");
    app.state
        .terminals
        .get_mut(&terminal_id)
        .unwrap()
        .set_detected_state(Some(Agent::Claude), AgentState::Idle);
    app.state.workspaces[0].tabs[0]
        .panes
        .get_mut(&pane)
        .unwrap()
        .seen = false;
    app.dispatch_message_queues(now);
    assert!(input.try_recv().is_err(), "Done is not Idle");
    app.state.workspaces[0].tabs[0]
        .panes
        .get_mut(&pane)
        .unwrap()
        .seen = true;
    api(
        &mut app,
        Method::QueuePause(QueueTarget {
            queue_id: id.clone(),
        }),
    );
    app.dispatch_message_queues(now);
    assert!(input.try_recv().is_err(), "paused cannot receive");
    api(
        &mut app,
        Method::QueueResume(QueueTarget {
            queue_id: id.clone(),
        }),
    );
    app.dispatch_message_queues(now);
    let text = tokio::time::timeout(Duration::from_secs(2), input.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(text, bytes::Bytes::from_static(b"\x1b[200~hello\x1b[201~"));
    assert_eq!(
        input.recv().await.unwrap(),
        bytes::Bytes::from_static(b"\r")
    );
    // The write confirmation arrives on a channel after the terminal task has
    // consumed the input, so on a slow runner it can trail the last read by a
    // moment. Wait for the transition with a bound instead of sampling once.
    let deadline = Instant::now() + Duration::from_secs(5);
    let state = loop {
        app.dispatch_message_queues(Instant::now());
        let listed = api(
            &mut app,
            Method::QueueList(QueueListParams {
                queue_id: Some(id.clone()),
            }),
        );
        let state = listed["result"]["queues"][0]["items"][0]["state"]
            .as_str()
            .unwrap()
            .to_owned();
        if state != "sending" || Instant::now() >= deadline {
            break state;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    };
    assert_eq!(state, "sent");
}

#[tokio::test]
async fn queue_enqueue_rejects_a_replaced_displayed_terminal() {
    let mut app = app();
    let pane = app.state.workspaces[0].tabs[0].root_pane;
    let terminal_id = app.state.workspaces[0].terminal_id(pane).unwrap().clone();
    app.state
        .terminals
        .get_mut(&terminal_id)
        .unwrap()
        .set_detected_state(Some(Agent::Claude), AgentState::Working);
    let target = app.public_pane_id(0, pane).unwrap();
    let method: Method = serde_json::from_value(serde_json::json!({
        "method":"queue.enqueue", "params":{
            "target":target, "text":"keep my draft", "expected_terminal_id":"replaced-terminal"
        }
    }))
    .unwrap();
    let response = api(&mut app, method);
    assert_eq!(response["error"]["code"], "queue_target_changed");
    assert!(app.message_queues.list(None).is_empty());
}

#[tokio::test]
async fn agent_start_expands_server_profile_without_permission_flags() {
    let mut app = app();
    let pane = app.state.workspaces[0].tabs[0].root_pane;
    let terminal_id = app.state.workspaces[0].terminal_id(pane).unwrap().clone();
    let (runtime, mut input) = crate::terminal::TerminalRuntime::test_with_channel(80, 24);
    app.terminal_runtimes.insert(terminal_id, runtime);
    app.agent_profiles.insert(
        "review".into(),
        toml::from_str(
            "kind='claude'\nmodel='sonnet'\neffort='high'\ninstructions='Review first'\n",
        )
        .unwrap(),
    );
    let pane_id = app.public_pane_id(0, pane).unwrap();
    let response = api(
        &mut app,
        Method::AgentStart(AgentStartParams {
            name: "worker".into(),
            kind: "claude".into(),
            pane_id,
            args: vec!["--mercury-profile".into(), "review".into()],
            timeout_ms: None,
        }),
    );
    assert_eq!(
        response["result"]["argv"],
        serde_json::json!([
            "claude",
            "--model",
            "sonnet",
            "--effort",
            "high",
            "--append-system-prompt",
            "Review first"
        ])
    );
    let command = input.recv().await.unwrap();
    assert!(String::from_utf8_lossy(&command).contains("Review first"));
    assert!(!String::from_utf8_lossy(&command).contains("skip-permissions"));
}
