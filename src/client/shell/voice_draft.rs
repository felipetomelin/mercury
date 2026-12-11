//! Local dictation lifecycle. No audio, terminal input, or submission lives here.

/// Build only from a local endpoint, using the terminal identity, not its pane
/// position. The boot ID keeps drafts from being applied across server restarts.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct LocalDraftTarget {
    pub(super) boot_id: String,
    pub(super) workspace_id: String,
    pub(super) terminal_id: String,
}

/// Opaque callback token, scoped to one long-lived `VoiceDraft` instance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DictationId(u64);

impl DictationId {
    /// Identity shared with the capture/transcription backend.
    pub(super) fn raw(self) -> u64 {
        self.0
    }
}

#[derive(Default)]
pub(super) struct VoiceDraft {
    last_id: u64,
    active: Option<Session>,
}

struct Session {
    id: DictationId,
    target: LocalDraftTarget,
    recording: bool,
}

#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub(super) enum Completion {
    Appended,
    Ignored,
    Empty,
    UnsafeText,
    Recoverable {
        target: LocalDraftTarget,
        text: String,
    },
}

impl VoiceDraft {
    pub(super) fn is_recording(&self) -> bool {
        self.active.as_ref().is_some_and(|s| s.recording)
    }

    /// Both cancellation and capture/transcription failure discard the session.
    pub(super) fn abort(&mut self, id: DictationId) -> bool {
        if self.active.as_ref().is_some_and(|s| s.id == id) {
            self.active = None;
            true
        } else {
            false
        }
    }

    pub(super) fn start(&mut self, target: LocalDraftTarget) -> Option<DictationId> {
        if self.active.is_some() {
            return None;
        }
        self.last_id = self.last_id.checked_add(1)?;
        let id = DictationId(self.last_id);
        self.active = Some(Session {
            id,
            target,
            recording: true,
        });
        Some(id)
    }

    pub(super) fn stop(&mut self, id: DictationId) -> bool {
        let Some(session) = self.active.as_mut().filter(|s| s.id == id && s.recording) else {
            return false;
        };
        session.recording = false;
        true
    }

    /// Resolve the current editable buffer for the exact pinned target, never
    /// the focused buffer. Return `None` if the target disappeared; the caller
    /// owns the resulting `Recoverable` text and keeps it available for review.
    pub(super) fn complete<'a>(
        &mut self,
        id: DictationId,
        transcript: String,
        resolve_draft: impl FnOnce(&LocalDraftTarget) -> Option<&'a mut String>,
    ) -> Completion {
        if !self
            .active
            .as_ref()
            .is_some_and(|s| s.id == id && !s.recording)
        {
            return Completion::Ignored;
        }
        let session = self.active.take().expect("matched active session");
        // Keep line breaks in the editor, but don't accept terminal control bytes.
        // In particular, a bare CR is not shorthand for a draft newline.
        let transcript = if transcript.contains("\r\n") {
            transcript.replace("\r\n", "\n")
        } else {
            transcript
        };
        if transcript.chars().any(|c| c.is_control() && c != '\n') {
            return Completion::UnsafeText;
        }
        if transcript.trim().is_empty() {
            return Completion::Empty;
        }
        let Some(draft) = resolve_draft(&session.target) else {
            return Completion::Recoverable {
                target: session.target,
                text: transcript,
            };
        };
        append_transcript(draft, &transcript);
        Completion::Appended
    }
}

