use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const STAGED_CLIPBOARD_IMAGE_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

pub(crate) struct StagedClipboardImage {
    pub(crate) path: PathBuf,
    pub(crate) paste_text: String,
}

pub(crate) fn stage(
    client_id: u64,
    extension: &str,
    data: &[u8],
) -> io::Result<StagedClipboardImage> {
    let extension = sanitize_extension(extension);
    let dir = ensure_staging_dir()?;
    cleanup_stale(&dir, SystemTime::now());
    check_quota(&dir, data.len()).map_err(|err| match err {
        AttachmentError::Io(err) => err,
        _ => io::Error::other("clipboard image staging storage is full"),
    })?;
    write_unique(
        &dir,
        &format!("client-{client_id}-clipboard"),
        extension,
        data,
    )
}

fn write_unique(
    dir: &Path,
    label: &str,
    extension: &str,
    data: &[u8],
) -> io::Result<StagedClipboardImage> {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);

    for attempt in 0..100 {
        let path = dir.join(format!("{label}-{unique}-{attempt}.{extension}"));
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        restrict_file_options(&mut options);
        let mut file = match options.open(&path) {
            Ok(file) => file,
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        };
        file.write_all(data)?;
        return Ok(StagedClipboardImage {
            paste_text: path.to_string_lossy().into_owned(),
            path,
        });
    }

    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "failed to allocate unique clipboard image staging path",
    ))
}

/// Maximum size of one staged image: the same limit as `ClientMessage::ClipboardImage`.
pub(crate) const MAX_STAGED_IMAGE_BYTES: usize = crate::protocol::MAX_CLIPBOARD_IMAGE_PAYLOAD;
/// Maximum number of attachments staged under one message id.
pub(crate) const MAX_STAGED_ATTACHMENTS_PER_MESSAGE: usize = 20;
/// Quota global do diretório de staging (todos os message ids e o clipboard).
/// 500 arquivos / 512 MiB cobrem dezenas de mensagens com anexos de tamanho
/// máximo; arquivos antigos saem sozinhos após 24 h.
pub(crate) const MAX_STAGED_TOTAL_FILES: usize = 500;
pub(crate) const MAX_STAGED_TOTAL_BYTES: usize = 512 * 1024 * 1024;
const MAX_STEM_CHARS: usize = 64;

#[derive(Debug)]
pub(crate) enum AttachmentError {
    TooLarge { bytes: usize, max: usize },
    UnsupportedType,
    TooManyInMessage { max: usize },
    StorageQuotaExceeded,
    InvalidMessageId,
    Io(io::Error),
}

#[derive(Debug)]
pub(crate) struct StagedAttachment {
    pub(crate) path: PathBuf,
    /// Sanitized name the file was stored under (inside the private staging dir).
    pub(crate) file_name: String,
    pub(crate) media_type: &'static str,
    pub(crate) bytes: usize,
    /// How many attachments of this message are staged, including this one.
    pub(crate) staged_in_message: usize,
}

/// Stages one attachment of `message_id` in the shared private staging dir.
/// Type and size come from the bytes; the caller's `name` only seeds a
/// sanitized file name.
pub(crate) fn stage_attachment(
    message_id: &str,
    name: &str,
    data: &[u8],
) -> Result<StagedAttachment, AttachmentError> {
    let dir = ensure_staging_dir().map_err(AttachmentError::Io)?;
    stage_attachment_in(&dir, SystemTime::now(), message_id, name, data)
}

fn stage_attachment_in(
    dir: &Path,
    now: SystemTime,
    message_id: &str,
    name: &str,
    data: &[u8],
) -> Result<StagedAttachment, AttachmentError> {
    if message_id.is_empty()
        || message_id.len() > 64
        || !message_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
        return Err(AttachmentError::InvalidMessageId);
    }
    if data.len() > MAX_STAGED_IMAGE_BYTES {
        return Err(AttachmentError::TooLarge {
            bytes: data.len(),
            max: MAX_STAGED_IMAGE_BYTES,
        });
    }
    let (extension, media_type) =
        detect_image_type(data).ok_or(AttachmentError::UnsupportedType)?;
    cleanup_stale(dir, now);
    let message_prefix = format!("api-{message_id}-");
    let existing = fs::read_dir(dir)
        .map_err(AttachmentError::Io)?
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(&message_prefix)
        })
        .count();
    check_quota(dir, data.len())?;
    if existing >= MAX_STAGED_ATTACHMENTS_PER_MESSAGE {
        return Err(AttachmentError::TooManyInMessage {
            max: MAX_STAGED_ATTACHMENTS_PER_MESSAGE,
        });
    }
    let stem = sanitize_file_stem(name);
    let staged = write_unique(
        dir,
        &format!("api-{message_id}"),
        &format!("{stem}.{extension}"),
        data,
    )
    .map_err(AttachmentError::Io)?;
    let file_name = staged
        .path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(StagedAttachment {
        path: staged.path,
        file_name,
        media_type,
        bytes: data.len(),
        staged_in_message: existing + 1,
    })
}

