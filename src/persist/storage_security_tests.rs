use super::*;
use std::os::unix::fs::{symlink, PermissionsExt};

fn fixture(label: &str) -> PathBuf {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "mercury-storage-{label}-{}-{nonce}",
        std::process::id()
    ));
    std::fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn private_replacements_and_new_directories() {
    let root = fixture("mode");
    let path = root.join("nested").join("state.json");
    save_json_to_path(&path, &"secret").unwrap();
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        std::fs::metadata(path.parent().unwrap())
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o700
    );
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    save_json_to_path(&path, &"replacement").unwrap();
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn fixed_staging_symlink_cannot_truncate_another_file() {
    let root = fixture("staging");
    let path = root.join("state.json");
    let outside = root.join("outside");
    std::fs::write(&outside, b"keep").unwrap();
    symlink(&outside, path.with_extension("json.tmp")).unwrap();
    save_json_to_path(&path, &"secret").unwrap();
    assert_eq!(std::fs::read(&outside).unwrap(), b"keep");
    assert!(!std::fs::symlink_metadata(&path)
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(std::fs::read_to_string(path).unwrap(), "\"secret\"");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn final_stow_symlink_survives_private_atomic_replacement() {
    let root = fixture("stow");
    let path = root.join("state.json");
    let target = root.join("stow").join("state.json");
    symlink("stow/state.json", &path).unwrap();
    save_json_to_path(&path, &"secret").unwrap();
    assert!(std::fs::symlink_metadata(&path)
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "\"secret\"");
    assert_eq!(
        std::fs::metadata(target).unwrap().permissions().mode() & 0o777,
        0o600
    );
    std::fs::remove_dir_all(root).unwrap();
}
