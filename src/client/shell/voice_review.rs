//! Internal TUI slice driven by injected callbacks, with no audio or send path.
use super::voice_draft::{
    append_transcript, Completion, DictationId, LocalDraftTarget, VoiceDraft,
};
use super::*;
use crossterm::event::KeyEventKind;

/// Identity metadata accompanying the local snapshot, not an inference from a
/// pane number, process name, or focused terminal at completion time.
pub(super) struct VoiceTargets<'a> {
    pub(super) boot_id: &'a str,
    pub(super) revision: u64,
    pub(super) panes: &'a [VoicePaneIdentity<'a>],
}

pub(super) struct VoicePaneIdentity<'a> {
    pub(super) pane_id: &'a str,
    pub(super) terminal_id: &'a str,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum VoiceReviewPhase {
    Closed,
    Recording,
    Transcribing,
    Review,
    Recovered,
}

#[derive(Default)]
pub(super) struct VoiceReview {
    core: VoiceDraft,
    pending: Option<DictationId>,
    draft: Option<(LocalDraftTarget, TextEditor)>,
    open: bool,
    detached: bool,
}

impl ClientShellState {
    fn local_voice_snapshot(&self, targets: &VoiceTargets<'_>) -> Option<&ClientShellSnapshot> {
        self.endpoints
            .iter()
            .find(|endpoint| {
                endpoint.endpoint_id == ClientEndpointId::Local
                    && endpoint.status == ClientEndpointStatus::Online
            })?
            .snapshot
            .as_deref()
            .filter(|s| s.boot_id == targets.boot_id && s.revision == targets.revision)
    }

    pub(super) fn start_voice_review(&mut self, targets: VoiceTargets<'_>) -> Option<DictationId> {
        if self.active_endpoint_id != ClientEndpointId::Local
            || self.overlay.is_some()
            || self.popup_pending
            || self.popup_terminal_id.is_some()
            || self.mode != ClientShellMode::Terminal
            || self.view != ClientShellView::Terminal
        {
            return None;
        }
        let snapshot = self.local_voice_snapshot(&targets)?;
        let workspace_id = snapshot.focused_workspace_id.as_deref()?;
        let pane_id = snapshot.focused_pane_id.as_deref()?;
        let pane = snapshot
            .panes
            .iter()
            .find(|p| p.pane_id == pane_id && p.workspace_id == workspace_id)?;
        let terminal_id = targets
            .panes
            .iter()
            .find(|p| p.pane_id == pane.pane_id && !p.terminal_id.is_empty())?
            .terminal_id;
        let target = LocalDraftTarget {
            boot_id: targets.boot_id.into(),
            workspace_id: workspace_id.into(),
            terminal_id: terminal_id.into(),
        };
        let review = &mut self.voice_review;
        // One scratch draft for this slice. Never replace unsent text on retarget.
        if review
            .draft
            .as_ref()
            .is_some_and(|(old, editor)| old != &target && !editor.as_str().is_empty())
        {
            return None;
        }
        let id = review.core.start(target.clone())?;
        if review.draft.as_ref().is_none_or(|(old, _)| old != &target) {
            review.draft = Some((target, TextEditor::multiline("")));
        }
        review.pending = Some(id);
        review.open = true;
        review.detached = false;
        Some(id)
    }

    pub(super) fn stop_voice_review(&mut self, id: DictationId) -> bool {
        self.voice_review.core.stop(id)
    }

    pub(super) fn abort_voice_review(&mut self, id: DictationId) -> bool {
        self.voice_review.abort(id)
    }

    pub(super) fn complete_voice_review(
        &mut self,
        id: DictationId,
        transcript: String,
        targets: Option<VoiceTargets<'_>>,
    ) -> Completion {
        let Some((target, editor)) = self.voice_review.draft.as_ref() else {
            return Completion::Ignored;
        };
        let present = targets.as_ref().is_some_and(|targets| {
            targets.boot_id == target.boot_id
                && self.local_voice_snapshot(targets).is_some_and(|snapshot| {
                    snapshot.panes.iter().any(|pane| {
                        pane.workspace_id == target.workspace_id
                            && targets.panes.iter().any(|p| {
                                p.pane_id == pane.pane_id && p.terminal_id == target.terminal_id
                            })
                    })
                })
        });
        let mut text = editor.as_str().to_owned();
        let review = &mut self.voice_review;
        let (target, editor) = review.draft.as_mut().expect("checked draft");
        let completion = review.core.complete(id, transcript, |pinned| {
            (present && pinned == target).then_some(&mut text)
        });
        if completion != Completion::Ignored {
            review.pending = None;
        }
        match &completion {
            Completion::Appended => *editor = TextEditor::multiline(&text),
            Completion::Recoverable {
                text: recovered, ..
            } => {
                append_transcript(&mut text, recovered);
                *editor = TextEditor::multiline(&text);
                review.detached = true;
            }
            _ => {}
        }
        completion
    }

