//! Estado de atenção na TUI (ADR 0002): contagem agregada no cabeçalho do painel
//! de agents, derivada do status já projetado pelo cliente (fonte única do toast).

use super::*;

fn agent(pane: &str, status: AgentStatus, seq: u64) -> ClientShellAgent {
    ClientShellAgent {
        pane_id: pane.into(),
        workspace_id: "ws_1".into(),
        tab_id: "tab_1".into(),
        name: Some(format!("agent {pane}")),
        display_agent: None,
        agent: Some("pi".into()),
        title: None,
        terminal_title: None,
        terminal_title_stripped: None,
        agent_status: status,
        state_change_seq: seq,
        state_labels: Vec::new(),
        tokens: Vec::new(),
        focused: false,
        usage: None,
    }
}

fn snapshot_with(revision: u64, agents: Vec<ClientShellAgent>) -> ClientShellSnapshot {
    let mut projected = snapshot();
    projected.revision = revision;
    for agent in &agents {
        if projected
            .panes
            .iter()
            .all(|pane| pane.pane_id != agent.pane_id)
        {
            let mut pane = projected.panes[0].clone();
            pane.pane_id = agent.pane_id.clone();
            pane.focused = false;
            projected.panes.push(pane);
        }
    }
    projected.agents = agents;
    projected
}

/// Superfície cujos panes visíveis são `panes` (o foco do usuário).
fn surface_for(revision: u64, panes: &[&str]) -> PaneSurfaceFrame {
    let mut surface = surface();
    surface.projection_revision = revision;
    surface.surface_revision = revision;
    let template = surface.panes[0].clone();
    surface.panes = panes
        .iter()
        .map(|pane_id| PaneSurfacePane {
            pane_id: (*pane_id).into(),
            ..template.clone()
        })
        .collect();
    surface
}

fn new_state() -> ClientShellState {
    let mut config = Config::default();
    config.ui.status_indicators = crate::config::StatusIndicatorStyle::Symbols;
    ClientShellState::new(ClientShellConfig::from_config(&config))
}

fn render(state: &mut ClientShellState, width: u16, height: u16) -> Vec<String> {
    frame_rows(&state.compose(width, height).expect("frame"))
}

/// Linha do cabeçalho do painel de agents (a que contém " agents").
fn header(rows: &[String]) -> String {
    rows.iter()
        .find(|row| row.contains(" agents"))
        .unwrap_or_else(|| panic!("agents header not found: {rows:#?}"))
        .clone()
}

fn show(state: &mut ClientShellState, revision: u64, agents: Vec<ClientShellAgent>) -> String {
    state.set_snapshot(Box::new(snapshot_with(revision, agents)));
    state.set_pane_surface(surface_for(revision, &["pane_1"]));
    header(&render(state, 106, 30))
}

#[test]
fn blocked_agent_shows_needs_you_alert_and_clears_when_working_again() {
    let mut state = new_state();
    let idle = show(&mut state, 1, vec![agent("pane_2", AgentStatus::Idle, 1)]);
    assert!(!idle.contains('×') && !idle.contains('◐'), "{idle}");

    let blocked = show(
        &mut state,
        2,
        vec![agent("pane_2", AgentStatus::Blocked, 2)],
    );
    assert!(blocked.contains("×1"), "blocked header: {blocked}");

    let working = show(
        &mut state,
        3,
        vec![agent("pane_2", AgentStatus::Working, 3)],
    );
    assert!(!working.contains('×'), "alert must clear: {working}");
    assert!(working.contains("◐1"), "working header: {working}");
}

#[test]
fn unseen_completion_appears_once_and_disappears_on_focus_without_reappearing() {
    let mut state = new_state();
    show(
        &mut state,
        1,
        vec![agent("pane_2", AgentStatus::Working, 1)],
    );

    let done = show(&mut state, 2, vec![agent("pane_2", AgentStatus::Idle, 2)]);
    assert!(done.contains("✓1"), "unseen completion: {done}");

    // Reconexão relê o mesmo estado: continua 1, sem duplicar.
    let reconnect = show(&mut state, 3, vec![agent("pane_2", AgentStatus::Idle, 2)]);
    assert!(
        reconnect.contains("✓1") && !reconnect.contains("✓2"),
        "{reconnect}"
    );

    // Focar o pane marca como visto.
    state.set_pane_surface(surface_for(3, &["pane_2"]));
    let seen = header(&render(&mut state, 106, 30));
    assert!(!seen.contains('✓'), "focus must mark as seen: {seen}");

    // Reconexão depois de visto não revive o alerta.
    let again = show(&mut state, 4, vec![agent("pane_2", AgentStatus::Idle, 2)]);
    assert!(
        !again.contains('✓'),
        "seen completion must not return: {again}"
    );
}

#[test]
fn unknown_agent_does_not_alert() {
    let mut state = new_state();
    let unknown = show(
        &mut state,
        1,
        vec![agent("pane_2", AgentStatus::Unknown, 0)],
    );
    for glyph in ['×', '◐', '✓'] {
        assert!(!unknown.contains(glyph), "{glyph} in {unknown}");
    }
}

#[test]
fn counts_aggregate_across_agents_in_urgency_order() {
    let mut state = new_state();
    let both = show(
        &mut state,
        1,
        vec![
            agent("pane_2", AgentStatus::Blocked, 1),
            agent("pane_3", AgentStatus::Blocked, 1),
            agent("pane_4", AgentStatus::Working, 1),
        ],
    );
    let blocked = both.find("×2").unwrap_or_else(|| panic!("{both}"));
    let working = both.find("◐1").unwrap_or_else(|| panic!("{both}"));
    assert!(blocked < working, "{both}");
}

#[test]
fn narrow_sidebar_keeps_layout_intact_and_sort_label_visible() {
    let mut state = new_state();
    state.set_snapshot(Box::new(snapshot_with(
        1,
        vec![
            agent("pane_2", AgentStatus::Blocked, 1),
            agent("pane_3", AgentStatus::Working, 1),
        ],
    )));
    state.set_pane_surface(surface_for(1, &["pane_1"]));
    for width in [12u16, 20, 30, 40, 60, 106] {
        let frame = state.compose(width, 12).expect("narrow frame");
        assert_eq!(frame.cells.len(), width as usize * 12, "width {width}");
        let rows = frame_rows(&frame);
        // Se há espaço para o rótulo de ordenação, os chips nunca o sobrescrevem.
        if let Some(header) = rows.iter().find(|row| row.contains(" agents")) {
            if header.contains("×1") {
                assert!(header.contains("grouped"), "width {width}: {header}");
            }
        }
    }
}
