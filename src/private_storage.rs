//! Private persistence shared by session checkpoints, plugin registry and logs.
use std::fs::{self, File, OpenOptions};
#[cfg(unix)]
use std::io::Read;
use std::io::{self, Write};
use std::path::Path;

#[cfg(all(test, unix))]
#[path = "private_storage_tests.rs"]
mod tests;

#[cfg(all(test, windows))]
#[path = "private_storage_windows_tests.rs"]
mod windows_tests;

/// Only directories created by us get a private mode. Do not chmod existing
/// ancestors: a stow target may intentionally live in a shared directory.
pub(crate) fn create_directory(path: &Path) -> io::Result<()> {
    if path.as_os_str().is_empty() || path.is_dir() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        create_directory(parent)?;
    }
    #[cfg(unix)]
    let result = {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o700).create(path)
    };
    #[cfg(not(unix))]
    let result = crate::platform::create_remote_private_dir(path);
    match result {
        Ok(()) => {
            #[cfg(target_os = "macos")]
            {
                use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
                let directory = OpenOptions::new()
                    .read(true)
                    .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
                    .open(path)?;
                if directory.metadata()?.uid() != unsafe { libc::geteuid() } {
                    return Err(io::Error::other(
                        "private directory is not owned by this user",
                    ));
                }
                clear_inherited_acl(&directory)?;
            }
            Ok(())
        }
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists && path.is_dir() => Ok(()),
        result => result,
    }
}

fn random_name() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    #[cfg(unix)]
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    #[cfg(windows)]
    {
        #[link(name = "bcrypt")]
        unsafe extern "system" {
            fn BCryptGenRandom(
                algorithm: *mut std::ffi::c_void,
                buffer: *mut u8,
                length: u32,
                flags: u32,
            ) -> i32;
        }
        // BCRYPT_USE_SYSTEM_PREFERRED_RNG; fail closed if OS randomness fails.
        if unsafe {
            BCryptGenRandom(
                std::ptr::null_mut(),
                bytes.as_mut_ptr(),
                bytes.len() as u32,
                2,
            )
        } < 0
        {
            return Err(io::Error::other("could not obtain storage randomness"));
        }
    }
    #[cfg(not(any(unix, windows)))]
    return Err(io::Error::other(
        "private staging is unsupported on this platform",
    ));
    Ok(format!(
        ".mercury-write-{:032x}",
        u128::from_le_bytes(bytes)
    ))
}

#[cfg(unix)]
fn harden(file: &File) -> io::Result<()> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.uid() != unsafe { libc::geteuid() } || metadata.nlink() != 1
    {
        return Err(io::Error::other(
            "private storage must be an owned regular file with one link",
        ));
    }
    file.set_permissions(fs::Permissions::from_mode(0o600))?;
    clear_inherited_acl(file)?;
    Ok(())
}

#[cfg(unix)]
fn clear_inherited_acl(file: &File) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        use std::os::fd::AsRawFd;
        unsafe extern "C" {
            fn acl_init(count: libc::c_int) -> *mut libc::c_void;
            fn acl_set_fd(fd: libc::c_int, acl: *mut libc::c_void) -> libc::c_int;
            fn acl_free(acl: *mut libc::c_void) -> libc::c_int;
        }
        // Clear inherited extended ACLs before the first byte is written.
        let acl = unsafe { acl_init(0) };
        if acl.is_null() {
            return Err(io::Error::last_os_error());
        }
        let status = unsafe { acl_set_fd(file.as_raw_fd(), acl) };
        let error = io::Error::last_os_error();
        unsafe { acl_free(acl) };
        if status != 0 {
            return Err(error);
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = file;
    Ok(())
}

#[cfg(any(unix, windows))]
fn create_append(path: &Path) -> io::Result<File> {
    // The platform's exclusive private creator suppresses inherited ACLs AT
    // creation. Clearing a public ACL afterwards cannot revoke a raced reader.
    let file = crate::platform::create_config_temporary(path, true)?;
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        let flags = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETFL) };
        if flags < 0
            || unsafe { libc::fcntl(file.as_raw_fd(), libc::F_SETFL, flags | libc::O_APPEND) } < 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(file)
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::{AsRawHandle, FromRawHandle};
        use windows_sys::Win32::{
            Foundation::INVALID_HANDLE_VALUE,
            Storage::FileSystem::{
                ReOpenFile, FILE_APPEND_DATA, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
            },
        };
        let handle = unsafe {
            ReOpenFile(
                file.as_raw_handle(),
                FILE_APPEND_DATA | 0x0002_0000 | 0x0004_0000,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                0,
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        Ok(unsafe { File::from_raw_handle(handle) })
    }
}

