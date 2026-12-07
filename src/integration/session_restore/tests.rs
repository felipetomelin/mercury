use super::*;
use std::ffi::OsString;
struct Fixture {
    root: PathBuf,
    env: Vec<(&'static str, Option<OsString>)>,
    _guard: super::super::env::IntegrationEnvLock,
}
impl Fixture {
    fn new() -> Self {
        let guard = super::super::env::integration_env_lock();
        let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "mercury-restore-setup-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        let env = ["CLAUDE_CONFIG_DIR", "CODEX_HOME", "PATH"]
            .into_iter()
            .map(|key| (key, std::env::var_os(key)))
            .collect();
        std::env::set_var("CLAUDE_CONFIG_DIR", root.join("claude"));
        std::env::set_var("CODEX_HOME", root.join("codex"));
        Self {
            root,
            env,
            _guard: guard,
        }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        for (key, value) in &self.env {
            match value {
                Some(v) => std::env::set_var(key, v),
                None => std::env::remove_var(key),
            }
        }
        let _ = fs::remove_dir_all(&self.root);
    }
}
#[test]
fn fresh_install_repairs_missing_registration_and_preserves_user_hooks() {
    let _f = Fixture::new();
    for target in [IntegrationTarget::Claude, IntegrationTarget::Codex] {
        let root = home(target).unwrap().unwrap();
        fs::create_dir_all(&root).unwrap();
        let config = root.join(if target == IntegrationTarget::Claude {
            "settings.json"
        } else {
            "hooks.json"
        });
        fs::write(&config,r#"{"user_setting":"keep","statusLine":{"type":"command","command":"echo my-status"},"hooks":{"SessionStart":[{"hooks":[{"type":"command","command":"echo user-hook"}]}]}}"#).unwrap();
        assert!(prepare(target).unwrap());
        let hook = hook_path(target, &root);
        assert!(registration_current(target, &hook));
        let before = fs::read(&config).unwrap();
        let modified = fs::metadata(&hook).unwrap().modified().unwrap();
        assert!(!prepare(target).unwrap());
        assert_eq!(fs::read(&config).unwrap(), before);
        assert_eq!(fs::metadata(&hook).unwrap().modified().unwrap(), modified);
        let data = fs::read_to_string(&config).unwrap();
        assert!(data.contains("echo user-hook"));
        assert!(data.contains("user_setting"));
        let data: serde_json::Value = serde_json::from_str(&data).unwrap();
        assert_eq!(data["statusLine"]["command"], "echo my-status");
        fs::write(&config, "{}").unwrap();
        assert!(prepare(target).unwrap());
        assert!(registration_current(target, &hook));
        if target == IntegrationTarget::Codex {
            fs::write(root.join("config.toml"), "[features]\nhooks = false\n").unwrap();
            assert!(!registration_current(target, &hook));
            assert!(prepare(target).unwrap());
            assert!(registration_current(target, &hook));
        }
    }
}
#[test]
fn explicit_uninstall_survives_restart_and_explicit_install_reenables() {
    let _f = Fixture::new();
    let target = IntegrationTarget::Codex;
    prepare(target).unwrap();
    super::super::uninstall_target(target).unwrap();
    assert!(disabled(target).unwrap());
    let root = home(target).unwrap().unwrap();
    assert!(root.join(DISABLED).exists());
    super::super::install_target(target).unwrap();
    assert!(!disabled(target).unwrap());
    assert!(registration_current(target, &hook_path(target, &root)));
}
#[test]
fn opt_out_and_missing_cli_do_not_create_provider_configuration() {
    let f = Fixture::new();
    let mut config = SessionConfig {
        resume_agents_on_restore: false,
        ..Default::default()
    };
    assert!(ensure(&config).is_empty());
    assert!(!f.root.join("codex").exists());
    config.resume_agents_on_restore = true;
    config.auto_install_agent_integrations = false;
    assert!(ensure(&config).is_empty());
    assert!(!f.root.join("claude").exists());
    config.auto_install_agent_integrations = true;
    std::env::set_var("PATH", f.root.join("empty-path"));
    assert!(ensure(&config).is_empty());
    assert!(!f.root.join("codex").exists());
}
#[test]
fn invalid_user_configuration_and_unmanaged_asset_are_not_overwritten() {
    let _f = Fixture::new();
    let root = home(IntegrationTarget::Codex).unwrap().unwrap();
    fs::create_dir_all(&root).unwrap();
    let config = root.join("hooks.json");
    fs::write(&config, "{invalid").unwrap();
    assert!(prepare(IntegrationTarget::Codex).is_err());
    assert_eq!(fs::read_to_string(&config).unwrap(), "{invalid");
    let hook = hook_path(IntegrationTarget::Codex, &root);
    fs::write(&hook, "user-owned script").unwrap();
    assert!(prepare(IntegrationTarget::Codex).is_err());
    assert_eq!(fs::read_to_string(&hook).unwrap(), "user-owned script");
    let invalid = "private_setting = \"fixture-private-value";
    fs::write(root.join("config.toml"), invalid).unwrap();
    let error = prepare(IntegrationTarget::Codex).unwrap_err();
    assert!(!error.to_string().contains("fixture-private-value"));
    assert_eq!(
        fs::read_to_string(root.join("config.toml")).unwrap(),
        invalid
    );
}
#[cfg(unix)]
#[test]
fn setup_reports_a_visible_warning_and_respects_provider_disable() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new();
    let bin = f.root.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let exe = bin.join("codex");
    fs::write(&exe, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(&exe, fs::Permissions::from_mode(0o700)).unwrap();
    std::env::set_var("PATH", &bin);
    let config = SessionConfig::default();
    let warnings = ensure(&config);
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("integration install codex"));
    set_disabled(IntegrationTarget::Codex, true).unwrap();
    assert!(ensure(&config).is_empty());
    assert!(!hook_path(IntegrationTarget::Codex, &f.root.join("codex")).exists());
}
