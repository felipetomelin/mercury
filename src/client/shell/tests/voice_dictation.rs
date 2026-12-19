//! End to end dictation through the TUI with a fake capture and engine.
//! The suite never opens a microphone and never runs whisper.
use super::super::voice_review::{system_backend, VoiceReviewPhase};
use super::*;
use crate::config::VoiceConfig;
use crate::i18n::Language;
use crate::voice_dictation::{DictationBackend, DictationUnavailable};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Default)]
struct Calls {
    starts: Vec<u64>,
    stops: Vec<u64>,
    cancels: Vec<u64>,
    configs: Vec<VoiceConfig>,
    refuse_start: Option<String>,
    refuse_stop: Option<String>,
    finished: Vec<(u64, Result<String, String>)>,
}

#[derive(Clone, Default)]
struct Fake(Rc<RefCell<Calls>>);

impl DictationBackend for Fake {
    fn start(&mut self, id: u64, config: &VoiceConfig) -> Result<(), DictationUnavailable> {
        let mut calls = self.0.borrow_mut();
        if let Some(message) = calls.refuse_start.clone() {
            return Err(DictationUnavailable(message));
        }
        calls.starts.push(id);
        calls.configs.push(config.clone());
        Ok(())
    }

    fn stop(&mut self, id: u64) -> Result<(), String> {
        let mut calls = self.0.borrow_mut();
        if let Some(message) = calls.refuse_stop.clone() {
            return Err(message);
        }
        calls.stops.push(id);
        Ok(())
    }

    fn cancel(&mut self, id: u64) {
        self.0.borrow_mut().cancels.push(id);
    }

    fn poll(&mut self) -> Vec<(u64, Result<String, String>)> {
        std::mem::take(&mut self.0.borrow_mut().finished)
    }
}

fn dictation_shell(enabled: bool) -> (ClientShellState, Fake) {
    let mut config = Config::default();
    config.voice.enabled = enabled;
    config.ui.language = Language::PtBr;
    let mut state = ClientShellState::new(ClientShellConfig::from_config(&config));
    let mut snap = snapshot();
    let mut other = snap.panes[0].clone();
    other.pane_id = "pane_2".into();
    other.terminal_id = Some("terminal-b".into());
    other.focused = false;
    snap.panes.push(other);
    state.set_snapshot(Box::new(snap));
    state.set_pane_surface(surface());
    state.overlay = None;
    let fake = Fake::default();
    state.set_dictation_backend(Box::new(fake.clone()));
    (state, fake)
}

/// The public shortcut: prefix (ctrl+b) then shift+v.
fn dictate(state: &mut ClientShellState) -> ClientShellInput {
    assert!(state.handle_input_bytes(&[0x02]).actions.is_empty());
    state.handle_input_bytes(b"V")
}

fn press(state: &mut ClientShellState, code: KeyCode) -> ClientShellInput {
    state.handle_raw_events(vec![RawInputEvent::Key(crate::input::TerminalKey::new(
        code,
        KeyModifiers::NONE,
    ))])
}

fn screen(state: &mut ClientShellState) -> String {
    frame_rows(&state.compose(100, 28).unwrap().frame).join("\n")
}

fn finish(fake: &Fake, id: u64, result: Result<&str, &str>) {
    fake.0
        .borrow_mut()
        .finished
        .push((id, result.map(str::to_owned).map_err(str::to_owned)));
}

fn assert_nothing_sent(input: &ClientShellInput) {
    assert!(input.requests.is_empty(), "no request may leave the shell");
    assert!(
        input
            .actions
            .iter()
            .all(|action| matches!(action, ClientShellAction::ClipboardWrite(_))),
        "only an explicit copy may be an action"
    );
}

