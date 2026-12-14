use super::super::voice_draft::Completion;
use super::super::voice_review::{VoicePaneIdentity, VoiceReviewPhase, VoiceTargets};
use super::*;

const PANES: &[VoicePaneIdentity<'_>] = &[
    VoicePaneIdentity {
        pane_id: "pane_1",
        terminal_id: "terminal-a",
    },
    VoicePaneIdentity {
        pane_id: "pane_2",
        terminal_id: "terminal-b",
    },
];

fn projection<'a>(revision: u64, panes: &'a [VoicePaneIdentity<'a>]) -> VoiceTargets<'a> {
    VoiceTargets {
        boot_id: "boot-1",
        revision,
        panes,
    }
}

fn shell() -> ClientShellState {
    let mut state = ClientShellState::new(ClientShellConfig::from_config(&Config::default()));
    let mut snap = snapshot();
    let mut other = snap.panes[0].clone();
    other.pane_id = "pane_2".into();
    other.focused = false;
    snap.panes.push(other);
    state.set_snapshot(Box::new(snap));
    state.set_pane_surface(surface());
    state.overlay = None;
    state
}

fn paste(state: &mut ClientShellState, text: &str) {
    let input = state.handle_raw_events(vec![RawInputEvent::Paste(text.into())]);
    assert!(input.requests.is_empty());
    assert!(input.repaint);
}

fn key(state: &mut ClientShellState, code: KeyCode) -> ClientShellInput {
    state.handle_raw_events(vec![RawInputEvent::Key(crate::input::TerminalKey::new(
        code,
        KeyModifiers::NONE,
    ))])
}

#[test]
fn transcript_is_rendered_and_edited_locally_after_focus_changes() {
    let mut state = shell();
    let id = state.start_voice_review(projection(1, PANES)).unwrap();
    assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Recording);
    paste(&mut state, "Já digitado");
    let mut changed = state.snapshot.as_deref().unwrap().clone();
    changed.revision = 2;
    changed.focused_pane_id = Some("pane_2".into());
    changed.panes[0].focused = false;
    changed.panes[1].focused = true;
    state.set_snapshot(Box::new(changed));
    let mut changed_surface = surface();
    changed_surface.projection_revision = 2;
    state.set_pane_surface(changed_surface);

    assert!(state.stop_voice_review(id));
    assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Transcribing);
    paste(&mut state, " + revisão");
    assert_eq!(
        state.complete_voice_review(
            id,
            "use cargo test\r\nsrc/main.rs".into(),
            Some(projection(2, PANES))
        ),
        Completion::Appended
    );
    assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Review);
    assert_eq!(
        state.voice_review_text(),
        Some("Já digitado + revisão use cargo test\nsrc/main.rs")
    );
    let composed = state.compose(100, 28).unwrap();
    let rows = frame_rows(&composed.frame).join("\n");
    assert!(rows.contains("src/main.rs"));
    assert!(rows.contains("terminal-a"));
    assert!(!rows.contains("terminal-b"));

    assert!(key(&mut state, KeyCode::Backspace).requests.is_empty());
    assert!(key(&mut state, KeyCode::Enter).requests.is_empty());
    assert_eq!(
        state.voice_review_text(),
        Some("Já digitado + revisão use cargo test\nsrc/main.r\n")
    );
}

#[test]
fn copy_writes_only_the_exact_edited_draft_without_consuming_it() {
    let mut state = shell();
    let id = state.start_voice_review(projection(1, PANES)).unwrap();
    paste(&mut state, "  Revisão:");
    assert!(state.stop_voice_review(id));
    assert_eq!(
        state.complete_voice_review(
            id,
            "use cargo test\nsrc/main.rs".into(),
            Some(projection(1, PANES))
        ),
        Completion::Appended
    );
    assert!(key(&mut state, KeyCode::Backspace).actions.is_empty());
    paste(&mut state, "s  \n");
    let expected = "  Revisão: use cargo test\nsrc/main.rs  \n";
    assert_eq!(state.voice_review_text(), Some(expected));

    // Discard each action instead of dispatching it to the real clipboard.
    // An unconfirmed write leaves the exact same draft available to copy again.
    for _ in 0..2 {
        let copy = key(&mut state, KeyCode::F(6));
        assert!(copy.requests.is_empty());
        assert!(
            matches!(&copy.actions[..], [ClientShellAction::ClipboardWrite(bytes)] if bytes == expected.as_bytes())
        );
        assert_eq!(state.voice_review_text(), Some(expected));
        assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Review);
    }
    for kind in [
        crossterm::event::KeyEventKind::Repeat,
        crossterm::event::KeyEventKind::Release,
    ] {
        let event =
            crate::input::TerminalKey::new(KeyCode::F(6), KeyModifiers::NONE).with_kind(kind);
        let input = state.handle_raw_events(vec![RawInputEvent::Key(event)]);
        assert!(input.requests.is_empty() && input.actions.is_empty());
    }
    let rows = frame_rows(&state.compose(100, 28).unwrap().frame).join("\n");
    assert!(rows.contains("F6: Copiar rascunho"));
}

