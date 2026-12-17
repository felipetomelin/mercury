#[cfg(test)]
mod privacy_regression {
    use crate::logging::{fs, rotated_log_path, RotatingFileState};
    use std::io::Write;
    use std::os::unix::fs::{symlink, PermissionsExt};

    #[test]
    fn current_and_rotated_logs_remain_private() {
        let dir = std::env::temp_dir().join(format!("log-privacy-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.log");
        fs::write(&path, b"old secret").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        let mut state = RotatingFileState {
            path: path.clone(),
            max_bytes: 12,
            retained_files: 2,
            file: None,
            current_size: 0,
            disabled: false,
        };
        let old_archive = rotated_log_path(&path, 2);
        fs::write(&old_archive, b"older secret").unwrap();
        fs::set_permissions(&old_archive, fs::Permissions::from_mode(0o644)).unwrap();
        state.open_current_file().unwrap();
        assert_eq!(
            fs::metadata(&old_archive).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        state.rotate_if_needed(20).unwrap();
        state
            .file
            .as_mut()
            .unwrap()
            .write_all(b"new secret")
            .unwrap();
        for file in [&path, &rotated_log_path(&path, 1)] {
            assert_eq!(
                fs::metadata(file).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        drop(state);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn log_symlink_is_rejected_without_touching_its_target() {
        let dir = std::env::temp_dir().join(format!("log-symlink-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.log");
        let target = dir.join("outside");
        fs::write(&target, b"keep").unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o644)).unwrap();
        symlink(&target, &path).unwrap();
        let mut state = RotatingFileState {
            path,
            max_bytes: 12,
            retained_files: 2,
            file: None,
            current_size: 0,
            disabled: false,
        };
        assert!(state.open_current_file().is_err());
        assert_eq!(fs::read(&target).unwrap(), b"keep");
        assert_eq!(
            fs::metadata(&target).unwrap().permissions().mode() & 0o777,
            0o644
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