/// Image type from magic bytes only; the declared extension is never trusted.
fn detect_image_type(data: &[u8]) -> Option<(&'static str, &'static str)> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(("png", "image/png"))
    } else if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(("jpg", "image/jpeg"))
    } else if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        Some(("gif", "image/gif"))
    } else if data.len() >= 12 && &data[..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        Some(("webp", "image/webp"))
    } else if data.len() >= 26 && data.starts_with(b"BM") {
        Some(("bmp", "image/bmp"))
    } else {
        None
    }
}

/// A safe file stem from an untrusted name: no directories, no reserved
/// characters, no Windows device names, never empty.
fn sanitize_file_stem(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let base = base
        .rsplit_once('.')
        .map_or(base, |(stem, _extension)| stem);
    let mut stem: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric()
                || matches!(c, '-' | '_' | '.')
                || (!c.is_ascii() && c.is_alphabetic())
            {
                c
            } else {
                '_'
            }
        })
        .take(MAX_STEM_CHARS)
        .collect();
    stem = stem.trim_matches(|c| matches!(c, '.' | '_')).to_string();
    if stem.is_empty() {
        return "attachment".into();
    }
    let device = stem
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let reserved = matches!(device.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((device.starts_with("COM") || device.starts_with("LPT"))
            && device.len() == 4
            && device.as_bytes()[3].is_ascii_digit());
    if reserved {
        stem.insert(0, '_');
    }
    stem
}

pub(crate) fn remove_files(paths: Vec<PathBuf>) {
    for path in paths {
        let _ = fs::remove_file(path);
    }
}

fn sanitize_extension(extension: &str) -> &'static str {
    if extension.eq_ignore_ascii_case("png") {
        "png"
    } else if extension.eq_ignore_ascii_case("jpg") || extension.eq_ignore_ascii_case("jpeg") {
        "jpg"
    } else if extension.eq_ignore_ascii_case("gif") {
        "gif"
    } else if extension.eq_ignore_ascii_case("webp") {
        "webp"
    } else if extension.eq_ignore_ascii_case("bmp") {
        "bmp"
    } else {
        "png"
    }
}

fn staging_dir() -> PathBuf {
    #[cfg(unix)]
    let user_id = unsafe { libc::geteuid() };
    #[cfg(windows)]
    let user_id = std::process::id();
    std::env::temp_dir().join(format!("mercury-clipboard-images-{user_id}"))
}

fn ensure_staging_dir() -> io::Result<PathBuf> {
    ensure_staging_dir_at(&staging_dir())
}

/// Cria (0700) ou reabre o diretório de staging sem seguir symlink e exige que
/// pertença ao usuário atual: num temporário compartilhado, outro usuário pode
/// ter plantado o nome previsível como symlink ou diretório próprio.
#[cfg(unix)]
fn ensure_staging_dir_at(dir: &Path) -> io::Result<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};

    match fs::DirBuilder::new().mode(0o700).create(dir) {
        Ok(()) => {}
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
        Err(err) => return Err(err),
    }
    // O_NOFOLLOW faz a abertura falhar se o último componente for symlink.
    let handle = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY)
        .open(dir)
        .map_err(|err| {
            io::Error::other(format!(
                "clipboard image staging path is not a plain directory ({}): {err}",
                dir.display()
            ))
        })?;
    let metadata = handle.metadata()?;
    if metadata.uid() != unsafe { libc::geteuid() } {
        return Err(io::Error::other(format!(
            "clipboard image staging directory is not owned by the current user: {}",
            dir.display()
        )));
    }
    // fchmod no descritor já verificado, não no caminho.
    handle.set_permissions({
        use std::os::unix::fs::PermissionsExt;
        fs::Permissions::from_mode(0o700)
    })?;
    Ok(dir.to_path_buf())
}

