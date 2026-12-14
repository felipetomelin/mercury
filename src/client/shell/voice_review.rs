//! Dictation review in the TUI: a local draft pinned to its terminal. Audio
//! and transcription live behind `DictationBackend`; nothing here sends text
//! to an agent or writes to a PTY.
use super::voice_draft::{
    append_transcript, Completion, DictationId, LocalDraftTarget, VoiceDraft,
};
use super::*;
use crate::i18n::{Language, Msg};
use crate::raw_input::RawInputEvent;
use crate::voice_dictation::{DictationBackend, DictationUnavailable};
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
    /// Created on the first dictation; tests inject a fake instead.
    backend: Option<Box<dyn DictationBackend>>,
    /// Last problem (failure, denied permission), shown inside the review.
    notice: Option<String>,
    /// The prefix key was pressed inside the review and its second key is pending.
    chord: bool,
}

/// Boot ID, projection revision and `(pane_id, terminal_id)` pairs.
type OwnedVoiceTargets = (String, u64, Vec<(String, String)>);

/// The real backend exists only on macOS; other platforms report it as unavailable.
pub(super) fn system_backend(
    supported: bool,
    lang: Language,
) -> Result<Box<dyn DictationBackend>, DictationUnavailable> {
    if !supported {
        return Err(DictationUnavailable(
            Msg::VoiceUnavailablePlatform.text(lang).into(),
        ));
    }
    #[cfg(all(target_os = "macos", not(test)))]
    {
        Ok(Box::new(
            crate::voice_local_dictation::LocalDictation::system(),
        ))
    }
    #[cfg(any(not(target_os = "macos"), test))]
    {
        // The suite never opens a microphone: tests inject their own backend.
        Err(DictationUnavailable("Captura de áudio não injetada".into()))
    }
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

    #[cfg(test)]
    pub(super) fn stop_voice_review(&mut self, id: DictationId) -> bool {
        self.voice_review.core.stop(id)
    }

    #[cfg(test)]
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

    /// Test seam: replaces the capture and engine with a fake.
    #[cfg(test)]
    pub(super) fn set_dictation_backend(&mut self, backend: Box<dyn DictationBackend>) {
        self.voice_review.backend = Some(backend);
    }

    fn voice_message(&mut self, message: String) {
        if self.voice_review.open {
            self.voice_review.notice = Some(message);
        } else {
            self.set_endpoint_error(message);
        }
    }

    /// Identities of the local endpoint's panes, copied so the caller can keep
    /// using `&mut self`. Panes without a terminal identity are left out.
    fn owned_voice_targets(&self) -> Option<OwnedVoiceTargets> {
        let snapshot = self
            .endpoints
            .iter()
            .find(|endpoint| {
                endpoint.endpoint_id == ClientEndpointId::Local
                    && endpoint.status == ClientEndpointStatus::Online
            })?
            .snapshot
            .as_deref()?;
        let panes = snapshot
            .panes
            .iter()
            .filter_map(|pane| {
                let terminal_id = pane.terminal_id.as_deref().filter(|id| !id.is_empty())?;
                Some((pane.pane_id.clone(), terminal_id.to_owned()))
            })
            .collect();
        Some((snapshot.boot_id.clone(), snapshot.revision, panes))
    }

    /// Start or stop dictation (the public shortcut).
    pub(super) fn toggle_dictation(&mut self, outcome: &mut ClientShellInput) {
        outcome.repaint = true;
        match self.voice_review.phase() {
            VoiceReviewPhase::Recording => {
                self.stop_dictation();
                return;
            }
            VoiceReviewPhase::Transcribing => {
                self.voice_message("Transcrevendo. Esc cancela".into());
                return;
            }
            _ => {}
        }
        if let Err(message) = self.start_dictation() {
            self.voice_message(message);
        }
    }

    fn start_dictation(&mut self) -> Result<(), String> {
        let lang = self.config.language;
        if !self.config.voice.enabled {
            return Err(Msg::VoiceDisabled.text(lang).into());
        }
        if self.active_endpoint_id != ClientEndpointId::Local {
            return Err(Msg::VoiceRemote.text(lang).into());
        }
        if self.voice_review.backend.is_none() {
            self.voice_review.backend =
                Some(system_backend(cfg!(target_os = "macos"), lang).map_err(|err| err.0)?);
        }
        let (boot_id, revision, panes) = self
            .owned_voice_targets()
            .ok_or(Msg::VoiceNoTerminal.text(lang))?;
        let identities: Vec<VoicePaneIdentity<'_>> = panes
            .iter()
            .map(|(pane_id, terminal_id)| VoicePaneIdentity {
                pane_id,
                terminal_id,
            })
            .collect();
        let was_open = self.voice_review.open;
        let had_draft = self.voice_review.draft.is_some();
        let id = self
            .start_voice_review(VoiceTargets {
                boot_id: &boot_id,
                revision,
                panes: &identities,
            })
            .ok_or(Msg::VoiceBusy.text(lang))?;
        self.voice_review.notice = None;
        let config = self.config.voice.clone();
        let started = self
            .voice_review
            .backend
            .as_mut()
            .map(|backend| backend.start(id.raw(), &config));
        if let Some(Err(unavailable)) = started {
            let review = &mut self.voice_review;
            review.abort(id);
            if !had_draft {
                review.draft = None;
            }
            review.open = was_open && review.draft.is_some();
            return Err(unavailable.0);
        }
        Ok(())
    }

    fn stop_dictation(&mut self) {
        let Some(id) = self.voice_review.pending else {
            return;
        };
        let review = &mut self.voice_review;
        if !review.core.stop(id) {
            return;
        }
        let stopped = review.backend.as_mut().map_or(
            Err(Msg::VoiceNoCapture.text(self.config.language).to_owned()),
            |backend| backend.stop(id.raw()),
        );
        if let Err(message) = stopped {
            review.abort(id);
            review.notice = Some(message);
        }
    }

    /// Collects finished transcriptions. Results for a session that was
    /// cancelled, replaced or never started are dropped here.
    pub(crate) fn tick_dictation(&mut self) -> ClientShellInput {
        let mut outcome = ClientShellInput::default();
        let finished = match self.voice_review.backend.as_mut() {
            Some(backend) => backend.poll(),
            None => return outcome,
        };
        for (raw, result) in finished {
            let Some(id) = self.voice_review.pending.filter(|id| id.raw() == raw) else {
                continue;
            };
            if self.voice_review.core.is_recording() {
                continue;
            }
            outcome.repaint = true;
            match result {
                Ok(text) => {
                    let text = crate::transcript_text::spoken_symbols_to_text(&text);
                    let target = self.owned_voice_targets();
                    let identities: Option<Vec<VoicePaneIdentity<'_>>> =
                        target.as_ref().map(|(_, _, panes)| {
                            panes
                                .iter()
                                .map(|(pane_id, terminal_id)| VoicePaneIdentity {
                                    pane_id,
                                    terminal_id,
                                })
                                .collect()
                        });
                    let targets = target.as_ref().zip(identities.as_deref()).map(
                        |((boot_id, revision, _), panes)| VoiceTargets {
                            boot_id,
                            revision: *revision,
                            panes,
                        },
                    );
                    match self.complete_voice_review(id, text, targets) {
                        Completion::Empty => {
                            self.voice_review.notice = Some(
                                Msg::VoiceNothingRecognized
                                    .text(self.config.language)
                                    .into(),
                            );
                        }
                        Completion::UnsafeText => {
                            self.voice_review.notice =
                                Some(Msg::VoiceDiscardedControl.text(self.config.language).into());
                        }
                        Completion::Appended | Completion::Recoverable { .. } => {
                            self.voice_review.notice = None;
                        }
                        Completion::Ignored => {}
                    }
                }
                Err(message) => {
                    self.voice_review.abort(id);
                    self.voice_review.notice =
                        Some(Msg::VoiceTranscriptionFailed.fmt(self.config.language, &[&message]));
                }
            }
        }
        outcome
    }

    /// Handles the review's keyboard. The prefix chord reaches the dictation
    /// shortcut here because the review otherwise consumes every key.
    pub(super) fn handle_voice_review_event(
        &mut self,
        event: &RawInputEvent,
        outcome: &mut ClientShellInput,
    ) -> bool {
        if !self.voice_review.open {
            return false;
        }
        if let RawInputEvent::Key(key) = event {
            if key.kind == KeyEventKind::Press {
                if std::mem::take(&mut self.voice_review.chord) {
                    let dictate = matches!(
                        crate::input::resolve_prefix_binding(&self.config.keybinds.keybinds, key),
                        Some(crate::input::KeybindMatch::Action(
                            crate::input::KeybindAction::Dictate
                        ))
                    );
                    if dictate {
                        self.toggle_dictation(outcome);
                    }
                    outcome.repaint = true;
                    return true;
                }
                if self.config.keybinds.matches_prefix(key) {
                    self.voice_review.chord = true;
                    outcome.repaint = true;
                    return true;
                }
            }
        }
        self.voice_review.handle_input(event, outcome)
    }

    #[cfg(test)]
    pub(super) fn reopen_voice_review(&mut self) -> bool {
        self.voice_review.open = self.voice_review.draft.is_some();
        self.voice_review.open
    }

    #[cfg(test)]
    pub(super) fn voice_review_phase(&self) -> VoiceReviewPhase {
        self.voice_review.phase()
    }

    #[cfg(test)]
    pub(super) fn voice_review_text(&self) -> Option<&str> {
        self.voice_review.draft.as_ref().map(|(_, e)| e.as_str())
    }
}