    pub(super) fn reopen_voice_review(&mut self) -> bool {
        self.voice_review.open = self.voice_review.draft.is_some();
        self.voice_review.open
    }

    pub(super) fn voice_review_phase(&self) -> VoiceReviewPhase {
        self.voice_review.phase()
    }

    pub(super) fn voice_review_text(&self) -> Option<&str> {
        self.voice_review.draft.as_ref().map(|(_, e)| e.as_str())
    }
}

impl VoiceReview {
    fn abort(&mut self, id: DictationId) -> bool {
        if !self.core.abort(id) {
            return false;
        }
        self.pending = None;
        true
    }

    pub(super) fn render(&self, cols: u16, rows: u16, palette: &Palette) -> Option<FrameData> {
        use ratatui::widgets::{Paragraph, Widget, Wrap};

        let phase = match self.phase() {
            VoiceReviewPhase::Closed => return None,
            VoiceReviewPhase::Recording => "Recording · Esc cancels",
            VoiceReviewPhase::Transcribing => "Transcribing · Esc cancels",
            VoiceReviewPhase::Review => "Review · Enter adds a line · Esc closes",
            VoiceReviewPhase::Recovered => "Recovered (target unavailable) · Esc closes",
        };
        let (target, editor) = self.draft.as_ref().expect("open draft");
        let area = Rect::new(0, 0, cols, rows);
        let mut buffer = Buffer::empty(area);
        if rows > 0 && cols > 0 {
            buffer.set_stringn(
                0,
                0,
                format!("Voice draft — {phase}"),
                cols as usize,
                Style::default().fg(palette.accent),
            );
        }
        if rows > 1 && cols > 0 {
            let copy_hint = if self.copyable_text().is_some() {
                "F6: Copiar rascunho · "
            } else {
                ""
            };
            buffer.set_stringn(
                0,
                1,
                format!(
                    "{copy_hint}{}/{} — not sent",
                    target.workspace_id, target.terminal_id
                ),
                cols as usize,
                Style::default(),
            );
        }
        if rows > 2 && cols > 0 {
            Paragraph::new(editor.with_caret())
                .wrap(Wrap { trim: false })
                .render(Rect::new(0, 2, cols, rows - 2), &mut buffer);
        }
        Some(FrameData::from_ratatui_buffer_with_hyperlinks(
            &buffer,
            None,
            &[],
        ))
    }

    fn phase(&self) -> VoiceReviewPhase {
        if !self.open {
            VoiceReviewPhase::Closed
        } else if self.core.is_recording() {
            VoiceReviewPhase::Recording
        } else if self.pending.is_some() {
            VoiceReviewPhase::Transcribing
        } else if self.detached {
            VoiceReviewPhase::Recovered
        } else {
            VoiceReviewPhase::Review
        }
    }

    fn copyable_text(&self) -> Option<&str> {
        if !matches!(
            self.phase(),
            VoiceReviewPhase::Review | VoiceReviewPhase::Recovered
        ) {
            return None;
        }
        let text = self.draft.as_ref()?.1.as_str();
        (!text.trim().is_empty()).then_some(text)
    }

    pub(super) fn handle_input(
        &mut self,
        event: &RawInputEvent,
        outcome: &mut ClientShellInput,
    ) -> bool {
        if !self.open {
            return false;
        }
        if let RawInputEvent::Key(key) = event {
            if key.code == KeyCode::F(6) && key.modifiers.is_empty() {
                if key.kind == KeyEventKind::Press {
                    if let Some(text) = self.copyable_text() {
                        outcome
                            .actions
                            .push(ClientShellAction::ClipboardWrite(text.as_bytes().to_vec()));
                    }
                }
                return true;
            }
        }
        let editor = &mut self.draft.as_mut().expect("open draft").1;
        match event {
            RawInputEvent::Key(key) => {
                if key.kind != KeyEventKind::Release {
                    match key.code {
                        KeyCode::Esc if key.kind == KeyEventKind::Press => {
                            if let Some(id) = self.pending {
                                self.abort(id);
                            } else {
                                self.open = false;
                            }
                            outcome.repaint = true;
                        }
                        KeyCode::Enter if key.modifiers.is_empty() => {
                            outcome.repaint |= editor.insert("\n");
                        }
                        _ => outcome.repaint |= editor.handle_key(key).is_some(),
                    }
                }
            }
            RawInputEvent::Text(text) => outcome.repaint |= editor.insert(text.as_str()),
            RawInputEvent::Paste(text) => outcome.repaint |= editor.insert(text),
            RawInputEvent::Mouse(_) => {}
            _ => return false,
        }
        true
    }
}