#[test]
fn full_flow_records_transcribes_edits_and_copies_without_sending() {
    let (mut state, fake) = dictation_shell(true);
    let start = dictate(&mut state);
    assert_nothing_sent(&start);
    assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Recording);
    assert_eq!(fake.0.borrow().starts, vec![1]);
    let rows = screen(&mut state);
    assert!(rows.contains("Gravando"), "{rows}");
    assert!(rows.contains("microfone ativo"), "{rows}");
    assert!(rows.contains("prefix+shift+v"), "{rows}");
    assert!(rows.contains("ws_1/terminal-a"), "{rows}");
    assert!(!rows.contains("Copiar rascunho"));
    // Nothing is copyable while recording.
    assert!(press(&mut state, KeyCode::F(6)).actions.is_empty());

    // The same shortcut stops; the review consumes the prefix chord itself.
    let stop = dictate(&mut state);
    assert_nothing_sent(&stop);
    assert_eq!(fake.0.borrow().stops, vec![1]);
    assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Transcribing);
    let rows = screen(&mut state);
    assert!(rows.contains("Transcrevendo"), "{rows}");
    assert!(!rows.contains("Gravando"));
    assert!(press(&mut state, KeyCode::F(6)).actions.is_empty());

    finish(&fake, 1, Ok("abra src barra main ponto rs"));
    assert!(state.tick_dictation().repaint);
    assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Review);
    // Spoken symbols are converted before the text enters the draft.
    let text = state.voice_review_text().unwrap().to_owned();
    assert!(text.contains("src/main.rs"), "{text:?}");
    let rows = screen(&mut state);
    assert!(rows.contains("src/main.rs"), "{rows}");
    assert!(rows.contains("F6: Copiar rascunho"), "{rows}");
    assert!(rows.contains("não enviado"), "{rows}");

    // Enter in the editor adds a line and never sends.
    let enter = press(&mut state, KeyCode::Enter);
    assert_nothing_sent(&enter);
    assert!(enter.actions.is_empty());
    assert_eq!(
        state.voice_review_text(),
        Some(format!("{text}\n").as_str())
    );

    let copy = press(&mut state, KeyCode::F(6));
    assert!(copy.requests.is_empty());
    assert!(
        matches!(&copy.actions[..], [ClientShellAction::ClipboardWrite(bytes)] if bytes == format!("{text}\n").as_bytes())
    );
    assert!(fake.0.borrow().cancels.is_empty());
}

#[test]
fn each_dictation_appends_after_the_existing_draft() {
    let (mut state, fake) = dictation_shell(true);
    dictate(&mut state);
    dictate(&mut state);
    finish(&fake, 1, Ok("primeira frase"));
    state.tick_dictation();
    // Review is open: the shortcut records again, and the draft is preserved.
    dictate(&mut state);
    assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Recording);
    assert_eq!(fake.0.borrow().starts, vec![1, 2]);
    dictate(&mut state);
    finish(&fake, 2, Ok("segunda frase"));
    state.tick_dictation();
    assert_eq!(
        state.voice_review_text(),
        Some("primeira frase segunda frase")
    );
}

#[test]
fn dictation_is_off_by_default_and_says_so() {
    let (mut state, fake) = dictation_shell(false);
    let input = dictate(&mut state);
    assert_nothing_sent(&input);
    assert!(fake.0.borrow().starts.is_empty());
    assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Closed);
    let message = state.endpoint_error.clone().unwrap();
    assert!(message.contains("Ditado desligado"), "{message}");
    assert!(message.contains("[voice]"), "{message}");
    // The terminal underneath is not replaced by a review overlay.
    assert!(!screen(&mut state).contains("Rascunho de voz"));
    assert!(!Config::default().voice.enabled);
}

#[test]
fn model_not_configured_reports_clearly_and_leaves_the_tui_usable() {
    let (mut state, fake) = dictation_shell(true);
    fake.0.borrow_mut().refuse_start =
        Some("Modelo de voz não configurado: defina model_path em [voice]".into());
    let input = dictate(&mut state);
    assert_nothing_sent(&input);
    assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Closed);
    assert_eq!(state.voice_review_text(), None);
    let message = state.endpoint_error.clone().unwrap();
    assert!(
        message.contains("Modelo de voz não configurado"),
        "{message}"
    );
    assert!(screen(&mut state).contains("Modelo de voz não configurado"));
    // The same shortcut works once the problem is fixed.
    fake.0.borrow_mut().refuse_start = None;
    dictate(&mut state);
    assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Recording);
}

#[test]
fn denied_start_keeps_an_existing_draft_reviewable() {
    let (mut state, fake) = dictation_shell(true);
    dictate(&mut state);
    dictate(&mut state);
    finish(&fake, 1, Ok("texto bom"));
    state.tick_dictation();
    fake.0.borrow_mut().refuse_start = Some("Permissão de microfone negada".into());
    dictate(&mut state);
    assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Review);
    assert_eq!(state.voice_review_text(), Some("texto bom"));
    let rows = screen(&mut state);
    assert!(rows.contains("Permissão de microfone negada"), "{rows}");
    assert!(rows.contains("Copiar rascunho"));
}

#[test]
fn esc_cancels_a_recording_and_discards_it_without_touching_the_draft() {
    let (mut state, fake) = dictation_shell(true);
    dictate(&mut state);
    dictate(&mut state);
    finish(&fake, 1, Ok("rascunho anterior"));
    state.tick_dictation();

    dictate(&mut state);
    assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Recording);
    let cancel = press(&mut state, KeyCode::Esc);
    assert_nothing_sent(&cancel);
    assert_eq!(fake.0.borrow().cancels, vec![2]);
    assert!(
        fake.0.borrow().stops.len() == 1,
        "cancel must not stop+keep"
    );
    assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Review);
    assert_eq!(state.voice_review_text(), Some("rascunho anterior"));
    // A result that was already in flight is ignored.
    finish(&fake, 2, Ok("atrasado"));
    state.tick_dictation();
    assert_eq!(state.voice_review_text(), Some("rascunho anterior"));
}