pub(super) fn append_transcript(draft: &mut String, transcript: &str) {
    if draft.ends_with(|c: char| !c.is_whitespace())
        && transcript.starts_with(|c: char| !c.is_whitespace())
    {
        draft.push(' ');
    }
    draft.push_str(transcript);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn target(terminal_id: &str) -> LocalDraftTarget {
        LocalDraftTarget {
            boot_id: "local-boot".into(),
            workspace_id: "workspace".into(),
            terminal_id: terminal_id.into(),
        }
    }

    #[test]
    fn abort_preserves_drafts_and_invalidates_late_callbacks() {
        // Cancellation during capture and failure during transcription share cleanup.
        for stopped in [false, true] {
            let original = target("terminal-a");
            let mut drafts = HashMap::from([(original.clone(), "Já escrito".to_owned())]);
            let mut voice = VoiceDraft::default();
            let old = voice.start(original.clone()).unwrap();
            assert!(voice.is_recording());
            assert!(voice.start(original.clone()).is_none());
            if stopped {
                assert!(voice.stop(old));
                assert!(!voice.is_recording());
                assert!(!voice.stop(old));
                assert!(voice.start(original.clone()).is_none());
            }
            assert!(voice.abort(old));
            assert!(!voice.is_recording());

            let current = voice.start(original.clone()).unwrap();
            assert_ne!(current, old);
            assert!(!voice.abort(old));
            assert!(!voice.stop(old));
            assert_eq!(
                voice.complete(current, "prematuro".into(), |_| panic!(
                    "resolved before stop"
                )),
                Completion::Ignored
            );
            assert!(voice.stop(current));
            assert_eq!(
                voice.complete(old, "atrasado".into(), |_| panic!(
                    "resolved a stale target"
                )),
                Completion::Ignored
            );
            assert_eq!(drafts[&original], "Já escrito");
            assert_eq!(
                voice.complete(current, "válido".into(), |key| drafts.get_mut(key)),
                Completion::Appended
            );
            assert_eq!(
                voice.complete(current, "duplicado".into(), |_| panic!("resolved twice")),
                Completion::Ignored
            );
            assert_eq!(drafts[&original], "Já escrito válido");
        }
    }

    #[test]
    fn invalid_or_blank_text_does_not_touch_the_draft() {
        for (text, expected) in [
            (" \n\r\n\u{2003}", Completion::Empty),
            ("cargo test\r", Completion::UnsafeText),
            ("cargo\ttest", Completion::UnsafeText),
            ("\x1b[201~", Completion::UnsafeText),
            ("test\0", Completion::UnsafeText),
            ("test\x7f", Completion::UnsafeText),
            ("test\u{009b}", Completion::UnsafeText),
        ] {
            let mut voice = VoiceDraft::default();
            let id = voice.start(target("terminal-a")).unwrap();
            assert!(voice.stop(id));
            let mut draft = "Já digitado".to_owned();
            let mut resolved = false;
            assert_eq!(
                voice.complete(id, text.into(), |_| {
                    resolved = true;
                    Some(&mut draft)
                }),
                expected,
                "{text:?}"
            );
            assert!(!resolved);
            assert_eq!(draft, "Já digitado");
            assert!(voice.start(target("terminal-a")).is_some());
        }
    }

    #[test]
    fn completion_preserves_unicode_and_multiline_content() {
        let mut voice = VoiceDraft::default();
        let id = voice.start(target("terminal-a")).unwrap();
        assert!(voice.stop(id));
        let mut draft = "Contexto:\n".to_owned();
        assert_eq!(
            voice.complete(
                id,
                "opção 👩‍💻\r\ncargo test\n  src/lib.rs".into(),
                |_| Some(&mut draft)
            ),
            Completion::Appended
        );
        assert_eq!(draft, "Contexto:\nopção 👩‍💻\ncargo test\n  src/lib.rs");
    }

    #[test]
    fn completion_recovers_text_when_only_a_replacement_terminal_exists() {
        let original = target("terminal-a");
        let replacement = LocalDraftTarget {
            boot_id: "new-boot".into(),
            ..original.clone()
        };
        let mut drafts = HashMap::from([(replacement.clone(), "Não alterar".to_owned())]);
        let mut voice = VoiceDraft::default();
        let id = voice.start(original.clone()).unwrap();
        assert!(voice.stop(id));

        let text = "Verifique Cargo.toml".to_owned();
        assert_eq!(
            voice.complete(id, text.clone(), |key| drafts.get_mut(key)),
            Completion::Recoverable {
                target: original,
                text
            }
        );
        assert_eq!(drafts[&replacement], "Não alterar");
    }

    #[test]
    fn completion_appends_to_the_original_draft_after_focus_and_edits_change() {
        let original = target("terminal-a");
        let mut focused = original.clone();
        let mut drafts = HashMap::from([
            (original.clone(), "Já escrito".to_owned()),
            (target("terminal-b"), "Outro rascunho".to_owned()),
        ]);
        let mut voice = VoiceDraft::default();
        let id = voice.start(focused.clone()).unwrap();
        focused = target("terminal-b");
        drafts.get_mut(&original).unwrap().push_str(" + digitado");

        assert!(voice.stop(id));
        assert_eq!(
            voice.complete(id, "revise src/main.rs".into(), |key| drafts.get_mut(key)),
            Completion::Appended
        );
        assert_eq!(
            drafts[&original],
            "Já escrito + digitado revise src/main.rs"
        );
        assert_eq!(drafts[&focused], "Outro rascunho");
    }
}