#[cfg(windows)]
fn ensure_staging_dir_at(dir: &Path) -> io::Result<PathBuf> {
    match fs::create_dir(dir) {
        Ok(()) => {}
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
        Err(err) => return Err(err),
    }
    let metadata = fs::symlink_metadata(dir)?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err(io::Error::other(format!(
            "clipboard image staging path is not a plain directory: {}",
            dir.display()
        )));
    }
    Ok(dir.to_path_buf())
}

#[cfg(unix)]
fn restrict_file_options(options: &mut fs::OpenOptions) {
    use std::os::unix::fs::OpenOptionsExt;

    options.mode(0o600);
}

#[cfg(windows)]
fn restrict_file_options(_options: &mut fs::OpenOptions) {}

#[cfg(all(unix, test))]
fn restrict_dir_permissions(dir: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
}

#[cfg(all(windows, test))]
fn restrict_dir_permissions(_dir: &Path) -> io::Result<()> {
    Ok(())
}

/// Quota global: conta só arquivos regulares do diretório (symlinks e
/// subdiretórios não contam como bytes e nunca são seguidos).
fn check_quota(dir: &Path, incoming: usize) -> Result<(), AttachmentError> {
    let mut files = 0usize;
    let mut bytes = 0usize;
    for entry in fs::read_dir(dir).map_err(AttachmentError::Io)?.flatten() {
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if metadata.is_file() {
            files += 1;
            bytes = bytes.saturating_add(usize::try_from(metadata.len()).unwrap_or(usize::MAX));
        }
    }
    if files >= MAX_STAGED_TOTAL_FILES || bytes.saturating_add(incoming) > MAX_STAGED_TOTAL_BYTES {
        return Err(AttachmentError::StorageQuotaExceeded);
    }
    Ok(())
}