#[test]
fn esc_cancels_a_transcription_and_its_late_result_is_ignored() {
    let (mut state, fake) = dictation_shell(true);
    dictate(&mut state);
    dictate(&mut state);
    assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Transcribing);
    press(&mut state, KeyCode::Esc);
    assert_eq!(fake.0.borrow().cancels, vec![1]);
    assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Review);
    finish(&fake, 1, Ok("resultado tardio"));
    assert!(!state.tick_dictation().repaint);
    assert_eq!(state.voice_review_text(), Some(""));
}

#[test]
fn a_result_from_an_older_session_never_completes_the_current_one() {
    let (mut state, fake) = dictation_shell(true);
    dictate(&mut state);
    press(&mut state, KeyCode::Esc);
    dictate(&mut state);
    dictate(&mut state);
    assert_eq!(fake.0.borrow().starts, vec![1, 2]);
    finish(&fake, 1, Ok("da sessao antiga"));
    state.tick_dictation();
    assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Transcribing);
    assert_eq!(state.voice_review_text(), Some(""));
    finish(&fake, 2, Ok("da sessao atual"));
    state.tick_dictation();
    assert_eq!(state.voice_review_text(), Some("da sessao atual"));
}

#[test]
fn transcription_failure_preserves_the_draft_and_shows_the_reason() {
    let (mut state, fake) = dictation_shell(true);
    dictate(&mut state);
    paste_text(&mut state, "Já digitado");
    dictate(&mut state);
    finish(
        &fake,
        1,
        Err("whisper-cli terminou com exit status: 3: modelo corrompido"),
    );
    assert!(state.tick_dictation().repaint);
    assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Review);
    assert_eq!(state.voice_review_text(), Some("Já digitado"));
    let rows = screen(&mut state);
    assert!(rows.contains("Falha na transcrição"), "{rows}");
    assert!(rows.contains("modelo corrompido"), "{rows}");
    // Copy is still available for the preserved draft; the notice clears on Esc.
    assert!(rows.contains("Copiar rascunho"));
    // The failed session is over: a retry starts cleanly.
    dictate(&mut state);
    assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Recording);
    assert!(!screen(&mut state).contains("Falha na transcrição"));
}

#[test]
fn stop_failure_ends_the_session_and_keeps_the_draft() {
    let (mut state, fake) = dictation_shell(true);
    dictate(&mut state);
    paste_text(&mut state, "parcial");
    fake.0.borrow_mut().refuse_stop = Some("Nenhum áudio capturado".into());
    dictate(&mut state);
    assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Review);
    assert_eq!(state.voice_review_text(), Some("parcial"));
    assert!(screen(&mut state).contains("Nenhum áudio capturado"));
    // No ghost session: late results are dropped and a new dictation can start.
    finish(&fake, 1, Ok("fantasma"));
    state.tick_dictation();
    assert_eq!(state.voice_review_text(), Some("parcial"));
    fake.0.borrow_mut().refuse_stop = None;
    dictate(&mut state);
    assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Recording);
}

#[test]
fn empty_or_unsafe_results_leave_the_draft_alone_with_a_notice() {
    for (text, expected) in [
        ("   ", "Nada foi reconhecido"),
        ("ls\r", "caracteres de controle"),
    ] {
        let (mut state, fake) = dictation_shell(true);
        dictate(&mut state);
        paste_text(&mut state, "base");
        dictate(&mut state);
        finish(&fake, 1, Ok(text));
        state.tick_dictation();
        assert_eq!(state.voice_review_text(), Some("base"));
        assert!(screen(&mut state).contains(expected), "{text:?}");
        assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Review);
    }
}

#[test]
fn changing_focus_during_dictation_does_not_redirect_the_text() {
    let (mut state, fake) = dictation_shell(true);
    dictate(&mut state);
    paste_text(&mut state, "alvo A:");
    let mut moved = state.snapshot.as_deref().unwrap().clone();
    moved.revision = 2;
    moved.focused_pane_id = Some("pane_2".into());
    moved.panes[0].focused = false;
    moved.panes[1].focused = true;
    state.set_snapshot(Box::new(moved));
    dictate(&mut state);
    finish(&fake, 1, Ok("revise o arquivo"));
    state.tick_dictation();
    assert_eq!(state.voice_review_text(), Some("alvo A: revise o arquivo"));
    let rows = screen(&mut state);
    assert!(rows.contains("ws_1/terminal-a"), "{rows}");
    assert!(!rows.contains("terminal-b"), "{rows}");
    assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Review);
}

