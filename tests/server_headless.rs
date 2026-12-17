//! Integration tests for headless server mode.

#![cfg(unix)]

pub mod support;

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::FileTypeExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use mercury_learn::policy::{Policy, Proposal, TargetKind, TargetPolicy};
use mercury_learn::storage::{hash, Storage, TriggerStatus};
use mercury_learn::Changes;
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use serde_json::{json, Value};
use support::{
    cleanup_test_base, client_handshake, register_runtime_dir, register_spawned_mercury_pid,
    unregister_spawned_mercury_pid, CURRENT_PROTOCOL,
};

fn unique_test_dir() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    PathBuf::from(format!(
        "/tmp/mercury-server-test-{}-{nanos}",
        std::process::id()
    ))
}

struct SpawnedMercury {
    _master: Option<Box<dyn MasterPty + Send>>,
    child: Box<dyn Child + Send + Sync>,
}

impl SpawnedMercury {
    fn close_master(&mut self) {
        drop(self._master.take());
    }
}

impl Drop for SpawnedMercury {
    fn drop(&mut self) {
        let pid = self.child.process_id();
        let _ = self.child.kill();
        self.close_master();

        if let Some(pid) = pid {
            let deadline = Instant::now() + Duration::from_secs(2);
            while Instant::now() < deadline {
                let mut status = 0;
                let result =
                    unsafe { libc::waitpid(pid as libc::pid_t, &mut status, libc::WNOHANG) };
                if result == pid as libc::pid_t || result == -1 {
                    break;
                }
                thread::sleep(Duration::from_millis(20));
            }

            unregister_spawned_mercury_pid(Some(pid));
        }
    }
}

fn cleanup_spawned_mercury(spawned: SpawnedMercury, base: PathBuf) {
    drop(spawned);
    cleanup_test_base(&base);
}

fn test_lock() -> MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn wait_for_socket(path: &Path, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if path.exists() && UnixStream::connect(path).is_ok() {
            return;
        }
        thread::sleep(Duration::from_millis(25));
    }
    panic!("socket did not appear at {}", path.display());
}

fn wait_for_file(path: &Path, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if path.exists() && UnixStream::connect(path).is_ok() {
            return;
        }
        thread::sleep(Duration::from_millis(25));
    }
    panic!("socket did not accept connections at {}", path.display());
}

fn spawn_server(
    config_home: &Path,
    runtime_dir: &Path,
    api_socket_path: &Path,
    _client_socket_path: &Path,
) -> SpawnedMercury {
    fs::create_dir_all(config_home.join("mercury")).unwrap();
    fs::create_dir_all(runtime_dir).unwrap();
    register_runtime_dir(runtime_dir);
    fs::write(
        config_home.join("mercury/config.toml"),
        "onboarding = false\n",
    )
    .unwrap();

    let pair = native_pty_system()
        .openpty(PtySize {
            rows: 24,
            cols: 80,
            pixel_width: 0,
            pixel_height: 0,
        })
        .unwrap();

    let mut cmd = CommandBuilder::new(env!("CARGO_BIN_EXE_mercury"));
    cmd.arg("server");
    cmd.env("XDG_CONFIG_HOME", config_home);
    cmd.env(
        "CLAUDE_CONFIG_DIR",
        (config_home).join("test-agent-homes/claude"),
    );
    cmd.env("CODEX_HOME", (config_home).join("test-agent-homes/codex"));
    cmd.env("XDG_RUNTIME_DIR", runtime_dir);
    cmd.env("XDG_DATA_HOME", runtime_dir.join("data"));
    cmd.env("MERCURY_SOCKET_PATH", api_socket_path);
    cmd.env_remove("MERCURY_CLIENT_SOCKET_PATH");
    cmd.env("SHELL", "/bin/sh");
    cmd.env_remove("MERCURY_ENV");

    let child = pair.slave.spawn_command(cmd).unwrap();
    register_spawned_mercury_pid(child.process_id());
    drop(pair.slave);

    SpawnedMercury {
        _master: Some(pair.master),
        child,
    }
}

fn ping_socket(socket_path: &Path) -> String {
    let mut stream = UnixStream::connect(socket_path).expect("should connect to API socket");

    let request = r#"{"id":"1","method":"ping","params":{}}"#;
    writeln!(stream, "{}", request).unwrap();

    let mut reader = BufReader::new(stream);
    let mut response = String::new();
    reader.read_line(&mut response).unwrap();
    response.trim().to_string()
}

