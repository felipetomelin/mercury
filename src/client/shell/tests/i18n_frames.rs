//! Real renderer frames in both interface languages (English default, pt-BR).
use super::*;
use crate::i18n::Language;
use crate::protocol::{
    ClientShellProviderLimit, ClientShellProviderUsage, ClientShellUsageSummary,
};

fn config_for(lang: Language) -> ClientShellConfig {
    let mut config = Config::default();
    config.ui.language = lang;
    ClientShellConfig::from_config(&config)
}

fn text_of(frame: &FrameData) -> String {
    frame_rows(frame).join("\n")
}

fn prepared(lang: Language) -> ClientShellState {
    let mut state = ClientShellState::new(config_for(lang));
    state.set_snapshot(Box::new(snapshot()));
    state.set_pane_surface(surface());
    state
}

#[test]
fn default_config_renders_english() {
    assert_eq!(
        ClientShellConfig::from_config(&Config::default()).language,
        Language::En
    );
}

#[test]
fn usage_frame_follows_the_language() {
    let usage = ClientShellUsageSummary {
        activity: None,
        budgets: vec![],
        providers: vec![ClientShellProviderUsage {
            provider: "codex".into(),
            status: "atualizado".into(),
            detail: "Conta conectada".into(),
            observed_at_unix_ms: None,
            credits: None,
            plan_type: Some("business".into()),
            limits: vec![ClientShellProviderLimit {
                key: "individual".into(),
                used_permille: 770,
                window_minutes: None,
                resets_at_unix_ms: None,
            }],
        }],
    };
    for (lang, present, absent) in [
        (
            Language::En,
            [
                "Usage · connected accounts",
                "23% left",
                "77% used",
                "no budgets configured yet",
            ],
            ["utilizado", "orçamento", "contas conectadas"],
        ),
        (
            Language::PtBr,
            [
                "Usage · contas conectadas",
                "23% restante",
                "77% utilizado",
                "nenhum orçamento configurado ainda",
            ],
            ["left", "budgets configured", "connected accounts"],
        ),
    ] {
        let mut state = prepared(lang);
        let mut projected = snapshot();
        projected.usage = Some(usage.clone());
        state.set_snapshot(Box::new(projected));
        state.view = ClientShellView::Usage;
        let text = text_of(&state.compose(112, 27).expect("usage frame"));
        for needle in present {
            assert!(
                text.contains(needle),
                "{lang:?} missing {needle:?}:\n{text}"
            );
        }
        for needle in absent {
            assert!(!text.contains(needle), "{lang:?} has {needle:?}:\n{text}");
        }
    }
}

#[test]
fn crons_form_frame_follows_the_language() {
    use super::super::cron_form::{CronForm, Field};
    for (lang, present, absent) in [
        (
            Language::En,
            [
                "Crons · new schedule",
                "Weekdays",
                "[Ctrl+S Review]",
                "Next runs",
            ],
            ["novo agendamento", "Dias úteis", "Revisar"],
        ),
        (
            Language::PtBr,
            [
                "Crons · novo agendamento",
                "Dias úteis",
                "[Ctrl+S Revisar]",
                "Próximas execuções",
            ],
            ["new schedule", "Weekdays", "Review"],
        ),
    ] {
        let mut state = prepared(lang);
        state.view = ClientShellView::Crons;
        let mut form = CronForm::new("/workspace/mercury".into(), vec![], None, lang);
        form.set(Field::Offset, "-03:00");
        state.crons_view.form = Some(form);
        let text = text_of(&state.compose(112, 40).expect("cron frame"));
        for needle in present {
            assert!(
                text.contains(needle),
                "{lang:?} missing {needle:?}:\n{text}"
            );
        }
        for needle in absent {
            assert!(!text.contains(needle), "{lang:?} has {needle:?}:\n{text}");
        }
    }
}

#[test]
fn knowledge_frame_follows_the_language() {
    for (lang, present) in [
        (
            Language::En,
            [
                "Knowledge · local memory",
                "Notes: 42",
                "Chunks: 186",
                "Explicit relations: 73",
            ],
        ),
        (
            Language::PtBr,
            [
                "Knowledge · memória local",
                "Notas: 42",
                "Trechos: 186",
                "Relações explícitas: 73",
            ],
        ),
    ] {
        let mut state = prepared(lang);
        state.view = ClientShellView::Knowledge;
        state.knowledge_view.data = serde_json::json!({"enabled":true,"index":{"notes":42,"chunks":186,"relations":73,"summaries":9}});
        let text = text_of(&state.compose(112, 24).expect("knowledge frame"));
        for needle in present {
            assert!(
                text.contains(needle),
                "{lang:?} missing {needle:?}:\n{text}"
            );
        }
    }
}

#[test]
fn attention_header_counts_are_language_neutral() {
    // The sidebar chips are icon plus count only; both languages must render
    // the same header for the same agents.
    let render_header = |lang: Language| {
        let mut config = Config::default();
        config.ui.language = lang;
        config.ui.status_indicators = crate::config::StatusIndicatorStyle::Symbols;
        let mut state = ClientShellState::new(ClientShellConfig::from_config(&config));
        let mut projected = snapshot();
        projected.agents = vec![ClientShellAgent {
            pane_id: "pane_2".into(),
            workspace_id: "ws_1".into(),
            tab_id: "tab_1".into(),
            name: Some("agent".into()),
            display_agent: None,
            agent: Some("pi".into()),
            title: None,
            terminal_title: None,
            terminal_title_stripped: None,
            agent_status: AgentStatus::Blocked,
            state_change_seq: 1,
            state_labels: Vec::new(),
            tokens: Vec::new(),
            focused: false,
            usage: None,
        }];
        state.set_snapshot(Box::new(projected));
        state.set_pane_surface(surface());
        frame_rows(&state.compose(106, 30).expect("frame"))
            .into_iter()
            .find(|row| row.contains(" agents"))
            .expect("agents header")
    };
    let en = render_header(Language::En);
    assert!(en.contains("×1"), "{en}");
    assert_eq!(en, render_header(Language::PtBr));
}

#[test]
fn settings_language_tab_persists_the_choice_and_marks_the_current_language() {
    let mut state = prepared(Language::En);
    state.open_settings_overlay();
    state.select_settings_section(
        ClientSettingsSection::Language,
        &mut ClientShellInput::default(),
    );
    let text = text_of(&state.compose(106, 30).expect("settings frame"));
    assert!(text.contains("interface language"), "{text}");
    assert!(
        text.contains("English") && text.contains("Português (Brasil)"),
        "{text}"
    );
    match state.overlay.as_ref() {
        Some(ClientShellOverlay::Settings(settings)) => assert_eq!(settings.selected, 0),
        other => panic!("expected settings overlay, got {:?}", other.is_some()),
    }
}
