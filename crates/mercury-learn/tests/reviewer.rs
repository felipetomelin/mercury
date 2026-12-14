#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use mercury_learn::reviewer::{ClaudeReviewer, ReviewError, ReviewTarget, ReviewerConfig};
use mercury_learn::transcript::{Message, Provider, Role, Transcript};

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

// Each test writes an executable script and then spawns it. A fork in another
// test thread between the write and the close of that descriptor leaves the
// child holding it, and exec then fails with ETXTBSY on Linux. The fork happens
// inside the reviewer, so only running the tests one at a time closes the
// window. Held once per test, never inside Fixture (a test may build several).
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Runs an async test body on its own runtime while holding the serial lock.
/// The lock lives outside the runtime, so no guard is held across an await.
fn serial_block_on<F: std::future::Future>(body: F) -> F::Output {
    let _serial = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(body)
}

struct Fixture {
    root: PathBuf,
    script: PathBuf,
}

impl Fixture {
    fn new(body: &str) -> Self {
        let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "mercury-reviewer-{}-{}",
            std::process::id(),
            NEXT_DIR.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        let script = root.join("fake-claude");
        fs::write(&script, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
        Self { root, script }
    }

    fn reviewer(&self) -> ClaudeReviewer {
        ClaudeReviewer::new(ReviewerConfig {
            executable: self.script.clone(),
            workdir: self.root.clone(),
            model: "haiku".into(),
            max_budget_usd: 0.1,
            timeout: Duration::from_secs(2),
            max_input_bytes: 128 * 1024,
            max_stdout_bytes: 8 * 1024,
            max_stderr_bytes: 1024,
        })
        .unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).unwrap();
    }
}

fn transcript(text: &str) -> Transcript {
    Transcript {
        provider: Provider::Codex,
        session_id: "session-1".into(),
        cwd: None,
        messages: vec![Message {
            role: Role::User,
            text: text.into(),
        }],
        truncated: false,
        user_turns: Some(1),
    }
}

fn targets() -> Vec<ReviewTarget> {
    vec![ReviewTarget {
        id: "instructions".into(),
        current_content: "Before".into(),
        max_bytes: 4096,
    }]
}

fn response(content: &str, cost: f64) -> String {
    serde_json::json!({
        "type":"result", "subtype":"success", "is_error":false,
        "total_cost_usd":cost,
        "structured_output":{"proposals":[{
            "target_id":"instructions", "content":content,
            "reason":"Remember the confirmed preference",
            "evidence":"The user requested it"
        }]}
    })
    .to_string()
}

fn printing_script(json: &str) -> String {
    // A reviewer consumes its prompt before replying. Exiting without reading
    // stdin races the parent's async write and can produce EPIPE on Linux.
    format!(
        "cat >/dev/null\nprintf '%s\\n' '{}'",
        json.replace('\'', "'\\''")
    )
}

#[test]
fn reviewer_returns_structured_proposal_with_trusted_source() {
    serial_block_on(async {
        let fixture = Fixture::new(&format!(
            "printf '%s\\n' \"$@\" > args\nIFS= read -r input\nprintf '%s' \"$input\" > input\n{}",
            printing_script(&response("After", 0.03))
        ));
        let result = fixture
            .reviewer()
            .review(&transcript("Please remember this"), &targets())
            .await
            .unwrap();

        assert_eq!(result.proposals.len(), 1);
        assert_eq!(result.proposals[0].source, "codex/session-1");
        assert_eq!(result.proposals[0].content, "After");
        assert_eq!(result.observed_cost_usd, Some(0.03));
        let args = fs::read_to_string(fixture.root.join("args")).unwrap();
        assert!(args.contains("--restricted\n"));
        assert!(args.contains("--strict-mcp-config\n"));
        assert!(args.contains("--json-schema\n"));
        assert!(!args.contains("Please remember this"));
        let input = fs::read_to_string(fixture.root.join("input")).unwrap();
        assert!(input.contains("Please remember this"));
        assert!(input.contains("instructions"));
        assert!(!input.contains(fixture.root.to_str().unwrap()));
    });
}

#[test]
fn reviewer_rejects_response_over_reported_budget() {
    serial_block_on(async {
        let fixture = Fixture::new(&printing_script(&response("After", 0.11)));
        let error = fixture
            .reviewer()
            .review(&transcript("Hello"), &targets())
            .await
            .unwrap_err();
        assert!(matches!(error, ReviewError::OverBudget), "{error:?}");
    });
}

#[test]
fn reviewer_rejects_unknown_target_and_sensitive_input() {
    serial_block_on(async {
        let invalid = response("After", 0.01).replace("instructions", "arbitrary-file");
        let fixture = Fixture::new(&printing_script(&invalid));
        let error = fixture
            .reviewer()
            .review(&transcript("Hello"), &targets())
            .await
            .unwrap_err();
        assert!(matches!(error, ReviewError::InvalidResponse), "{error:?}");

        let error = fixture
            .reviewer()
            .review(&transcript("sk-ant-fake"), &targets())
            .await
            .unwrap_err();
        assert!(matches!(error, ReviewError::SensitiveInput));
    });
}

#[test]
fn reviewer_bounds_stdout_and_timeout() {
    serial_block_on(async {
        let loud = Fixture::new("cat >/dev/null\nhead -c 10000 /dev/zero");
        let error = loud
            .reviewer()
            .review(&transcript("Hello"), &targets())
            .await
            .unwrap_err();
        assert!(matches!(error, ReviewError::OutputTooLarge), "{error:?}");

        let slow = Fixture::new("sleep 5");
        let error = slow
            .reviewer()
            .review(&transcript("Hello"), &targets())
            .await
            .unwrap_err();
        assert!(matches!(error, ReviewError::Timeout));
    });
}

#[test]
fn reviewer_refuses_symlinked_workdir() {
    let _serial = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let fixture = Fixture::new(":");
    let link = fixture.root.with_extension("link");
    std::os::unix::fs::symlink(&fixture.root, &link).unwrap();
    let result = ClaudeReviewer::new(ReviewerConfig {
        executable: fixture.script.clone(),
        workdir: link.clone(),
        model: "haiku".into(),
        max_budget_usd: 0.1,
        timeout: Duration::from_secs(2),
        max_input_bytes: 1024,
        max_stdout_bytes: 1024,
        max_stderr_bytes: 1024,
    });
    assert!(matches!(result, Err(ReviewError::InvalidConfig)));
    fs::remove_file(link).unwrap();
}