#[test]
fn a_replaced_terminal_keeps_the_text_recoverable() {
    let (mut state, fake) = dictation_shell(true);
    dictate(&mut state);
    paste_text(&mut state, "contexto");
    dictate(&mut state);
    let mut replaced = state.snapshot.as_deref().unwrap().clone();
    replaced.revision = 2;
    replaced.panes[0].terminal_id = Some("terminal-novo".into());
    state.set_snapshot(Box::new(replaced));
    finish(&fake, 1, Ok("não perca"));
    state.tick_dictation();
    assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Recovered);
    assert_eq!(state.voice_review_text(), Some("contexto não perca"));
    let rows = screen(&mut state);
    assert!(rows.contains("Recuperado"), "{rows}");
    assert!(rows.contains("terminal-a") && !rows.contains("terminal-novo"));
    let copy = press(&mut state, KeyCode::F(6));
    assert!(matches!(
        &copy.actions[..],
        [ClientShellAction::ClipboardWrite(_)]
    ));
}

#[test]
fn remote_endpoints_never_start_dictation() {
    let (mut state, fake) = dictation_shell(true);
    let remote =
        crate::client::endpoint::ProfileId::parse("0123456789abcdef0123456789abcdef").unwrap();
    state.active_endpoint_id = ClientEndpointId::Ssh(remote);
    let input = dictate(&mut state);
    assert!(input.requests.is_empty());
    assert!(fake.0.borrow().starts.is_empty());
    assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Closed);
    let message = state.endpoint_error.clone().unwrap();
    assert!(message.contains("remoto"), "{message}");
}

#[test]
fn panes_without_a_terminal_identity_disable_dictation() {
    let (mut state, fake) = dictation_shell(true);
    let mut legacy = state.snapshot.as_deref().unwrap().clone();
    legacy.revision = 2;
    for pane in &mut legacy.panes {
        pane.terminal_id = None;
    }
    state.set_snapshot(Box::new(legacy));
    dictate(&mut state);
    assert!(fake.0.borrow().starts.is_empty());
    assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Closed);
    assert!(state.endpoint_error.is_some());
}

#[test]
fn other_platforms_report_the_feature_as_unavailable() {
    let Err(DictationUnavailable(message)) = system_backend(false, Language::PtBr) else {
        panic!("unsupported platform must not produce a backend");
    };
    assert_eq!(message, "Ditado indisponível nesta plataforma");

    // Without an injected backend, a platform without support says so in the UI.
    let mut config = Config::default();
    config.voice.enabled = true;
    // The unavailable-platform assertion below checks the Portuguese UI copy.
    config.ui.language = Language::PtBr;
    let mut state = ClientShellState::new(ClientShellConfig::from_config(&config));
    state.set_snapshot(Box::new(snapshot()));
    state.set_pane_surface(surface());
    state.overlay = None;
    dictate(&mut state);
    let message = state.endpoint_error.clone().unwrap();
    if cfg!(target_os = "macos") {
        // The test build never reaches the real microphone adapter.
        assert!(message.contains("não injetada"), "{message}");
    } else {
        assert!(
            message.contains("indisponível nesta plataforma"),
            "{message}"
        );
    }
    assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Closed);
}

#[test]
fn a_plain_prefix_chord_inside_the_review_is_swallowed_not_typed() {
    let (mut state, _fake) = dictation_shell(true);
    dictate(&mut state);
    // ctrl+b then an unrelated key must not leak into the draft.
    state.handle_input_bytes(&[0x02]);
    state.handle_input_bytes(b"q");
    assert_eq!(state.voice_review_text(), Some(""));
    assert_eq!(state.voice_review_phase(), VoiceReviewPhase::Recording);
}

#[test]
fn live_config_reload_updates_the_voice_section() {
    let (mut state, fake) = dictation_shell(false);
    let mut reloaded = Config::default();
    reloaded.voice.enabled = true;
    reloaded.voice.language = "en".into();
    state.config.apply_live_config(&reloaded, &[], &[]);
    dictate(&mut state);
    let calls = fake.0.borrow();
    assert_eq!(calls.starts, vec![1]);
    assert_eq!(calls.configs[0].language, "en");
}

fn paste_text(state: &mut ClientShellState, text: &str) {
    let input = state.handle_raw_events(vec![RawInputEvent::Paste(text.into())]);
    assert!(input.requests.is_empty());
}
