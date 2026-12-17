use super::*;
use std::ffi::OsString;

struct Environment(Vec<(&'static str, Option<OsString>)>);
impl Environment {
    fn save(names: &[&'static str]) -> Self {
        Self(
            names
                .iter()
                .map(|name| (*name, std::env::var_os(name)))
                .collect(),
        )
    }
}
impl Drop for Environment {
    fn drop(&mut self) {
        for (name, value) in &self.0 {
            match value {
                Some(value) => std::env::set_var(name, value),
                None => std::env::remove_var(name),
            }
        }
    }
}

#[test]
fn invalid_xdg_defaults_and_explicit_config_override() {
    let _lock = crate::config::test_config_env_lock().lock().unwrap();
    let _environment = Environment::save(&[
        "HOME",
        "XDG_CONFIG_HOME",
        "XDG_STATE_HOME",
        CONFIG_PATH_ENV_VAR,
    ]);
    let home = std::env::temp_dir().join(format!("mercury-path-security-{}", std::process::id()));
    std::env::set_var("HOME", &home);
    for value in ["", "relative", "./", "../checkout"] {
        std::env::set_var("XDG_CONFIG_HOME", value);
        std::env::set_var("XDG_STATE_HOME", value);
        assert_eq!(config_dir(), platform_config_dir());
        assert_eq!(state_dir(), platform_state_dir());
        std::env::set_var(CONFIG_PATH_ENV_VAR, "explicit/config.toml");
        assert_eq!(config_path(), PathBuf::from("explicit/config.toml"));
    }
    std::env::remove_var(CONFIG_PATH_ENV_VAR);
    std::env::set_var("XDG_CONFIG_HOME", &home);
    std::env::set_var("XDG_STATE_HOME", &home);
    assert_eq!(config_dir(), home.join(app_dir_name()));
    assert_eq!(state_dir(), home.join(app_dir_name()));
    std::env::remove_var("XDG_CONFIG_HOME");
    std::env::remove_var("XDG_STATE_HOME");
    assert_eq!(config_dir(), platform_config_dir());
    assert_eq!(state_dir(), platform_state_dir());
}
