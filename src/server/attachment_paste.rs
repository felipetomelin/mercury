//! Pure formatter for the text pasted into an agent prompt for a staged
//! attachment (ADR 0005, Q18). No filesystem access: relative-vs-absolute is
//! decided lexically so the result is deterministic and testable.

use std::path::{Component, Path};

use crate::config::PastePathConfig;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PasteFormatError {
    /// The path is not valid UTF-8 and cannot be written into a prompt.
    NotUtf8,
    /// The path holds a control character (newline, ESC, ...). Pasting it would
    /// submit the prompt or inject terminal input, so it is refused.
    ControlCharacter,
}

impl std::fmt::Display for PasteFormatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotUtf8 => f.write_str("attachment path is not valid UTF-8"),
            Self::ControlCharacter => f.write_str("attachment path contains a control character"),
        }
    }
}

/// Formats `path` for pasting. A path outside `workspace_root` (or any path
/// when `config.absolute` is set or no root is known) is pasted absolute.
pub(crate) fn format_paste_path(
    path: &Path,
    workspace_root: Option<&Path>,
    config: &PastePathConfig,
) -> Result<String, PasteFormatError> {
    let shown = if config.absolute {
        path
    } else {
        workspace_root
            .and_then(|root| relative_inside(path, root))
            .unwrap_or(path)
    };
    let text = shown.to_str().ok_or(PasteFormatError::NotUtf8)?;
    if text.chars().any(char::is_control) {
        return Err(PasteFormatError::ControlCharacter);
    }
    let body = if config.quote {
        quote(text)
    } else {
        escape(text)
    };
    Ok(format!("{}{body}", config.prefix))
}

/// `path` relative to `root`, only when it is lexically inside and never climbs out.
fn relative_inside<'a>(path: &'a Path, root: &Path) -> Option<&'a Path> {
    if !path.is_absolute() || !root.is_absolute() {
        return None;
    }
    let rel = path.strip_prefix(root).ok()?;
    let plain = rel
        .components()
        .all(|component| matches!(component, Component::Normal(_)));
    (plain && !rel.as_os_str().is_empty()).then_some(rel)
}

const BACKSLASH_IS_SEPARATOR: bool = cfg!(windows);

