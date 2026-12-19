#[test]
fn no_home_does_not_use_shared_temporary_directories() {
    const CHILD: &str = "MERCURY_TEST_MISSING_HOME";
    if let Ok(kind) = std::env::var(CHILD) {
        // Run only in the child: no process-global environment mutations in the test runner.
        match kind.as_str() {
            "config" => {
                super::config_dir();
            }
            "state" => {
                super::state_dir();
            }
            "socket" => {
                crate::session::api_socket_path_for(None);
            }
            _ => unreachable!(),
        }
        return;
    }
    for kind in ["config", "state", "socket"] {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "config::io::missing_home_tests::no_home_does_not_use_shared_temporary_directories",
                "--nocapture",
            ])
            .env(CHILD, kind)
            .env_remove("HOME")
            .env_remove("XDG_CONFIG_HOME")
            .env_remove("XDG_STATE_HOME")
            .env_remove("APPDATA")
            .env_remove("LOCALAPPDATA")
            .env_remove("USERPROFILE")
            .output()
            .unwrap();
        assert!(
            !output.status.success(),
            "{kind}: no HOME must fail instead of using shared temporary paths"
        );
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("HOME is not set"),
            "{kind}: {:?}",
            output
        );
    }
}