#[test]
fn copy_is_unavailable_for_empty_blank_or_pending_drafts() {
    fn assert_not_copyable(state: &mut ClientShellState) {
        let input = key(state, KeyCode::F(6));
        assert!(input.requests.is_empty() && input.actions.is_empty());
        let rows = frame_rows(&state.compose(100, 28).unwrap().frame).join("\n");
        assert!(!rows.contains("Copiar rascunho"));
    }

    let mut state = shell();
    let id = state.start_voice_review(projection(1, PANES)).unwrap();
    paste(&mut state, "parcial");
    assert_not_copyable(&mut state);
    assert!(state.stop_voice_review(id));
    assert_not_copyable(&mut state);

    let mut state = shell();
    let id = state.start_voice_review(projection(1, PANES)).unwrap();
    assert!(state.abort_voice_review(id));
    assert_not_copyable(&mut state);
    paste(&mut state, " \n ");
    assert_not_copyable(&mut state);
}

#[test]
fn replaced_terminal_keeps_a_detached_editable_draft() {
    let mut state = shell();
    let id = state.start_voice_review(projection(1, PANES)).unwrap();
    paste(&mut state, "Contexto:");
    assert!(state.stop_voice_review(id));
    let mut changed = state.snapshot.as_deref().unwrap().clone();
    changed.revision = 2;
    state.set_snapshot(Box::new(changed));
    let replacement = [VoicePaneIdentity {
        pane_id: "pane_1",
        terminal_id: "new-terminal",
    }];
    assert!(matches!(
        state.complete_voice_review(
            id,
            "revise src/lib.rs".into(),
            Some(projection(2, &replacement))
        ),
        Completion::Recoverable { .. }
    ));
    assert_eq!(
        state.voice_review_text(),
        Some("Contexto: revise src/lib.rs")
    );
    let rows = frame_rows(&state.compose(100, 28).unwrap().frame).join("\n");
    assert!(rows.contains("Recuperado"));
    assert!(rows.contains("terminal-a"));
    assert!(!rows.contains("new-terminal"));
    paste(&mut state, " — editável");
    assert_eq!(
        state.voice_review_text(),
        Some("Contexto: revise src/lib.rs — editável")
    );
    let copy = key(&mut state, KeyCode::F(6));
    assert!(copy.requests.is_empty());
    assert!(matches!(
        &copy.actions[..],
        [ClientShellAction::ClipboardWrite(bytes)]
            if bytes == "Contexto: revise src/lib.rs — editável".as_bytes()
    ));
    let close = key(&mut state, KeyCode::Esc);
    assert!(close.requests.is_empty() && close.actions.is_empty());
    assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Closed);
    assert!(state
        .start_voice_review(projection(2, &replacement))
        .is_none());
    assert!(state.reopen_voice_review());
    assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Recovered);
    assert_eq!(
        state.voice_review_text(),
        Some("Contexto: revise src/lib.rs — editável")
    );
}

#[test]
fn cancel_consumes_input_locally_even_with_a_popup_and_invalidates_callback() {
    let mut state = shell();
    let id = state.start_voice_review(projection(1, PANES)).unwrap();
    paste(&mut state, "preservado");
    assert!(state.stop_voice_review(id));
    state.popup_terminal_id = Some("new-popup".into());
    let cancel = key(&mut state, KeyCode::Esc);
    assert!(cancel.requests.is_empty() && cancel.actions.is_empty());
    assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Review);
    assert_eq!(
        state.complete_voice_review(id, "atrasado".into(), Some(projection(1, PANES))),
        Completion::Ignored
    );
    assert_eq!(state.voice_review_text(), Some("preservado"));
    let enter = key(&mut state, KeyCode::Enter);
    assert!(enter.requests.is_empty() && enter.actions.is_empty());
    assert_eq!(state.voice_review_text(), Some("preservado\n"));
}

#[test]
fn capture_failure_closes_only_the_matching_session() {
    let mut state = shell();
    let id = state.start_voice_review(projection(1, PANES)).unwrap();
    paste(&mut state, "texto anterior");
    assert!(state.abort_voice_review(id));
    assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Review);
    let current = state.start_voice_review(projection(1, PANES)).unwrap();
    assert!(!state.abort_voice_review(id));
    assert!(state.stop_voice_review(current));
    assert_eq!(state.voice_review_text(), Some("texto anterior"));
}

#[test]
fn start_requires_current_local_terminal_identity() {
    let mut state = shell();
    assert!(state.start_voice_review(projection(0, PANES)).is_none());
    assert!(state
        .start_voice_review(projection(1, &PANES[1..]))
        .is_none());
    let remote =
        crate::client::endpoint::ProfileId::parse("0123456789abcdef0123456789abcdef").unwrap();
    state.active_endpoint_id = ClientEndpointId::Ssh(remote);
    assert!(state.start_voice_review(projection(1, PANES)).is_none());
    assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Closed);
}

#[test]
fn unsafe_completion_does_not_change_the_editor() {
    let mut state = shell();
    let id = state.start_voice_review(projection(1, PANES)).unwrap();
    paste(&mut state, "preservado");
    assert!(state.stop_voice_review(id));
    assert_eq!(
        state.complete_voice_review(id, "cargo test\r".into(), Some(projection(1, PANES))),
        Completion::UnsafeText
    );
    assert_eq!(state.voice_review_text(), Some("preservado"));
    assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Review);
}
