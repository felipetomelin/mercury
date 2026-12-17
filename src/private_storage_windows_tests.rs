use super::*;
use std::os::windows::io::AsRawHandle;
use windows_sys::Win32::Security::{
    GetKernelObjectSecurity, DACL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION,
};

fn security(file: &File) -> Vec<u8> {
    let mut needed = 0;
    let flags = OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;
    unsafe {
        GetKernelObjectSecurity(
            file.as_raw_handle(),
            flags,
            std::ptr::null_mut(),
            0,
            &mut needed,
        );
    }
    assert!(needed > 0);
    let mut buffer = vec![0usize; (needed as usize).div_ceil(std::mem::size_of::<usize>())];
    assert_ne!(
        unsafe {
            GetKernelObjectSecurity(
                file.as_raw_handle(),
                flags,
                buffer.as_mut_ptr().cast(),
                needed,
                &mut needed,
            )
        },
        0
    );
    unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), needed as usize) }.to_vec()
}

#[test]
fn owned_log_creation_append_and_reopen_preserve_bytes() {
    let path = std::env::temp_dir().join(random_name().unwrap());
    open_append(&path).unwrap().write_all(b"first").unwrap();
    open_append(&path).unwrap().write_all(b"second").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"firstsecond");
    fs::remove_file(path).unwrap();
}

#[test]
fn existing_owned_log_can_be_hardened_and_reopened() {
    let path = std::env::temp_dir().join(random_name().unwrap());
    fs::write(&path, b"existing").unwrap();
    open_append(&path).unwrap().write_all(b"+append").unwrap();
    open_append(&path).unwrap().write_all(b"+reopen").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"existing+append+reopen");
    fs::remove_file(path).unwrap();
}

#[test]
fn owned_log_accepts_queryable_impersonation_token() {
    use windows_sys::Win32::Security::{ImpersonateSelf, RevertToSelf, SecurityImpersonation};
    std::thread::spawn(|| {
        struct Revert;
        impl Drop for Revert {
            fn drop(&mut self) {
                assert_ne!(unsafe { RevertToSelf() }, 0);
            }
        }
        assert_ne!(unsafe { ImpersonateSelf(SecurityImpersonation) }, 0);
        let _revert = Revert;
        let path = std::env::temp_dir().join(random_name().unwrap());
        fs::write(&path, b"before").unwrap();
        open_append(&path).unwrap().write_all(b"+after").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"before+after");
        fs::remove_file(path).unwrap();
    })
    .join()
    .unwrap();
}

#[test]
fn anonymous_impersonation_does_not_fall_back_to_process_owner() {
    use windows_sys::Win32::{
        Security::{ImpersonateAnonymousToken, RevertToSelf},
        System::Threading::GetCurrentThread,
    };
    std::thread::spawn(|| {
        let path = std::env::temp_dir().join(random_name().unwrap());
        fs::write(&path, b"unchanged").unwrap();
        let file = File::open(&path).unwrap();
        let before = security(&file);
        assert_ne!(unsafe { ImpersonateAnonymousToken(GetCurrentThread()) }, 0);
        // Do not perform path operations under anonymous impersonation. This
        // exercises identity selection with an already pinned handle.
        let result = verify_windows_owner(&file);
        assert_ne!(unsafe { RevertToSelf() }, 0);
        assert!(result.is_err(), "must not silently use the process token");
        assert_eq!(security(&file), before);
        assert_eq!(fs::read(&path).unwrap(), b"unchanged");
        drop(file);
        fs::remove_file(path).unwrap();
    })
    .join()
    .unwrap();
}

// Provision a disposable regular single-link file owned by a DIFFERENT account,
// granting the test identity read, append, READ_CONTROL and WRITE_DAC. No admin
// privilege is needed by the test itself. Never point this at a personal log.
#[test]
#[ignore = "requires a disposable foreign-owner fixture: MERCURY_FOREIGN_OWNER_LOG"]
fn foreign_owned_log_is_rejected_without_changing_owner_dacl_or_bytes() {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_APPEND_DATA;
    let path = std::path::PathBuf::from(
        std::env::var_os("MERCURY_FOREIGN_OWNER_LOG").expect("provision foreign-owner fixture"),
    );
    // Prove the fixture grants all requested rights: an open denial is NOT proof
    // of the owner check. Hold this handle across the production operation.
    let handle = OpenOptions::new()
        .access_mode(FILE_APPEND_DATA | 0x0002_0000 | 0x0004_0000)
        .open(&path)
        .unwrap();
    let before_security = security(&handle);
    let before_bytes = fs::read(&path).unwrap();
    let error = open_append(&path).expect_err("foreign owner must be rejected");
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    assert_eq!(
        error.to_string(),
        "private log is not owned by the effective user"
    );
    assert_eq!(security(&handle), before_security);
    assert_eq!(fs::read(&path).unwrap(), before_bytes);
}
