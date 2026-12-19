use super::*;

#[cfg(unix)]
#[test]
fn hook_install_refuses_symlink_without_changing_target() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let dir = std::env::temp_dir().join(format!("mercury-hook-symlink-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let target = dir.join("victim");
    let link = dir.join("hook");
    fs::write(&target, b"original").unwrap();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o600)).unwrap();
    symlink(&target, &link).unwrap();
    assert!(write_executable_hook(&link, b"new").is_err());
    assert_eq!(fs::read(&target).unwrap(), b"original");
    assert_eq!(
        fs::metadata(&target).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert!(make_executable(&link).is_err());
    assert_eq!(
        fs::metadata(&target).unwrap().permissions().mode() & 0o777,
        0o600
    );
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn hook_install_atomically_replaces_inode_and_preserves_old_open_file() {
    use std::io::Read;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let dir = std::env::temp_dir().join(format!("mercury-hook-atomic-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("hook");
    fs::write(&path, b"old script").unwrap();
    let old_inode = fs::metadata(&path).unwrap().ino();
    let mut old = fs::File::open(&path).unwrap();
    write_executable_hook(&path, b"new script").unwrap();
    assert_ne!(fs::metadata(&path).unwrap().ino(), old_inode);
    let mut contents = String::new();
    old.read_to_string(&mut contents).unwrap();
    assert_eq!(contents, "old script");
    assert_eq!(fs::read(&path).unwrap(), b"new script");
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o755
    );
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    fs::remove_dir_all(dir).unwrap();
}