/// Compare the pinned object's owner to TokenUser of the effective identity.
/// OpenAsSelf affects token-query authorization, not which token is returned.
#[cfg(windows)]
fn verify_windows_owner(file: &File) -> io::Result<()> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::{
        Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_NO_TOKEN},
        Security::{
            EqualSid, GetKernelObjectSecurity, GetSecurityDescriptorOwner, GetTokenInformation,
            TokenUser, OWNER_SECURITY_INFORMATION, TOKEN_QUERY, TOKEN_USER,
        },
        System::Threading::{
            GetCurrentProcess, GetCurrentThread, OpenProcessToken, OpenThreadToken,
        },
    };
    let mut token = std::ptr::null_mut();
    if unsafe { OpenThreadToken(GetCurrentThread(), TOKEN_QUERY, 1, &mut token) } == 0 {
        let error = io::Error::last_os_error();
        // Only absence of impersonation permits falling back to the process.
        // Anonymous/inaccessible thread tokens fail closed instead.
        if error.raw_os_error() != Some(ERROR_NO_TOKEN as i32) {
            return Err(error);
        }
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
    }
    let token = unsafe { OwnedHandle::from_raw_handle(token) };
    let mut needed = 0;
    if unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            std::ptr::null_mut(),
            0,
            &mut needed,
        )
    } != 0
        || io::Error::last_os_error().raw_os_error() != Some(ERROR_INSUFFICIENT_BUFFER as i32)
    {
        return Err(io::Error::other("could not size effective token user"));
    }
    // Win32 structures contain pointers; byte vectors do not guarantee alignment.
    let mut user = vec![0usize; (needed as usize).div_ceil(std::mem::size_of::<usize>())];
    if unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            user.as_mut_ptr().cast(),
            needed,
            &mut needed,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    needed = 0;
    if unsafe {
        GetKernelObjectSecurity(
            file.as_raw_handle(),
            OWNER_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            0,
            &mut needed,
        )
    } != 0
        || io::Error::last_os_error().raw_os_error() != Some(ERROR_INSUFFICIENT_BUFFER as i32)
    {
        return Err(io::Error::other("could not size private log owner"));
    }
    let mut descriptor = vec![0usize; (needed as usize).div_ceil(std::mem::size_of::<usize>())];
    if unsafe {
        GetKernelObjectSecurity(
            file.as_raw_handle(),
            OWNER_SECURITY_INFORMATION,
            descriptor.as_mut_ptr().cast(),
            needed,
            &mut needed,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    let mut owner = std::ptr::null_mut();
    let mut defaulted = 0;
    if unsafe {
        GetSecurityDescriptorOwner(descriptor.as_mut_ptr().cast(), &mut owner, &mut defaulted)
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    // Both backing buffers remain alive through EqualSid. A missing owner is
    // never a match; do not take ownership or repair another user's file.
    let user = unsafe { &*user.as_ptr().cast::<TOKEN_USER>() };
    if owner.is_null() || unsafe { EqualSid(owner, user.User.Sid) } == 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "private log is not owned by the effective user",
        ));
    }
    Ok(())
}