impl VoiceReview {
    fn abort(&mut self, id: DictationId) -> bool {
        if !self.core.abort(id) {
            return false;
        }
        if let Some(backend) = self.backend.as_mut() {
            backend.cancel(id.raw());
        }
        self.pending = None;
        true
    }

    pub(super) fn render(
        &self,
        cols: u16,
        rows: u16,
        palette: &Palette,
        stop_hint: &str,
        lang: Language,
    ) -> Option<FrameData> {
        use ratatui::widgets::{Paragraph, Widget, Wrap};

        let phase = match self.phase() {
            VoiceReviewPhase::Closed => return None,
            VoiceReviewPhase::Recording => Msg::VoicePhaseRecording.fmt(lang, &[&stop_hint]),
            VoiceReviewPhase::Transcribing => Msg::VoicePhaseTranscribing.text(lang).to_owned(),
            VoiceReviewPhase::Review => Msg::VoicePhaseReview.fmt(lang, &[&stop_hint]),
            VoiceReviewPhase::Recovered => Msg::VoicePhaseRecovered.text(lang).to_owned(),
        };
        let recording = self.phase() == VoiceReviewPhase::Recording;
        let (target, editor) = self.draft.as_ref().expect("open draft");
        let area = Rect::new(0, 0, cols, rows);
        let mut buffer = Buffer::empty(area);
        if rows > 0 && cols > 0 {
            buffer.set_stringn(
                0,
                0,
                Msg::VoiceDraftTitle.fmt(lang, &[&phase]),
                cols as usize,
                Style::default().fg(if recording {
                    palette.red
                } else {
                    palette.accent
                }),
            );
        }
        if rows > 1 && cols > 0 {
            let copy_hint = if self.copyable_text().is_some() {
                Msg::VoiceCopyHint.text(lang)
            } else {
                ""
            };
            buffer.set_stringn(
                0,
                1,
                Msg::VoiceTargetLine.fmt(
                    lang,
                    &[&copy_hint, &target.workspace_id, &target.terminal_id],
                ),
                cols as usize,
                Style::default(),
            );
        }
        let mut top = 2;
        if let Some(notice) = self.notice.as_deref().filter(|_| rows > 2 && cols > 0) {
            buffer.set_stringn(
                0,
                2,
                notice,
                cols as usize,
                Style::default().fg(palette.red),
            );
            top = 3;
        }
        if rows > top && cols > 0 {
            Paragraph::new(editor.with_caret())
                .wrap(Wrap { trim: false })
                .render(Rect::new(0, top, cols, rows - top), &mut buffer);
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
                            self.notice = None;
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
