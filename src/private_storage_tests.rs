use super::*;
use std::os::unix::fs::PermissionsExt;

fn fixture(label: &str) -> std::path::PathBuf {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "mercury-private-{label}-{}-{nonce}",
        std::process::id()
    ));
    fs::create_dir_all(&root).unwrap();
    root
}

#[test]
fn failed_publication_preserves_target_and_cleans_staging() {
    let root = fixture("failed");
    let target = root.join("directory");
    fs::create_dir(&target).unwrap();
    fs::write(target.join("keep"), b"original").unwrap();
    assert!(write(&target, b"replacement").is_err());
    assert_eq!(fs::read(target.join("keep")).unwrap(), b"original");
    assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn concurrent_private_replacements_publish_only_complete_payloads() {
    let root = fixture("parallel");
    let path = root.join("data.json");
    let workers: Vec<_> = (0..8u8)
        .map(|byte| {
            let path = path.clone();
            std::thread::spawn(move || write(&path, &vec![byte; 8192]).unwrap())
        })
        .collect();
    for worker in workers {
        worker.join().unwrap();
    }
    let bytes = fs::read(&path).unwrap();
    assert_eq!(bytes.len(), 8192);
    assert!(bytes.iter().all(|byte| *byte == bytes[0]));
    assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn hardlinked_logs_are_rejected_before_permission_or_content_changes() {
    let root = fixture("hardlink");
    let outside = root.join("outside");
    let log = root.join("log");
    fs::write(&outside, b"unchanged").unwrap();
    fs::set_permissions(&outside, fs::Permissions::from_mode(0o644)).unwrap();
    fs::hard_link(&outside, &log).unwrap();
    assert!(open_append(&log).is_err());
    assert_eq!(fs::read(&outside).unwrap(), b"unchanged");
    assert_eq!(
        fs::metadata(&outside).unwrap().permissions().mode() & 0o777,
        0o644
    );
    fs::remove_dir_all(root).unwrap();
}

#[cfg(target_os = "macos")]
#[test]
fn macos_inherited_acl_is_removed_before_private_publication() {
    use std::os::fd::AsRawFd;
    unsafe extern "C" {
        fn acl_get_fd(fd: libc::c_int) -> *mut libc::c_void;
        fn acl_to_text(acl: *mut libc::c_void, length: *mut libc::ssize_t) -> *mut libc::c_char;
        fn acl_free(acl: *mut libc::c_void) -> libc::c_int;
    }
    let root = fixture("acl");
    let status = std::process::Command::new("/bin/chmod").args(["+a", "everyone allow read,write,append,readattr,writeattr,readextattr,writeextattr,readsecurity,file_inherit,directory_inherit"]).arg(&root).status().unwrap();
    assert!(status.success());
    let inherited = root.join("inherited");
    fs::write(&inherited, b"synthetic").unwrap();
    let inherited_file = File::open(&inherited).unwrap();
    let inherited_acl = unsafe { acl_get_fd(inherited_file.as_raw_fd()) };
    assert!(
        !inherited_acl.is_null(),
        "fixture must actually inherit the ACL"
    );
    unsafe {
        acl_free(inherited_acl);
    }
    let path = root.join("private.json");
    write(&path, b"secret").unwrap();
    let log = root.join("private.log");
    open_append(&log).unwrap().write_all(b"first").unwrap();
    open_append(&log).unwrap().write_all(b"second").unwrap();
    assert_eq!(fs::read(&log).unwrap(), b"firstsecond");
    for path in [&path, &log] {
        let file = File::open(path).unwrap();
        let acl = unsafe { acl_get_fd(file.as_raw_fd()) };
        if acl.is_null() {
            // Darwin represents an absent extended ACL as ENOENT, not an empty list.
            assert_eq!(
                io::Error::last_os_error().raw_os_error(),
                Some(libc::ENOENT)
            );
        } else {
            let text = unsafe { acl_to_text(acl, std::ptr::null_mut()) };
            assert!(!text.is_null());
            let text_value = unsafe { std::ffi::CStr::from_ptr(text) }
                .to_string_lossy()
                .into_owned();
            unsafe {
                acl_free(text.cast());
                acl_free(acl);
            }
            assert!(
                !text_value.contains("allow"),
                "unexpected ACL: {text_value}"
            );
        }
    }
    fs::remove_dir_all(root).unwrap();
}
