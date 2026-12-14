//! Opt-in documentation exporter. Uses the real renderer and fictional data;
//! never connects to a server, account, vault, or agent.
use super::*;
use crate::protocol::{
    ClientShellProviderLimit, ClientShellProviderUsage, ClientShellUsageActivity,
    ClientShellUsageSummary,
};

/// `MERCURY_README_LANGUAGE` is `en` (default) or `pt-BR`.
fn readme_language() -> crate::i18n::Language {
    match std::env::var("MERCURY_README_LANGUAGE").as_deref() {
        Err(_) | Ok("") | Ok("en") => crate::i18n::Language::En,
        Ok("pt-BR") => crate::i18n::Language::PtBr,
        Ok(other) => panic!("MERCURY_README_LANGUAGE must be en or pt-BR, got {other:?}"),
    }
}

#[test]
#[ignore = "manual README asset generation; see scripts/render_readme_assets.py"]
fn export_public_readme_frames() {
    let root = std::path::PathBuf::from(
        std::env::var_os("MERCURY_README_FRAMES").expect("set MERCURY_README_FRAMES"),
    );
    std::fs::create_dir_all(&root).unwrap();
    export_frames(&root, readme_language());
}

fn export_frames(root: &std::path::Path, lang: crate::i18n::Language) {
    let pt = lang == crate::i18n::Language::PtBr;
    let now = time::OffsetDateTime::now_utc().unix_timestamp() * 1000;
    let mut projected = snapshot();
    projected.workspaces[0].label = "mercury-demo".into();
    projected.workspaces[0].new_workspace_cwd = "/workspace/mercury".into();
    projected.panes[0].cwd = Some("/workspace/mercury".into());
    projected.worktree_directory = "/workspace/.worktrees".into();
    projected.usage = Some(ClientShellUsageSummary {
        providers: vec![
            ClientShellProviderUsage {
                provider: "claude".into(),
                status: "atualizado".into(),
                detail: if pt {
                    "Conta conectada"
                } else {
                    "Account connected"
                }
                .into(),
                observed_at_unix_ms: Some(now),
                credits: None,
                plan_type: Some("enterprise".into()),
                limits: vec![],
            },
            ClientShellProviderUsage {
                provider: "codex".into(),
                status: "atualizado".into(),
                detail: if pt {
                    "Conta conectada"
                } else {
                    "Account connected"
                }
                .into(),
                observed_at_unix_ms: Some(now),
                credits: None,
                plan_type: Some("business".into()),
                limits: vec![ClientShellProviderLimit {
                    key: "individual".into(),
                    used_permille: 420,
                    window_minutes: None,
                    resets_at_unix_ms: Some(now + 172800000),
                }],
            },
        ],
        budgets: vec![],
        activity: Some(ClientShellUsageActivity {
            tokens_today: 1240000,
            cache_read_today: 870000,
            input_today: 1000000,
            cost_microusd_today: Some(3750000),
            daily_tokens: vec![130000, 220000, 160000, 450000, 850000, 640000, 1240000],
            last_activity: vec![("codex".into(), now - 12000)],
        }),
    });
    let mut ui_config = Config::default();
    ui_config.ui.language = lang;
    let mut config = ClientShellConfig::from_config(&ui_config);
    config.palette = Palette::catppuccin();
    let mut state = ClientShellState::new(config);
    state.set_snapshot(Box::new(projected));
    state.set_pane_surface(surface());
    state.view = ClientShellView::Usage;
    state.usage_view_reveal_cursor = false;
    let frame = state.compose(112, 27).expect("usage frame");
    std::fs::write(
        root.join("usage.json"),
        serde_json::to_vec(&frame.frame).unwrap(),
    )
    .unwrap();

    state.view = ClientShellView::Crons;
    let mut form =
        super::super::cron_form::CronForm::new("/workspace/mercury".into(), vec![], None, lang);
    use super::super::cron_form::Field;
    form.set(
        Field::Name,
        if pt {
            "Revisão diária do projeto"
        } else {
            "Daily project review"
        },
    );
    form.set(Field::Offset, "-03:00");
    form.set(
        Field::Prompt,
        if pt {
            "Revise as mudanças e resuma os próximos passos."
        } else {
            "Review the changes and summarize the next steps."
        },
    );
    let offset = mercury_cron::job::parse_utc_offset("-03:00").unwrap();
    let mut at = time::OffsetDateTime::parse(
        "2026-11-05T12:00:00Z",
        &time::format_description::well_known::Rfc3339,
    )
    .unwrap();
    let schedule = mercury_cron::Schedule::parse(&form.schedule().unwrap(), at, offset).unwrap();
    for _ in 0..3 {
        at = schedule.next_after(at).unwrap();
        form.preview.push(at.unix_timestamp());
    }
    form.preview_key = form.key().ok();
    state.crons_view.form = Some(form);
    let frame = state.compose(112, 32).expect("cron frame");
    std::fs::write(
        root.join("crons.json"),
        serde_json::to_vec(&frame.frame).unwrap(),
    )
    .unwrap();

    state.view = ClientShellView::Knowledge;
    state.knowledge_view.data = serde_json::json!({"enabled":true,"index":{"notes":42,"chunks":186,"relations":73,"summaries":9}});
    let frame = state.compose(112, 24).expect("knowledge frame");
    std::fs::write(
        root.join("knowledge.json"),
        serde_json::to_vec(&frame.frame).unwrap(),
    )
    .unwrap();

    // Session list sorted by attention: waiting on you, finished and unseen, working.
    let mut projected = snapshot();
    let names = [
        ("pane_1", "acme-api", AgentStatus::Working, 1),
        ("pane_2", "billing-web", AgentStatus::Blocked, 2),
        ("pane_3", "docs-site", AgentStatus::Working, 3),
        ("pane_4", "infra-tools", AgentStatus::Working, 4),
    ];
    let (workspace, tab, pane) = (
        projected.workspaces[0].clone(),
        projected.tabs[0].clone(),
        projected.panes[0].clone(),
    );
    projected.workspaces.clear();
    projected.tabs.clear();
    projected.panes.clear();
    for (index, (pane_id, label, status, seq)) in names.iter().enumerate() {
        let id = index + 1;
        let mut workspace = workspace.clone();
        workspace.workspace_id = format!("ws_{id}");
        workspace.active_tab_id = format!("tab_{id}");
        workspace.label = (*label).into();
        workspace.new_workspace_cwd = format!("/workspace/{label}");
        workspace.project_path = Some(format!("/workspace/{label}"));
        workspace.number = id;
        workspace.focused = id == 1;
        workspace.agent_status = *status;
        projected.workspaces.push(workspace);
        let mut tab = tab.clone();
        tab.tab_id = format!("tab_{id}");
        tab.workspace_id = format!("ws_{id}");
        tab.focused = id == 1;
        tab.agent_status = *status;
        projected.tabs.push(tab);
        let mut pane = pane.clone();
        pane.pane_id = (*pane_id).into();
        pane.workspace_id = format!("ws_{id}");
        pane.tab_id = format!("tab_{id}");
        pane.cwd = Some(format!("/workspace/{label}"));
        pane.foreground_cwd = pane.cwd.clone();
        pane.focused = id == 1;
        projected.panes.push(pane);
        projected.agents.push(ClientShellAgent {
            pane_id: (*pane_id).into(),
            workspace_id: format!("ws_{id}"),
            tab_id: format!("tab_{id}"),
            name: Some(if id % 2 == 0 { "claude" } else { "codex" }.into()),
            display_agent: None,
            agent: Some(if id % 2 == 0 { "claude" } else { "codex" }.into()),
            title: None,
            terminal_title: None,
            terminal_title_stripped: None,
            agent_status: *status,
            state_change_seq: *seq,
            state_labels: Vec::new(),
            tokens: Vec::new(),
            focused: id == 1,
            usage: None,
        });
    }
    projected.focused_workspace_id = Some("ws_1".into());
    projected.focused_tab_id = Some("tab_1".into());
    projected.focused_pane_id = Some("pane_1".into());
    let mut config = Config::default();
    config.ui.status_indicators = crate::config::StatusIndicatorStyle::Symbols;
    config.ui.agent_panel_sort = crate::config::AgentPanelSortConfig::Priority;
    let mut config = ClientShellConfig::from_config(&config);
    config.palette = Palette::catppuccin();
    let mut state = ClientShellState::new(config);
    let demo_surface = |revision: u64| {
        let mut surface = surface();
        surface.projection_revision = revision;
        surface.surface_revision = revision;
        let text = Buffer::with_lines([
            "acme-api: running the test suite",
            "  38 passed, 0 failed",
            "  working on the retry policy...",
        ]);
        surface.frame = FrameData::from_ratatui_buffer_with_hyperlinks(&text, None, &[]);
        surface.panes[0].rect.width = 34;
        surface.panes[0].rect.height = 3;
        surface.panes[0].inner_rect = surface.panes[0].rect.clone();
        surface
    };
    state.set_snapshot(Box::new(projected.clone()));
    state.set_pane_surface(demo_surface(1));
    // docs-site finishes while another session is in focus: finished and unseen.
    projected.revision = 2;
    projected.agents[2].agent_status = AgentStatus::Idle;
    projected.agents[2].state_change_seq = 5;
    projected.workspaces[2].agent_status = AgentStatus::Idle;
    projected.tabs[2].agent_status = AgentStatus::Idle;
    state.set_snapshot(Box::new(projected));
    state.set_pane_surface(demo_surface(2));
    let frame = state.compose(112, 24).expect("attention frame");
    std::fs::write(
        root.join("attention.json"),
        serde_json::to_vec(&frame.frame).unwrap(),
    )
    .unwrap();
}