fn cleanup_stale(dir: &Path, now: SystemTime) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        // `DirEntry::metadata` não segue symlink; só arquivos e links (removidos
        // como link, nunca o alvo) são candidatos. Diretórios não são nossos.
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if metadata.is_dir() {
            continue;
        }
        let Ok(modified) = metadata.modified() else {
            continue;
        };
        if now.duration_since(modified).unwrap_or_default() > STAGED_CLIPBOARD_IMAGE_MAX_AGE {
            let _ = fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

    fn test_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mercury-attach-test-{name}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        restrict_dir_permissions(&dir).unwrap();
        dir
    }

    fn stage_png(
        dir: &Path,
        message: &str,
        name: &str,
    ) -> Result<StagedAttachment, AttachmentError> {
        stage_attachment_in(dir, SystemTime::now(), message, name, PNG)
    }

    #[cfg(unix)]
    #[test]
    fn staging_dir_refuses_a_symlink_and_never_touches_its_target() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let base = test_dir("symlink-base");
        let victim = test_dir("symlink-victim");
        fs::set_permissions(&victim, fs::Permissions::from_mode(0o755)).unwrap();
        let old = victim.join("old.txt");
        fs::write(&old, b"keep").unwrap();
        let staging = base.join("staging");
        symlink(&victim, &staging).unwrap();

        assert!(ensure_staging_dir_at(&staging).is_err());
        assert_eq!(
            fs::metadata(&victim).unwrap().permissions().mode() & 0o777,
            0o755
        );
        assert!(old.exists());
        let _ = fs::remove_dir_all(base);
        let _ = fs::remove_dir_all(victim);
    }

    #[cfg(unix)]
    #[test]
    fn staging_dir_is_created_private_and_reused() {
        use std::os::unix::fs::PermissionsExt;
        let base = test_dir("private-base");
        let staging = base.join("staging");
        let dir = ensure_staging_dir_at(&staging).unwrap();
        assert_eq!(
            fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert!(ensure_staging_dir_at(&staging).is_ok());
        let _ = fs::remove_dir_all(base);
    }

    #[cfg(unix)]
    #[test]
    fn cleanup_only_removes_old_regular_files_and_never_follows_symlinks() {
        use std::os::unix::fs::symlink;
        let dir = test_dir("cleanup");
        let outside = test_dir("cleanup-outside");
        let outside_file = outside.join("precious.txt");
        fs::write(&outside_file, b"keep").unwrap();
        symlink(&outside_file, dir.join("link")).unwrap();
        fs::create_dir(dir.join("subdir")).unwrap();
        let regular = dir.join("regular.png");
        fs::write(&regular, PNG).unwrap();
        let far_future = SystemTime::now() + STAGED_CLIPBOARD_IMAGE_MAX_AGE * 2;

        cleanup_stale(&dir, far_future);

        assert!(outside_file.exists());
        assert!(dir.join("subdir").exists());
        assert!(!regular.exists());
        let _ = fs::remove_dir_all(dir);
        let _ = fs::remove_dir_all(outside);
    }

    #[test]
    fn global_file_quota_refuses_new_attachments_across_message_ids() {
        let dir = test_dir("quota-files");
        for n in 0..MAX_STAGED_TOTAL_FILES {
            fs::write(dir.join(format!("other-{n}.png")), PNG).unwrap();
        }
        let err = stage_png(&dir, "fresh", "a.png").unwrap_err();
        assert!(matches!(err, AttachmentError::StorageQuotaExceeded));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn global_byte_quota_refuses_new_attachments() {
        let dir = test_dir("quota-bytes");
        // Sparse files: the quota reads logical length, no disk is consumed.
        for n in 0..(MAX_STAGED_TOTAL_BYTES / MAX_STAGED_IMAGE_BYTES) {
            let file = fs::File::create(dir.join(format!("big-{n}.png"))).unwrap();
            file.set_len(MAX_STAGED_IMAGE_BYTES as u64).unwrap();
        }
        let err = stage_png(&dir, "fresh", "a.png").unwrap_err();
        assert!(matches!(err, AttachmentError::StorageQuotaExceeded));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn sanitize_extension_accepts_known_image_extensions() {
        assert_eq!(sanitize_extension("PNG"), "png");
        assert_eq!(sanitize_extension("jpeg"), "jpg");
        assert_eq!(sanitize_extension("webp"), "webp");
        assert_eq!(sanitize_extension("sh"), "png");
    }

    #[test]
    fn type_comes_from_magic_bytes_not_from_the_name() {
        let dir = test_dir("magic");
        let staged = stage_png(&dir, "m1", "evil.sh").unwrap();
        assert_eq!(staged.media_type, "image/png");
        assert_eq!(staged.path.extension().unwrap(), "png");

        let jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10];
        let staged = stage_attachment_in(&dir, SystemTime::now(), "m1", "x.png", &jpeg).unwrap();
        assert_eq!(staged.media_type, "image/jpeg");
        assert_eq!(staged.path.extension().unwrap(), "jpg");

        let mut webp = b"RIFF\0\0\0\0WEBPVP8 ".to_vec();
        webp.extend_from_slice(&[0; 8]);
        let staged = stage_attachment_in(&dir, SystemTime::now(), "m1", "x", &webp).unwrap();
        assert_eq!(staged.media_type, "image/webp");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn non_images_are_refused_even_with_an_image_name() {
        let dir = test_dir("notimage");
        for data in [
            &b"#!/bin/sh\necho hi\n"[..],
            b"",
            b"RIFF\0\0\0\0WAVEfmt ",
            b"<svg onload=x>",
        ] {
            let err =
                stage_attachment_in(&dir, SystemTime::now(), "m1", "photo.png", data).unwrap_err();
            assert!(matches!(err, AttachmentError::UnsupportedType), "{data:?}");
        }
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn oversized_image_is_refused_with_sizes_and_nothing_is_written() {
        let dir = test_dir("big");
        let mut data = PNG.to_vec();
        data.resize(MAX_STAGED_IMAGE_BYTES + 1, 0);
        let err = stage_attachment_in(&dir, SystemTime::now(), "m1", "a.png", &data).unwrap_err();
        match err {
            AttachmentError::TooLarge { bytes, max } => {
                assert_eq!(bytes, 16 * 1024 * 1024 + 1);
                assert_eq!(max, 16 * 1024 * 1024);
            }
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        data.truncate(MAX_STAGED_IMAGE_BYTES);
        assert!(stage_attachment_in(&dir, SystemTime::now(), "m1", "a.png", &data).is_ok());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn at_most_twenty_attachments_per_message_but_other_messages_are_independent() {
        let dir = test_dir("count");
        for n in 1..=20 {
            let staged = stage_png(&dir, "m1", "a.png").unwrap();
            assert_eq!(staged.staged_in_message, n);
        }
        let err = stage_png(&dir, "m1", "a.png").unwrap_err();
        assert!(matches!(err, AttachmentError::TooManyInMessage { max: 20 }));
        // `m1` must not match as a prefix of `m10`.
        assert_eq!(
            stage_png(&dir, "m10", "a.png").unwrap().staged_in_message,
            1
        );
        assert_eq!(stage_png(&dir, "m2", "a.png").unwrap().staged_in_message, 1);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn invalid_message_ids_are_refused() {
        let dir = test_dir("msgid");
        for id in ["", "a-b", "../x", "a/b", "a b", &"x".repeat(65)] {
            let err = stage_png(&dir, id, "a.png").unwrap_err();
            assert!(matches!(err, AttachmentError::InvalidMessageId), "{id:?}");
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn hostile_names_never_escape_the_staging_dir() {
        let dir = test_dir("names");
        for name in [
            "../../etc/passwd",
            "..\\..\\Windows\\win.ini",
            "/abs/path.png",
            "C:\\x\\y.png",
            "..",
            ".",
            "",
            "CON",
            "nul.txt",
            "COM1.png",
            "lpt9",
            "a\nb\0c.png",
            "con.tar.gz",
        ] {
            let staged = stage_png(&dir, "m1", name).unwrap();
            assert_eq!(staged.path.parent().unwrap(), dir, "{name:?}");
            let file_name = staged.path.file_name().unwrap().to_str().unwrap();
            assert!(
                !file_name.contains(['/', '\\', '\0', '\n', ':']),
                "{file_name}"
            );
            assert!(file_name.ends_with(".png"), "{file_name}");
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn sanitized_stems_avoid_windows_reserved_names() {
        assert_eq!(sanitize_file_stem("../../etc/passwd"), "passwd");
        assert_eq!(sanitize_file_stem("C:\\x\\shot 1.PNG"), "shot_1");
        assert_eq!(sanitize_file_stem(".."), "attachment");
        assert_eq!(sanitize_file_stem(""), "attachment");
        assert_eq!(sanitize_file_stem("CON"), "_CON");
        assert_eq!(sanitize_file_stem("nul.txt"), "_nul");
        assert_eq!(sanitize_file_stem("Com1.png"), "_Com1");
        assert_eq!(sanitize_file_stem("lpt9"), "_lpt9");
        assert_eq!(sanitize_file_stem("com10"), "com10");
        assert_eq!(sanitize_file_stem("captura é.png"), "captura_é");
        assert_eq!(sanitize_file_stem(&"a".repeat(500)).len(), MAX_STEM_CHARS);
    }

    #[cfg(unix)]
    #[test]
    fn staged_files_and_dir_are_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = test_dir("perm");
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        restrict_dir_permissions(&dir).unwrap();
        let staged = stage_png(&dir, "m1", "a.png").unwrap();
        let file_mode = fs::metadata(&staged.path).unwrap().permissions().mode() & 0o777;
        let dir_mode = fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
        assert_eq!((file_mode, dir_mode), (0o600, 0o700));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn cleanup_removes_only_files_older_than_24h_by_injected_clock() {
        let dir = test_dir("clock");
        let t0 = SystemTime::now();
        let old = stage_attachment_in(&dir, t0, "m1", "old.png", PNG).unwrap();

        // Just under 24 h later: still there.
        let almost = t0 + STAGED_CLIPBOARD_IMAGE_MAX_AGE - Duration::from_secs(60);
        let fresh = stage_attachment_in(&dir, almost, "m2", "fresh.png", PNG).unwrap();
        assert!(old.path.exists() && fresh.path.exists());
        // The files carry real mtimes; make `fresh` 12 h younger than `old`.
        fs::File::options()
            .write(true)
            .open(&fresh.path)
            .unwrap()
            .set_modified(t0 + Duration::from_secs(12 * 60 * 60))
            .unwrap();

        // Past 24 h for the first file only.
        let later = t0 + STAGED_CLIPBOARD_IMAGE_MAX_AGE + Duration::from_secs(60);
        let newest = stage_attachment_in(&dir, later, "m3", "new.png", PNG).unwrap();
        assert!(!old.path.exists(), "24h-old attachment must be removed");
        assert!(fresh.path.exists(), "file younger than 24h must stay");
        assert!(newest.path.exists());

        // Removed files free the per-message budget.
        for _ in 0..20 {
            stage_attachment_in(&dir, later, "m1", "a.png", PNG).unwrap();
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn clipboard_stage_naming_is_unchanged() {
        let staged = write_unique(&test_dir("legacy"), "client-7-clipboard", "png", PNG).unwrap();
        let name = staged.path.file_name().unwrap().to_str().unwrap();
        assert!(
            name.starts_with("client-7-clipboard-") && name.ends_with("-0.png"),
            "{name}"
        );
        let _ = fs::remove_dir_all(staged.path.parent().unwrap());
    }
}