fn learn_socket_request(socket_path: &Path, method: &str, params: Value) -> (Value, String) {
    let mut stream = UnixStream::connect(socket_path).expect("should connect to API socket");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    writeln!(
        stream,
        "{}",
        json!({"id":"learn-smoke","method":method,"params":params})
    )
    .unwrap();
    let mut raw = String::new();
    BufReader::new(stream).read_line(&mut raw).unwrap();
    let parsed = serde_json::from_str(&raw).expect("valid Learn response JSON");
    (parsed, raw)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[test]
fn learn_socket_inspects_redacted_change_and_undoes_exact_fixture_bytes() {
    let _lock = test_lock();
    let logical_base = unique_test_dir();
    let base = logical_base
        .parent()
        .unwrap()
        .canonicalize()
        .unwrap()
        .join(logical_base.file_name().unwrap());
    let config_home = base.join("config");
    let runtime_dir = base.join("runtime");
    let api_socket = runtime_dir.join("mercury.sock");
    fs::create_dir_all(&base).unwrap();
    let target = base.join("AGENTS.md");
    let before = b"secret-before\n";
    let after = b"secret-after\n";
    fs::write(&target, before).unwrap();
    let policy = Policy::new(vec![TargetPolicy {
        id: "instructions".into(),
        path: target.clone(),
        kind: TargetKind::Memory,
        max_bytes: 1024,
    }])
    .unwrap();
    let app_dir = if cfg!(debug_assertions) {
        "mercury-dev"
    } else {
        "mercury"
    };
    let storage = Storage::open(&config_home.join(app_dir).join("learn")).unwrap();
    let record = Changes::new(storage)
        .apply(
            &policy,
            true,
            Proposal {
                target_id: "instructions".into(),
                content: String::from_utf8(after.to_vec()).unwrap(),
                reason: "private fixture reason".into(),
                source: "test/session".into(),
            },
            &hash(before),
        )
        .unwrap();
    assert_eq!(fs::read(&target).unwrap(), after);
    let mut trigger_ledger = Storage::open(&config_home.join(app_dir).join("learn")).unwrap();
    trigger_ledger
        .claim_trigger("claude:private-session-1:end")
        .unwrap();
    trigger_ledger
        .finish_trigger("claude:private-session-1:end", TriggerStatus::Succeeded)
        .unwrap();
    drop(trigger_ledger);

    let spawned = spawn_server(
        &config_home,
        &runtime_dir,
        &api_socket,
        &runtime_dir.join("client.sock"),
    );
    wait_for_socket(&api_socket, Duration::from_secs(10));

    let (list, list_raw) = learn_socket_request(&api_socket, "learn.list", json!({"limit": 1}));
    assert_eq!(list["result"]["type"], "learn_list");
    assert_eq!(list["result"]["changes"][0]["id"], record.id);
    assert_eq!(list["result"]["changes"][0]["status"], "applied");
    let (show, show_raw) =
        learn_socket_request(&api_socket, "learn.show", json!({"change_id": record.id}));
    assert_eq!(show["result"]["detail"]["reason_redacted"], true);
    assert_eq!(show["result"]["detail"]["backup_available"], true);
    let (diff, diff_raw) =
        learn_socket_request(&api_socket, "learn.diff", json!({"change_id": record.id}));
    assert_eq!(diff["result"]["diff"]["content_redacted"], true);
    assert_eq!(diff["result"]["diff"]["summary"]["removed_lines"], 1);
    for raw in [&list_raw, &show_raw, &diff_raw] {
        assert!(!raw.contains("secret-before"));
        assert!(!raw.contains("secret-after"));
        assert!(!raw.contains("private fixture reason"));
        assert!(!raw.contains(target.to_str().unwrap()));
    }
    let cli = std::process::Command::new(env!("CARGO_BIN_EXE_mercury"))
        .args(["learn", "list", "--json"])
        .env("XDG_CONFIG_HOME", &config_home)
        .env(
            "CLAUDE_CONFIG_DIR",
            (config_home).join("test-agent-homes/claude"),
        )
        .env("CODEX_HOME", (config_home).join("test-agent-homes/codex"))
        .env("MERCURY_SOCKET_PATH", &api_socket)
        .output()
        .unwrap();
    assert!(cli.status.success(), "Learn CLI failed: {:?}", cli.stderr);
    let cli_list: Value = serde_json::from_slice(&cli.stdout).unwrap();
    assert_eq!(cli_list["result"]["changes"][0]["id"], record.id);
    assert!(!cli
        .stdout
        .windows(before.len())
        .any(|chunk| chunk == before));

    let (undone, _) =
        learn_socket_request(&api_socket, "learn.undo", json!({"change_id": record.id}));
    assert_eq!(undone["result"]["change"]["status"], "undone");
    assert_eq!(fs::read(&target).unwrap(), before);
    let (status, _) = learn_socket_request(&api_socket, "learn.status", json!({}));
    assert_eq!(status["result"]["status"]["changes"]["undone"], 1);
    let trigger = &status["result"]["status"]["recent_triggers"][0];
    assert_eq!(trigger["kind"], "session_end");
    assert_eq!(trigger["status"], "succeeded");
    assert_eq!(trigger["fingerprint"].as_str().unwrap().len(), 16);
    assert!(!status.to_string().contains("private-session-1"));
    let (duplicate_undo, _) =
        learn_socket_request(&api_socket, "learn.undo", json!({"change_id": record.id}));
    assert_eq!(duplicate_undo["error"]["code"], "learn_invalid_state");

    let second = Changes::new(Storage::open(&config_home.join(app_dir).join("learn")).unwrap())
        .apply(
            &policy,
            true,
            Proposal {
                target_id: "instructions".into(),
                content: String::from_utf8(after.to_vec()).unwrap(),
                reason: "second private fixture reason".into(),
                source: "test/session-2".into(),
            },
            &hash(before),
        )
        .unwrap();
    let cli_undo = std::process::Command::new(env!("CARGO_BIN_EXE_mercury"))
        .args(["learn", "undo", &second.id, "--json"])
        .env("XDG_CONFIG_HOME", &config_home)
        .env(
            "CLAUDE_CONFIG_DIR",
            (config_home).join("test-agent-homes/claude"),
        )
        .env("CODEX_HOME", (config_home).join("test-agent-homes/codex"))
        .env("MERCURY_SOCKET_PATH", &api_socket)
        .output()
        .unwrap();
    assert!(
        cli_undo.status.success(),
        "Learn CLI undo failed: {:?}",
        cli_undo.stderr
    );
    let cli_undo_response: Value = serde_json::from_slice(&cli_undo.stdout).unwrap();
    assert_eq!(cli_undo_response["result"]["change"]["status"], "undone");
    assert_eq!(fs::read(&target).unwrap(), before);

    let third = Changes::new(Storage::open(&config_home.join(app_dir).join("learn")).unwrap())
        .apply(
            &policy,
            true,
            Proposal {
                target_id: "instructions".into(),
                content: String::from_utf8(after.to_vec()).unwrap(),
                reason: "third private fixture reason".into(),
                source: "test/session-3".into(),
            },
            &hash(before),
        )
        .unwrap();
    fs::write(&target, b"human-edit\n").unwrap();
    let (conflict, _) =
        learn_socket_request(&api_socket, "learn.undo", json!({"change_id": third.id}));
    assert_eq!(conflict["error"]["code"], "learn_conflict");
    assert_eq!(fs::read(&target).unwrap(), b"human-edit\n");

    cleanup_spawned_mercury(spawned, base);
}

#[test]
fn server_creates_both_sockets() {
    let _lock = test_lock();
    let base = unique_test_dir();
    let config_home = base.join("config");
    let runtime_dir = base.join("runtime");
    let api_socket = runtime_dir.join("mercury.sock");
    let client_socket = runtime_dir.join("mercury-client.sock");

    let spawned = spawn_server(&config_home, &runtime_dir, &api_socket, &client_socket);

    // Wait for both sockets to appear.
    wait_for_socket(&api_socket, Duration::from_secs(10));
    wait_for_file(&client_socket, Duration::from_secs(10));

    // Verify the client socket is a socket file.
    let metadata = fs::metadata(&client_socket).unwrap();
    let file_type = metadata.file_type();
    assert!(
        file_type.is_socket(),
        "client socket should be a socket file"
    );

    // Verify the API socket works.
    let response = ping_socket(&api_socket);
    assert!(
        response.contains("pong"),
        "ping should return pong: {response}"
    );

    cleanup_spawned_mercury(spawned, base);
}

#[test]
fn server_starts_without_terminal() {
    let _lock = test_lock();
    let base = unique_test_dir();
    let config_home = base.join("config");
    let runtime_dir = base.join("runtime");
    let api_socket = runtime_dir.join("mercury.sock");
    let client_socket = runtime_dir.join("mercury-client.sock");

    let spawned = spawn_server(&config_home, &runtime_dir, &api_socket, &client_socket);

    // Wait for the API socket to appear — proves the server started.
    wait_for_socket(&api_socket, Duration::from_secs(10));

    // The server process should be running.
    if let Some(pid) = spawned.child.process_id() {
        let result = unsafe { libc::kill(pid as libc::pid_t, 0) };
        assert_eq!(result, 0, "server process should be running");
    }

    cleanup_spawned_mercury(spawned, base);
}

#[test]
fn server_api_responds_to_ping() {
    let _lock = test_lock();
    let base = unique_test_dir();
    let config_home = base.join("config");
    let runtime_dir = base.join("runtime");
    let api_socket = runtime_dir.join("mercury.sock");
    let client_socket = runtime_dir.join("mercury-client.sock");

    let spawned = spawn_server(&config_home, &runtime_dir, &api_socket, &client_socket);
    wait_for_socket(&api_socket, Duration::from_secs(10));

    // Ping the API socket.
    let response = ping_socket(&api_socket);
    assert!(
        response.contains("pong"),
        "API should respond to ping: {response}"
    );

    cleanup_spawned_mercury(spawned, base);
}

#[test]
fn server_removes_client_socket_on_exit() {
    let _lock = test_lock();
    let base = unique_test_dir();
    let config_home = base.join("config");
    let runtime_dir = base.join("runtime");
    let api_socket = runtime_dir.join("mercury.sock");
    let client_socket = runtime_dir.join("mercury-client.sock");

    let mut spawned = spawn_server(&config_home, &runtime_dir, &api_socket, &client_socket);
    wait_for_socket(&api_socket, Duration::from_secs(10));
    wait_for_file(&client_socket, Duration::from_secs(10));

    // Kill the server.
    let _ = spawned.child.kill();
    spawned.close_master();
    let _ = spawned.child.wait();

    // Give it a moment to clean up.
    thread::sleep(Duration::from_millis(300));

    // The client socket should be removed (best-effort by Drop).
    // If it still exists, it should be stale (not connectable).
    if client_socket.exists() {
        assert!(
            UnixStream::connect(&client_socket).is_err(),
            "stale client socket should not accept connections"
        );
    }

    drop(spawned);
    cleanup_test_base(&base);
}

#[test]
fn server_cleans_up_stale_client_socket() {
    let _lock = test_lock();
    let base = unique_test_dir();
    let config_home = base.join("config");
    let runtime_dir = base.join("runtime");
    let api_socket = runtime_dir.join("mercury.sock");
    let client_socket = runtime_dir.join("mercury-client.sock");

    // Create a stale client socket file (simulating a crashed server).
    fs::create_dir_all(&runtime_dir).unwrap();
    register_runtime_dir(&runtime_dir);
    {
        let _listener = std::os::unix::net::UnixListener::bind(&client_socket).unwrap();
        // Drop the listener so the socket becomes stale.
    }

    // Now start the server — it should clean up the stale socket.
    let spawned = spawn_server(&config_home, &runtime_dir, &api_socket, &client_socket);
    wait_for_socket(&api_socket, Duration::from_secs(10));

    // The API should work.
    let response = ping_socket(&api_socket);
    assert!(
        response.contains("pong"),
        "API should respond to ping: {response}"
    );

    cleanup_spawned_mercury(spawned, base);
}

#[test]
fn server_persists_after_client_disconnect() {
    let _lock = test_lock();
    let base = unique_test_dir();
    let config_home = base.join("config");
    let runtime_dir = base.join("runtime");
    let api_socket = runtime_dir.join("mercury.sock");
    let client_socket = runtime_dir.join("mercury-client.sock");

    let spawned = spawn_server(&config_home, &runtime_dir, &api_socket, &client_socket);
    wait_for_socket(&api_socket, Duration::from_secs(10));
    wait_for_file(&client_socket, Duration::from_secs(10));

    // Connect to the client socket and then immediately disconnect.
    {
        let _stream = UnixStream::connect(&client_socket).expect("should connect to client socket");
        // Immediately drop the connection.
    }

    // Give the server a moment to process the disconnect.
    thread::sleep(Duration::from_millis(200));

    // The server should still be running and the API should still respond.
    let response = ping_socket(&api_socket);
    assert!(
        response.contains("pong"),
        "API should still respond after client disconnect: {response}"
    );

    cleanup_spawned_mercury(spawned, base);
}

#[test]
fn duplicate_server_start_fails_gracefully() {
    let _lock = test_lock();
    let base = unique_test_dir();
    let config_home = base.join("config");
    let runtime_dir = base.join("runtime");
    let api_socket = runtime_dir.join("mercury.sock");
    let client_socket = runtime_dir.join("mercury-client.sock");

    // Start the first server.
    let spawned1 = spawn_server(&config_home, &runtime_dir, &api_socket, &client_socket);
    wait_for_socket(&api_socket, Duration::from_secs(10));

    // Try to start a second server — it should fail.
    let pair = native_pty_system()
        .openpty(PtySize {
            rows: 24,
            cols: 80,
            pixel_width: 0,
            pixel_height: 0,
        })
        .unwrap();

    let mut cmd = CommandBuilder::new(env!("CARGO_BIN_EXE_mercury"));
    cmd.arg("server");
    cmd.env("XDG_CONFIG_HOME", &config_home);
    cmd.env(
        "CLAUDE_CONFIG_DIR",
        (config_home).join("test-agent-homes/claude"),
    );
    cmd.env("CODEX_HOME", (config_home).join("test-agent-homes/codex"));
    cmd.env("XDG_RUNTIME_DIR", &runtime_dir);
    cmd.env("XDG_DATA_HOME", runtime_dir.join("data"));
    cmd.env("MERCURY_SOCKET_PATH", &api_socket);
    cmd.env_remove("MERCURY_CLIENT_SOCKET_PATH");
    cmd.env("SHELL", "/bin/sh");
    cmd.env_remove("MERCURY_ENV");

    let mut child2 = pair.slave.spawn_command(cmd).unwrap();
    register_spawned_mercury_pid(child2.process_id());
    drop(pair.slave);

    // Wait for the second server to exit.
    let exit_status = child2.wait().unwrap();
    unregister_spawned_mercury_pid(child2.process_id());

    // The second server should exit with a non-zero code.
    assert!(!exit_status.success(), "duplicate server start should fail");

    cleanup_spawned_mercury(spawned1, base);
}

#[test]
fn client_handshake_succeeds() {
    let _lock = test_lock();
    let base = unique_test_dir();
    let config_home = base.join("config");
    let runtime_dir = base.join("runtime");
    let api_socket = runtime_dir.join("mercury.sock");
    let client_socket = runtime_dir.join("mercury-client.sock");

    let spawned = spawn_server(&config_home, &runtime_dir, &api_socket, &client_socket);
    wait_for_socket(&api_socket, Duration::from_secs(10));
    wait_for_file(&client_socket, Duration::from_secs(10));

    // Connect to the client socket and perform a handshake.
    let mut stream = UnixStream::connect(&client_socket).expect("should connect to client socket");

    // Send Hello with the current protocol version, 80 cols, 24 rows.
    let (version, error) =
        client_handshake(&mut stream, CURRENT_PROTOCOL, 80, 24).expect("handshake should succeed");

    assert_eq!(
        version, CURRENT_PROTOCOL,
        "server should report current protocol version"
    );
    assert!(
        error.is_none(),
        "handshake should not have an error: {:?}",
        error
    );

    cleanup_spawned_mercury(spawned, base);
}

#[test]
fn client_handshake_rejects_incompatible_version() {
    let _lock = test_lock();
    let base = unique_test_dir();
    let config_home = base.join("config");
    let runtime_dir = base.join("runtime");
    let api_socket = runtime_dir.join("mercury.sock");
    let client_socket = runtime_dir.join("mercury-client.sock");

    let spawned = spawn_server(&config_home, &runtime_dir, &api_socket, &client_socket);
    wait_for_socket(&api_socket, Duration::from_secs(10));
    wait_for_file(&client_socket, Duration::from_secs(10));

    // Connect to the client socket and send Hello with version 0 (pre-persistence).
    let mut stream = UnixStream::connect(&client_socket).expect("should connect to client socket");

    let (version, error) = client_handshake(&mut stream, 0, 80, 24)
        .expect("should read Welcome response even on rejection");

    assert_eq!(
        version, CURRENT_PROTOCOL,
        "server should report its current protocol version"
    );
    assert!(
        error.is_some(),
        "version 0 should be rejected with an error"
    );

    cleanup_spawned_mercury(spawned, base);
}

#[test]
fn client_handshake_clamps_small_terminal_size() {
    let _lock = test_lock();
    let base = unique_test_dir();
    let config_home = base.join("config");
    let runtime_dir = base.join("runtime");
    let api_socket = runtime_dir.join("mercury.sock");
    let client_socket = runtime_dir.join("mercury-client.sock");

    let spawned = spawn_server(&config_home, &runtime_dir, &api_socket, &client_socket);
    wait_for_socket(&api_socket, Duration::from_secs(10));
    wait_for_file(&client_socket, Duration::from_secs(10));

    // Send Hello with 0x0 terminal size — should be clamped.
    let mut stream = UnixStream::connect(&client_socket).expect("should connect to client socket");

    let (version, error) = client_handshake(&mut stream, CURRENT_PROTOCOL, 0, 0)
        .expect("handshake with 0x0 should succeed (server clamps)");

    assert_eq!(version, CURRENT_PROTOCOL);
    assert!(
        error.is_none(),
        "0x0 size should be accepted (clamped): {:?}",
        error
    );

    cleanup_spawned_mercury(spawned, base);
}

#[test]
fn no_hello_client_closed_within_five_seconds() {
    // Client connection that sends no Hello is closed within 5 seconds.
    // The server sets a handshake timeout of 4 seconds to guarantee the connection
    // is closed within the 5-second deadline even with OS overhead.
    let _lock = test_lock();
    let base = unique_test_dir();
    let config_home = base.join("config");
    let runtime_dir = base.join("runtime");
    let api_socket = runtime_dir.join("mercury.sock");
    let client_socket = runtime_dir.join("mercury-client.sock");

    let spawned = spawn_server(&config_home, &runtime_dir, &api_socket, &client_socket);
    wait_for_socket(&api_socket, Duration::from_secs(10));
    wait_for_file(&client_socket, Duration::from_secs(10));

    // Connect but don't send Hello — just a raw connection.
    let mut stream = UnixStream::connect(&client_socket).expect("should connect to client socket");

    // Set a read timeout longer than the handshake timeout so we can detect
    // when the server closes the connection.
    stream
        .set_read_timeout(Some(Duration::from_secs(6)))
        .unwrap();

    let start = Instant::now();

    // Try to read from the stream. The server should close the connection
    // within 5 seconds, causing our read to return with an error (EOF or
    // connection reset).
    let mut buf = [0u8; 1024];
    let result = stream.read(&mut buf);
    let elapsed = start.elapsed();

    // The read should fail (connection closed by server).
    assert!(
        result.is_err() || result.unwrap() == 0,
        "server should close the connection when no Hello is sent"
    );

    // The connection should be closed within 5 seconds.
    assert!(
        elapsed < Duration::from_secs(5),
        "connection should be closed within 5 seconds, took {:?}",
        elapsed
    );

    // Verify the server is still healthy — a proper client can still connect.
    let mut good_stream =
        UnixStream::connect(&client_socket).expect("should connect after no-hello client");
    let (version, error) = client_handshake(&mut good_stream, CURRENT_PROTOCOL, 80, 24)
        .expect("proper handshake should still work after no-hello client");
    assert_eq!(version, CURRENT_PROTOCOL);
    assert!(error.is_none());

    // API should still work.
    let response = ping_socket(&api_socket);
    assert!(
        response.contains("pong"),
        "server should still respond to ping: {response}"
    );

    cleanup_spawned_mercury(spawned, base);
}

fn oversized_line_reply(
    socket_path: &Path,
    line_bytes: usize,
    newline: bool,
) -> (Option<String>, bool) {
    let mut writer = UnixStream::connect(socket_path).expect("should connect to API socket");
    let reader_stream = writer.try_clone().unwrap();
    reader_stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    let handle = thread::spawn(move || {
        let chunk = vec![b'a'; 1024 * 1024];
        let mut sent = 0usize;
        let mut completed = true;
        let prefix = br#"{"id":"big","method":"ping","params":{"pad":""#;
        if writer.write_all(prefix).is_err() {
            return false;
        }
        while sent < line_bytes {
            let take = chunk.len().min(line_bytes - sent);
            if writer.write_all(&chunk[..take]).is_err() {
                completed = false;
                break;
            }
            sent += take;
        }
        if completed && newline {
            completed = writer.write_all(b"\"}}\n").is_ok();
        }
        completed
    });
    let mut raw = String::new();
    let got = BufReader::new(reader_stream).read_line(&mut raw);
    let completed = handle.join().unwrap();
    (got.ok().filter(|n| *n > 0).map(|_| raw), completed)
}

#[test]
fn oversized_request_line_gets_a_structured_error_and_the_server_survives() {
    let _lock = test_lock();
    let base = unique_test_dir();
    let config_home = base.join("config");
    let runtime_dir = base.join("runtime");
    let api_socket = runtime_dir.join("mercury.sock");
    let spawned = spawn_server(
        &config_home,
        &runtime_dir,
        &api_socket,
        &runtime_dir.join("client.sock"),
    );
    wait_for_socket(&api_socket, Duration::from_secs(10));

    // Just above the 24 MiB cap, with a terminating newline: the client can
    // finish writing and must read the stable error, not a bare close.
    let (reply, completed) = oversized_line_reply(&api_socket, 25 * 1024 * 1024, true);
    let reply = reply.expect("server must answer an oversized line before closing");
    let value: Value = serde_json::from_str(&reply).unwrap();
    assert_eq!(value["error"]["code"], "request_too_large", "{reply}");
    assert!(value["error"]["message"]
        .as_str()
        .unwrap()
        .contains("too large"));
    assert!(completed, "bounded drain must let a 25 MiB writer finish");

    // A far larger endless line is also answered, then dropped after the drain cap.
    let (reply, _) = oversized_line_reply(&api_socket, 120 * 1024 * 1024, false);
    let value: Value = serde_json::from_str(&reply.expect("reply for endless line")).unwrap();
    assert_eq!(value["error"]["code"], "request_too_large");

    // Existing limits and old-style ordinary requests are unchanged.
    let (reply, _) = oversized_line_reply(&api_socket, 2 * 1024 * 1024, true);
    let value: Value = serde_json::from_str(&reply.unwrap()).unwrap();
    assert_eq!(value["error"]["code"], "invalid_request");
    assert!(ping_socket(&api_socket).contains("pong"));

    cleanup_spawned_mercury(spawned, base);
}

fn cli_output(
    config_home: &Path,
    runtime_dir: &Path,
    api_socket: &Path,
    args: &[&str],
) -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_mercury"))
        .args(args)
        .env("XDG_CONFIG_HOME", config_home)
        .env("XDG_RUNTIME_DIR", runtime_dir)
        .env("XDG_DATA_HOME", runtime_dir.join("data"))
        .env(
            "CLAUDE_CONFIG_DIR",
            config_home.join("test-agent-homes/claude"),
        )
        .env("CODEX_HOME", config_home.join("test-agent-homes/codex"))
        .env("MERCURY_SOCKET_PATH", api_socket)
        .env_remove("MERCURY_ENV")
        .output()
        .unwrap()
}