/// Backslash-escapes every ASCII character a shell or the agent's prompt parser
/// could treat specially. Non-ASCII characters (accents, CJK) stay as they are.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        let literal = !c.is_ascii()
            || c.is_ascii_alphanumeric()
            || matches!(
                c,
                '_' | '-' | '.' | '/' | '~' | ':' | '+' | ',' | '=' | '%' | '@'
            )
            || (BACKSLASH_IS_SEPARATOR && c == '\\');
        if !literal {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Double-quotes the path; inside double quotes only `"` (plus `\\`, `$` and
/// backtick on Unix) need a backslash.
fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        let special = c == '"' || (!BACKSLASH_IS_SEPARATOR && matches!(c, '\\' | '$' | '`'));
        if special {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> PastePathConfig {
        PastePathConfig::default()
    }

    fn fmt(
        path: &str,
        root: Option<&str>,
        config: &PastePathConfig,
    ) -> Result<String, PasteFormatError> {
        format_paste_path(Path::new(path), root.map(Path::new), config)
    }

    #[cfg(unix)]
    mod unix {
        use super::*;

        #[test]
        fn inside_workspace_is_relative_with_at_prefix_by_default() {
            assert_eq!(
                fmt("/work/app/.mercury/img.png", Some("/work/app"), &cfg()).unwrap(),
                "@.mercury/img.png"
            );
            assert_eq!(
                fmt("/work/app/a.png", Some("/work/app/"), &cfg()).unwrap(),
                "@a.png"
            );
        }

        #[test]
        fn outside_workspace_falls_back_to_absolute() {
            assert_eq!(
                fmt("/tmp/x/img.png", Some("/work/app"), &cfg()).unwrap(),
                "@/tmp/x/img.png"
            );
            // A sibling that merely shares a string prefix is outside.
            assert_eq!(
                fmt("/work/app2/img.png", Some("/work/app"), &cfg()).unwrap(),
                "@/work/app2/img.png"
            );
            // Dot-dot components never count as inside.
            assert_eq!(
                fmt("/work/app/../secret/img.png", Some("/work/app"), &cfg()).unwrap(),
                "@/work/app/../secret/img.png"
            );
        }

        #[test]
        fn no_workspace_or_absolute_option_gives_absolute() {
            assert_eq!(
                fmt("/work/app/a.png", None, &cfg()).unwrap(),
                "@/work/app/a.png"
            );
            let abs = PastePathConfig {
                absolute: true,
                ..cfg()
            };
            assert_eq!(
                fmt("/work/app/a.png", Some("/work/app"), &abs).unwrap(),
                "@/work/app/a.png"
            );
        }

        #[test]
        fn prefix_is_configurable_and_may_be_empty() {
            let none = PastePathConfig {
                prefix: String::new(),
                ..cfg()
            };
            assert_eq!(fmt("/w/a.png", Some("/w"), &none).unwrap(), "a.png");
            let hash = PastePathConfig {
                prefix: "#".into(),
                ..cfg()
            };
            assert_eq!(fmt("/w/a.png", Some("/w"), &hash).unwrap(), "#a.png");
        }

        #[test]
        fn spaces_quotes_and_shell_metacharacters_are_backslash_escaped() {
            assert_eq!(
                fmt("/w/my dir/it's \"x\" (1).png", Some("/w"), &cfg()).unwrap(),
                "@my\\ dir/it\\'s\\ \\\"x\\\"\\ \\(1\\).png"
            );
            assert_eq!(
                fmt("/w/a$b`c.png", Some("/w"), &cfg()).unwrap(),
                "@a\\$b\\`c.png"
            );
        }

        #[test]
        fn unicode_is_preserved_unescaped() {
            assert_eq!(
                fmt("/w/captura é 日本.png", Some("/w"), &cfg()).unwrap(),
                "@captura\\ é\\ 日本.png"
            );
        }

        #[test]
        fn quote_mode_wraps_and_escapes_only_what_double_quotes_interpret() {
            let q = PastePathConfig {
                quote: true,
                ..cfg()
            };
            assert_eq!(
                fmt("/w/my dir/it's \"x\" $a.png", Some("/w"), &q).unwrap(),
                "@\"my dir/it's \\\"x\\\" \\$a.png\""
            );
            assert_eq!(fmt("/w/é 日.png", Some("/w"), &q).unwrap(), "@\"é 日.png\"");
        }

        #[test]
        fn control_characters_are_refused() {
            for bad in [
                "/w/a\nb.png",
                "/w/a\rb.png",
                "/w/a\u{1b}[31mb.png",
                "/w/a\tb.png",
                "/w/a\0b.png",
            ] {
                assert_eq!(
                    fmt(bad, Some("/w"), &cfg()),
                    Err(PasteFormatError::ControlCharacter),
                    "{bad:?}"
                );
            }
        }

        #[test]
        fn non_utf8_is_refused() {
            use std::os::unix::ffi::OsStrExt;
            let path = Path::new(std::ffi::OsStr::from_bytes(b"/w/\xff.png"));
            assert_eq!(
                format_paste_path(path, Some(Path::new("/w")), &cfg()),
                Err(PasteFormatError::NotUtf8)
            );
        }
    }

    #[cfg(windows)]
    mod windows {
        use super::*;

        #[test]
        fn backslashes_are_separators_not_escapes() {
            assert_eq!(
                fmt("C:\\Work\\app\\my img.png", Some("C:\\Work\\app"), &cfg()).unwrap(),
                "@my\\ img.png"
            );
            assert_eq!(
                fmt("D:\\tmp\\a.png", Some("C:\\Work\\app"), &cfg()).unwrap(),
                "@D:\\tmp\\a.png"
            );
        }
    }
}