/// Append without truncation or following a leaf link; harden old logs too.
pub(crate) fn open_append(path: &Path) -> io::Result<File> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let open = || {
            OpenOptions::new()
                .append(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                .open(path)
        };
        let file = match open() {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => match create_append(path) {
                Ok(file) => file,
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => open()?,
                Err(error) => return Err(error),
            },
            Err(error) => return Err(error),
        };
        harden(&file)?;
        Ok(file)
    }
    #[cfg(windows)]
    {
        use interprocess::os::windows::security_descriptor::{
            AsSecurityDescriptorExt as _, SecurityDescriptor,
        };
        use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
        use windows_sys::Win32::{
            Security::{
                SetKernelObjectSecurity, DACL_SECURITY_INFORMATION,
                PROTECTED_DACL_SECURITY_INFORMATION, SECURITY_ATTRIBUTES,
            },
            Storage::FileSystem::{
                GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, FILE_APPEND_DATA,
                FILE_FLAG_OPEN_REPARSE_POINT,
            },
        };
        let open = || {
            OpenOptions::new()
                .append(true)
                .access_mode(FILE_APPEND_DATA | 0x0002_0000 | 0x0004_0000) // READ_CONTROL | WRITE_DAC
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
                .open(path)
        };
        let file = match open() {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => match create_append(path) {
                Ok(file) => file,
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => open()?,
                Err(error) => return Err(error),
            },
            Err(error) => return Err(error),
        };
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
            return Err(io::Error::last_os_error());
        }
        if !file.metadata()?.is_file()
            || info.dwFileAttributes & 0x400 != 0
            || info.nNumberOfLinks != 1
        {
            return Err(io::Error::other(
                "private log must be a regular non-reparse file with one link",
            ));
        }
        verify_windows_owner(&file)?;
        let sddl = widestring::U16CString::from_str("D:P(A;;GA;;;SY)(A;;GA;;;OW)")
            .map_err(io::Error::other)?;
        let descriptor = SecurityDescriptor::deserialize(&sddl)?;
        let mut attributes: SECURITY_ATTRIBUTES = unsafe { std::mem::zeroed() };
        descriptor.write_to_security_attributes(&mut attributes);
        if unsafe {
            SetKernelObjectSecurity(
                file.as_raw_handle(),
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                attributes.lpSecurityDescriptor,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(file)
    }
    #[cfg(not(any(unix, windows)))]
    {
        Err(io::Error::other(
            "private append is unsupported on this platform",
        ))
    }
}

/// Publish from an exclusive private staging directory. Unix uses directory
/// descriptors for BOTH staging and rename, so parent path swaps cannot redirect
/// the write and another UID cannot substitute the staging entry.
#[cfg(unix)]
pub(crate) fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::ffi::CString;
    use std::os::{
        fd::{AsRawFd, FromRawFd},
        unix::{ffi::OsStrExt, fs::OpenOptionsExt},
    };
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    create_directory(parent)?;
    let directory = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_CLOEXEC)
        .open(parent)?;
    let target = CString::new(
        path.file_name()
            .ok_or_else(|| io::Error::other("missing storage filename"))?
            .as_bytes(),
    )
    .map_err(io::Error::other)?;
    let name = CString::new(random_name()?).map_err(io::Error::other)?;
    // mkdirat is exclusive; never reuse an existing entry (including symlinks).
    if unsafe { libc::mkdirat(directory.as_raw_fd(), name.as_ptr(), 0o700) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let result = (|| {
        let fd = unsafe {
            libc::openat(
                directory.as_raw_fd(),
                name.as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let staging = unsafe { File::from_raw_fd(fd) };
        use std::os::unix::fs::MetadataExt;
        let metadata = staging.metadata()?;
        if metadata.uid() != unsafe { libc::geteuid() } || metadata.mode() & 0o077 != 0 {
            return Err(io::Error::other("unsafe staging directory"));
        }
        clear_inherited_acl(&staging)?;
        let leaf = c"contents";
        let fd = unsafe {
            libc::openat(
                staging.as_raw_fd(),
                leaf.as_ptr(),
                libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                0o600,
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let mut file = unsafe { File::from_raw_fd(fd) };
        let result = (|| {
            harden(&file)?;
            file.write_all(bytes)?;
            file.sync_all()?;
            if unsafe {
                libc::renameat(
                    staging.as_raw_fd(),
                    leaf.as_ptr(),
                    directory.as_raw_fd(),
                    target.as_ptr(),
                )
            } != 0
            {
                return Err(io::Error::last_os_error());
            }
            directory.sync_all()
        })();
        // The descriptor remains pinned even if the staging directory moved.
        unsafe { libc::unlinkat(staging.as_raw_fd(), leaf.as_ptr(), 0) };
        result
    })();
    unsafe { libc::unlinkat(directory.as_raw_fd(), name.as_ptr(), libc::AT_REMOVEDIR) };
    result
}

#[cfg(not(unix))]
pub(crate) fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    create_directory(parent)?;
    let staging = parent.join(random_name()?);
    crate::platform::create_remote_private_dir(&staging)?;
    let temporary = staging.join("contents");
    let result = (|| {
        let mut file = crate::platform::create_config_temporary(&temporary, true)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        crate::platform::replace_file(&temporary, path)
    })();
    let _ = fs::remove_file(temporary);
    let _ = fs::remove_dir(staging);
    result
}