#[test]
fn learn_cli_show_diff_text_undo_and_unknown_id_over_a_synthetic_ledger() {
    let _lock = test_lock();
    let logical_base = unique_test_dir();
    let base = logical_base
        .parent()
        .unwrap()
        .canonicalize()
        .unwrap()
        .join(logical_base.file_name().unwrap());
    let config_home = base.join("config");
    let runtime_dir = base.join("runtime");
    let api_socket = runtime_dir.join("mercury.sock");
    fs::create_dir_all(&base).unwrap();
    let target = base.join("AGENTS.md");
    let before = b"line-one\nsecret-before\n";
    let after = b"line-one\nsecret-after\nextra\n";
    fs::write(&target, before).unwrap();
    let policy = Policy::new(vec![TargetPolicy {
        id: "instructions".into(),
        path: target.clone(),
        kind: TargetKind::Memory,
        max_bytes: 1024,
    }])
    .unwrap();
    let app_dir = if cfg!(debug_assertions) {
        "mercury-dev"
    } else {
        "mercury"
    };
    let record = Changes::new(Storage::open(&config_home.join(app_dir).join("learn")).unwrap())
        .apply(
            &policy,
            true,
            Proposal {
                target_id: "instructions".into(),
                content: String::from_utf8(after.to_vec()).unwrap(),
                reason: "private cli reason".into(),
                source: "test/cli".into(),
            },
            &hash(before),
        )
        .unwrap();
    let spawned = spawn_server(
        &config_home,
        &runtime_dir,
        &api_socket,
        &runtime_dir.join("client.sock"),
    );
    wait_for_socket(&api_socket, Duration::from_secs(10));

    let show = cli_output(
        &config_home,
        &runtime_dir,
        &api_socket,
        &["learn", "show", &record.id],
    );
    assert!(show.status.success(), "{:?}", show.stderr);
    let show_text = String::from_utf8(show.stdout).unwrap();
    assert!(
        show_text.contains(&record.id)
            && show_text.contains("applied")
            && show_text.contains("instructions")
    );
    assert!(show_text.contains("reason: [redacted]"));
    let diff = cli_output(
        &config_home,
        &runtime_dir,
        &api_socket,
        &["learn", "diff", &record.id],
    );
    assert!(diff.status.success(), "{:?}", diff.stderr);
    let diff_text = String::from_utf8(diff.stdout).unwrap();
    assert!(
        diff_text.contains("-1 +2 lines") && diff_text.contains("content redacted"),
        "{diff_text}"
    );
    for text in [&show_text, &diff_text] {
        assert!(!text.contains("secret-") && !text.contains("private cli reason"));
        assert!(!text.contains(target.to_str().unwrap()));
    }
    let missing = cli_output(
        &config_home,
        &runtime_dir,
        &api_socket,
        &["learn", "show", "nonexist"],
    );
    assert!(!missing.status.success());
    assert!(String::from_utf8_lossy(&missing.stderr).contains("invalid_learn_id"));

    let undo = cli_output(
        &config_home,
        &runtime_dir,
        &api_socket,
        &["learn", "undo", &record.id],
    );
    assert!(undo.status.success(), "{:?}", undo.stderr);
    assert!(String::from_utf8(undo.stdout).unwrap().contains("undone"));
    assert_eq!(fs::read(&target).unwrap(), before);
    let again = cli_output(
        &config_home,
        &runtime_dir,
        &api_socket,
        &["learn", "undo", &record.id],
    );
    assert!(!again.status.success());
    assert!(String::from_utf8_lossy(&again.stderr).contains("learn_invalid_state"));

    // D03: the same configured path as Instructions only creates a proposal.
    let policy = Policy::new(vec![TargetPolicy {
        id: "instructions".into(),
        path: target.clone(),
        kind: TargetKind::Instructions,
        max_bytes: 1024,
    }])
    .unwrap();
    let proposal = Changes::new(Storage::open(&config_home.join(app_dir).join("learn")).unwrap())
        .apply(
            &policy,
            true,
            Proposal {
                target_id: "instructions".into(),
                content: String::from_utf8(after.to_vec()).unwrap(),
                reason: "private proposal reason".into(),
                source: "test/cli".into(),
            },
            &hash(before),
        )
        .unwrap();
    let review = cli_output(
        &config_home,
        &runtime_dir,
        &api_socket,
        &["learn", "review", &proposal.id],
    );
    assert!(review.status.success(), "{:?}", review.stderr);
    let text = String::from_utf8(review.stdout).unwrap();
    assert!(text.contains("NOT approved or applied"), "{text}");
    assert!(
        text.contains("-secret-before\\n") && text.contains("+secret-after\\n"),
        "{text}"
    );
    assert!(text.contains(&proposal.before_hash) && text.contains(&proposal.after_hash));
    let list = cli_output(
        &config_home,
        &runtime_dir,
        &api_socket,
        &["learn", "list", "--json"],
    );
    let listed: Value = serde_json::from_slice(&list.stdout).unwrap();
    assert_eq!(listed["result"]["changes"][0]["status"], "proposed");
    let undo = cli_output(
        &config_home,
        &runtime_dir,
        &api_socket,
        &["learn", "undo", &proposal.id],
    );
    assert!(!undo.status.success());
    let approve = cli_output(
        &config_home,
        &runtime_dir,
        &api_socket,
        &["learn", "approve", &proposal.id],
    );
    assert_eq!(approve.status.code(), Some(2));
    assert_eq!(fs::read(&target).unwrap(), before);

    cleanup_spawned_mercury(spawned, base);
}

