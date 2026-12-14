//! `attention.*`: "visto" compartilhado por CLI, TUI e IDE (ADR 0005).

use crate::api::schema::{AttentionMarkSeenParams, ResponseResult};
use crate::app::App;

use super::responses::{encode_error, encode_success};

impl App {
    fn attention_entries(&self) -> Vec<crate::attention::AttentionEntry> {
        crate::attention::reduce(&self.collect_agent_infos(), &self.state.attention_seen)
    }

    pub(super) fn handle_attention_get(&self, id: String) -> String {
        encode_success(
            id,
            ResponseResult::AttentionList {
                entries: self.attention_entries(),
            },
        )
    }

    /// Idempotente; nunca recua o visto (`SeenCompletions::mark_seen`).
    pub(super) fn handle_attention_mark_seen(
        &mut self,
        id: String,
        params: AttentionMarkSeenParams,
    ) -> String {
        let agents = self.collect_agent_infos();
        match (params.pane_id, params.all) {
            (Some(pane_id), false) => {
                if let Some(seq) = params.completion_seq {
                    let Some(agent) = agents.iter().find(|agent| agent.pane_id == pane_id) else {
                        return encode_error(id, "pane_not_found", "agent pane not found");
                    };
                    if agent.completion_seq.is_some_and(|current| seq <= current) {
                        self.state.attention_seen.mark_seen(&pane_id, seq);
                    }
                } else if !self.state.attention_seen.mark_pane_seen(&agents, &pane_id) {
                    return encode_error(
                        id,
                        "pane_not_found",
                        format!("agent pane {pane_id} not found"),
                    );
                }
            }
            (None, true) => self.state.attention_seen.mark_all_seen(&agents),
            _ => {
                return encode_error(
                    id,
                    "invalid_request",
                    "attention.mark_seen needs exactly one of pane_id or all=true",
                );
            }
        }
        // Espelha o reconhecimento nos panes do servidor para a projeção da TUI.
        let pane_ids: Vec<_> = agents
            .iter()
            .filter(|agent| {
                agent
                    .completion_seq
                    .is_some_and(|seq| self.state.attention_seen.is_seen(&agent.pane_id, seq))
            })
            .filter_map(|agent| self.parse_pane_id(&agent.pane_id))
            .collect();
        for (ws_idx, pane_id) in pane_ids {
            if let Some(pane) = self.state.workspaces[ws_idx].pane_state_mut(pane_id) {
                pane.seen = true;
            }
        }
        self.handle_attention_get(id)
    }
}

#[cfg(test)]
mod tests {
    use crate::api::schema::{
        AttentionMarkSeenParams, EmptyParams, Method, Request, ResponseResult, SuccessResponse,
    };
    use crate::attention::Attention;
    use crate::{config::Config, workspace::Workspace};

    fn app() -> crate::app::App {
        let (_api_tx, api_rx) = tokio::sync::mpsc::unbounded_channel();
        let mut app = crate::app::App::new(
            &Config::default(),
            crate::app::AppPolicy::TEST,
            None,
            api_rx,
            crate::api::EventHub::default(),
        );
        app.state.workspaces = vec![Workspace::test_new("attention")];
        app.state.ensure_test_terminals();
        app.state.active = Some(0);
        app
    }

    fn call(app: &mut crate::app::App, method: Method) -> serde_json::Value {
        let response = app.handle_api_request(Request {
            id: "r".into(),
            method,
        });
        serde_json::from_str(&response).unwrap()
    }

    fn entries(value: serde_json::Value) -> Vec<crate::attention::AttentionEntry> {
        let success: SuccessResponse = serde_json::from_value(value).unwrap();
        let ResponseResult::AttentionList { entries } = success.result else {
            panic!("expected attention list");
        };
        entries
    }

    /// Coloca uma conclusão no primeiro terminal de agente do app de teste.
    fn complete(app: &mut crate::app::App, seq: u64) -> String {
        let terminal_id = app.state.terminals.keys().next().unwrap().clone();
        let terminal = app.state.terminals.get_mut(&terminal_id).unwrap();
        terminal.agent_name = Some("claude".into());
        terminal.state = crate::detect::AgentState::Idle;
        terminal.last_agent_completion_seq = Some(seq);
        app.collect_agent_infos()[0].pane_id.clone()
    }