#[test]
fn attention_cli_reports_fake_agent_states_in_text_and_json() {
    let _lock = test_lock();
    let base = unique_test_dir();
    let config_home = base.join("config");
    let runtime_dir = base.join("runtime");
    let api_socket = runtime_dir.join("mercury.sock");
    let spawned = spawn_server(
        &config_home,
        &runtime_dir,
        &api_socket,
        &runtime_dir.join("client.sock"),
    );
    wait_for_socket(&api_socket, Duration::from_secs(10));
    let (created, _) = learn_socket_request(
        &api_socket,
        "workspace.create",
        json!({"cwd": base, "label": "att"}),
    );
    let pane = created["result"]["root_pane"]["pane_id"]
        .as_str()
        .unwrap()
        .to_string();
    let report = |state: &str, seq: u64| {
        let (reply, _) = learn_socket_request(
            &api_socket,
            "pane.report_agent",
            json!({"pane_id": pane, "source": "test", "agent": "pi", "state": state, "seq": seq}),
        );
        assert!(reply.get("error").is_none(), "{reply}");
    };
    let run = |args: &[&str]| {
        let out = cli_output(&config_home, &runtime_dir, &api_socket, args);
        assert!(out.status.success(), "{:?}", out.stderr);
        String::from_utf8(out.stdout).unwrap()
    };

    // Working agents need no attention; blocked needs you; idle after work is unseen.
    report("working", 1);
    assert!(
        run(&["attention", "--json"]).trim() == "[]" || {
            let v: Value = serde_json::from_str(&run(&["attention", "--json"])).unwrap();
            v.as_array()
                .unwrap()
                .iter()
                .all(|e| e["pane_id"] != json!(pane) || e["attention"] != "needs_you")
        }
    );
    report("blocked", 2);
    let text = run(&["attention"]);
    assert!(
        text.contains(&pane) && text.contains("precisa de voc"),
        "{text}"
    );
    let entries: Value = serde_json::from_str(&run(&["attention", "--json"])).unwrap();
    let entry = entries
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["pane_id"] == json!(pane))
        .unwrap();
    assert_eq!(entry["attention"], "needs_you");
    report("working", 3);
    report("idle", 4);
    let entries: Value = serde_json::from_str(&run(&["attention", "--json"])).unwrap();
    let entry = entries
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["pane_id"] == json!(pane))
        .unwrap();
    assert_eq!(entry["attention"], "finished_unseen");
    assert!(run(&["attention"]).contains("terminou"));
    run(&["attention", "--mark-seen"]);
    let entries: Value = serde_json::from_str(&run(&["attention", "--json"])).unwrap();
    assert!(entries
        .as_array()
        .unwrap()
        .iter()
        .all(|e| e["pane_id"] != json!(pane)));

    cleanup_spawned_mercury(spawned, base);
}