    #[test]
    fn get_reports_finished_unseen_then_mark_seen_clears_it_idempotently() {
        let mut app = app();
        let pane = complete(&mut app, 5);
        let got = entries(call(&mut app, Method::AttentionGet(EmptyParams::default())));
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].attention, Attention::FinishedUnseen);

        let mark = || {
            Method::AttentionMarkSeen(AttentionMarkSeenParams {
                pane_id: Some(pane.clone()),
                all: false,
                completion_seq: None,
            })
        };
        assert!(entries(call(&mut app, mark())).is_empty());
        assert!(entries(call(&mut app, mark())).is_empty());
        // Reconexão: reler não duplica.
        assert!(entries(call(&mut app, Method::AttentionGet(EmptyParams::default()))).is_empty());
        // Uma nova conclusão volta a alertar.
        complete(&mut app, 6);
        assert_eq!(
            entries(call(&mut app, Method::AttentionGet(EmptyParams::default()))).len(),
            1
        );
    }

    #[test]
    fn mark_seen_never_regresses_and_all_covers_current() {
        let mut app = app();
        let pane = complete(&mut app, 9);
        call(
            &mut app,
            Method::AttentionMarkSeen(AttentionMarkSeenParams {
                pane_id: None,
                all: true,
                completion_seq: None,
            }),
        );
        // Conclusão mais antiga (seq 4) não faz o visto recuar nem alerta.
        complete(&mut app, 4);
        call(
            &mut app,
            Method::AttentionMarkSeen(AttentionMarkSeenParams {
                pane_id: Some(pane),
                all: false,
                completion_seq: None,
            }),
        );
        assert!(entries(call(&mut app, Method::AttentionGet(EmptyParams::default()))).is_empty());
        complete(&mut app, 9);
        assert!(entries(call(&mut app, Method::AttentionGet(EmptyParams::default()))).is_empty());
    }

    #[test]
    fn tui_focus_and_api_share_seen_and_restart_resets_it() {
        let mut app = app();
        let pane = complete(&mut app, 5);
        assert_eq!(
            entries(call(&mut app, Method::AttentionGet(EmptyParams::default()))).len(),
            1
        );
        app.state.mark_active_tab_seen();
        assert!(entries(call(&mut app, Method::AttentionGet(EmptyParams::default()))).is_empty());
        complete(&mut app, 6);
        call(
            &mut app,
            Method::AttentionMarkSeen(AttentionMarkSeenParams {
                pane_id: Some(pane.clone()),
                all: false,
                completion_seq: None,
            }),
        );
        let (ws_idx, pane_id) = app.parse_pane_id(&pane).unwrap();
        assert!(
            app.state.workspaces[ws_idx]
                .pane_state(pane_id)
                .unwrap()
                .seen
        );
        // Novo App representa outra sessão do servidor: sem store herdado.
        let mut restarted = super::tests::app();
        complete(&mut restarted, 6);
        assert_eq!(
            entries(call(
                &mut restarted,
                Method::AttentionGet(EmptyParams::default())
            ))
            .len(),
            1
        );
    }

    #[test]
    fn all_marks_multiple_agent_panes_and_single_target_preserves_others() {
        let mut app = app();
        app.state.workspaces[0].test_add_tab(None);
        app.state.ensure_test_terminals();
        for terminal in app.state.terminals.values_mut() {
            terminal.agent_name = Some("claude".into());
            terminal.state = crate::detect::AgentState::Idle;
            terminal.last_agent_completion_seq = Some(5);
        }
        let initial = entries(call(&mut app, Method::AttentionGet(EmptyParams::default())));
        assert_eq!(initial.len(), 2);
        let single = entries(call(
            &mut app,
            Method::AttentionMarkSeen(AttentionMarkSeenParams {
                pane_id: Some(initial[0].pane_id.clone()),
                all: false,
                completion_seq: None,
            }),
        ));
        assert_eq!(single.len(), 1);
        assert_eq!(single[0].pane_id, initial[1].pane_id);
        for _ in 0..2 {
            assert!(entries(call(
                &mut app,
                Method::AttentionMarkSeen(AttentionMarkSeenParams {
                    pane_id: None,
                    all: true,
                    completion_seq: None,
                })
            ))
            .is_empty());
        }
    }

    #[test]
    fn stale_display_acknowledgement_does_not_erase_new_completion() {
        let mut app = app();
        let pane = complete(&mut app, 5);
        complete(&mut app, 6);
        let remaining = entries(call(
            &mut app,
            Method::AttentionMarkSeen(AttentionMarkSeenParams {
                pane_id: Some(pane),
                all: false,
                completion_seq: Some(5),
            }),
        ));
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].completion_seq, Some(6));
    }

    #[test]
    fn mark_seen_validates_params() {
        let mut app = app();
        complete(&mut app, 1);
        for params in [
            AttentionMarkSeenParams::default(),
            AttentionMarkSeenParams {
                pane_id: Some("p".into()),
                all: true,
                completion_seq: None,
            },
        ] {
            let value = call(&mut app, Method::AttentionMarkSeen(params));
            assert_eq!(value["error"]["code"], "invalid_request");
        }
        let value = call(
            &mut app,
            Method::AttentionMarkSeen(AttentionMarkSeenParams {
                pane_id: Some("nope".into()),
                all: false,
                completion_seq: None,
            }),
        );
        assert_eq!(value["error"]["code"], "pane_not_found");
    }
}
