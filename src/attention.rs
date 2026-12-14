//! Estado de atenção: situação de um agente para o usuário (ADR 0002).
//!
//! Redução pura de `AgentInfo` em três estados, sem I/O. CLI e IDE devem derivar
//! o mesmo resultado daqui.
//!
//! - `Blocked` vira [`Attention::NeedsYou`]. A API não diz se o bloqueio veio de
//!   hook ou de heurística de tela (`terminal/state.rs`); aqui os dois são iguais.
//! - `Working` vira [`Attention::Working`].
//! - Um `completion_seq` maior que o "visto" do pane vira
//!   [`Attention::FinishedUnseen`]. O sinal é por `completion_seq`, não por `Done`
//!   (que some só com o foco), então reconectar e reler o mesmo snapshot não
//!   sinaliza de novo depois de marcado como visto.
//! - `Unknown` e `launch_pending` não geram alerta: ainda não há leitura confiável.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::api::schema::{AgentInfo, AgentStatus};
use crate::i18n::{Language, Msg};

/// Ordenado do mais para o menos urgente (`Ord` segue a ordem das variantes).
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Attention {
    /// Precisa de você: agente bloqueado.
    NeedsYou,
    /// Terminou e ainda não foi visto.
    FinishedUnseen,
    /// Trabalhando sozinho.
    Working,
}

impl Attention {
    /// Estado de atenção de um agente já projetado pelo cliente da TUI
    /// (`EndpointAgentPresentation`): `Blocked` precisa de você, `Done` é conclusão
    /// ainda não vista (vira `Idle` ao focar) e `Working` trabalha sozinho.
    /// `Idle`/`Unknown` não alertam. É a mesma fonte do toast de conclusão.
    pub fn from_projected_status(status: AgentStatus) -> Option<Self> {
        match status {
            AgentStatus::Blocked => Some(Self::NeedsYou),
            AgentStatus::Done => Some(Self::FinishedUnseen),
            AgentStatus::Working => Some(Self::Working),
            AgentStatus::Idle | AgentStatus::Unknown => None,
        }
    }

    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::NeedsYou => Msg::AttentionNeedsYou,
            Self::FinishedUnseen => Msg::AttentionFinishedUnseen,
            Self::Working => Msg::AttentionWorking,
        }
        .text(lang)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AttentionEntry {
    pub attention: Attention,
    pub pane_id: String,
    pub terminal_id: String,
    pub workspace_id: String,
    pub tab_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completion_seq: Option<u64>,
}

/// Último `completion_seq` visto por pane.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SeenCompletions(HashMap<String, u64>);

impl SeenCompletions {
    /// Marca como visto até `seq`; nunca recua.
    pub fn mark_seen(&mut self, pane_id: &str, seq: u64) {
        let seen = self.0.entry(pane_id.to_owned()).or_insert(0);
        *seen = (*seen).max(seq);
    }

    /// Marca como vistas todas as conclusões atuais.
    pub fn mark_all_seen(&mut self, agents: &[AgentInfo]) {
        for agent in agents {
            if let Some(seq) = agent.completion_seq {
                self.mark_seen(&agent.pane_id, seq);
            }
        }
    }

    /// Marca como vista a conclusão atual de um único pane.
    pub fn mark_pane_seen(&mut self, agents: &[AgentInfo], pane_id: &str) -> bool {
        let Some(agent) = agents.iter().find(|agent| agent.pane_id == pane_id) else {
            return false;
        };
        if let Some(seq) = agent.completion_seq {
            self.mark_seen(pane_id, seq);
        }
        true
    }

    pub fn is_seen(&self, pane_id: &str, seq: u64) -> bool {
        self.seen(pane_id).is_some_and(|seen| seq <= seen)
    }

    fn seen(&self, pane_id: &str) -> Option<u64> {
        self.0.get(pane_id).copied()
    }
}

fn classify(agent: &AgentInfo, seen: &SeenCompletions) -> Option<Attention> {
    if agent.launch_pending {
        return None;
    }
    match agent.agent_status {
        AgentStatus::Blocked => Some(Attention::NeedsYou),
        AgentStatus::Working => Some(Attention::Working),
        AgentStatus::Unknown => None,
        AgentStatus::Idle | AgentStatus::Done => {
            let seq = agent.completion_seq?;
            seen.seen(&agent.pane_id)
                .is_none_or(|seen| seq > seen)
                .then_some(Attention::FinishedUnseen)
        }
    }
}

/// Agentes sem atenção pendente ficam de fora. Ordem: urgência, depois a ordem
/// de entrada.
pub fn reduce(agents: &[AgentInfo], seen: &SeenCompletions) -> Vec<AttentionEntry> {
    let mut entries: Vec<AttentionEntry> = agents
        .iter()
        .filter_map(|agent| {
            Some(AttentionEntry {
                attention: classify(agent, seen)?,
                pane_id: agent.pane_id.clone(),
                terminal_id: agent.terminal_id.clone(),
                workspace_id: agent.workspace_id.clone(),
                tab_id: agent.tab_id.clone(),
                name: agent.name.clone(),
                agent: agent.display_agent.clone().or_else(|| agent.agent.clone()),
                completion_seq: agent.completion_seq,
            })
        })
        .collect();
    entries.sort_by_key(|entry| entry.attention);
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(pane: &str, status: AgentStatus, completion_seq: Option<u64>) -> AgentInfo {
        serde_json::from_value(serde_json::json!({
            "terminal_id": format!("t-{pane}"),
            "agent_status": status,
            "workspace_id": "w1",
            "tab_id": "w1:1",
            "pane_id": pane,
            "focused": false,
            "completion_seq": completion_seq,
            "revision": 1,
        }))
        .unwrap()
    }

    fn states(agents: &[AgentInfo], seen: &SeenCompletions) -> Vec<(String, Attention)> {
        reduce(agents, seen)
            .into_iter()
            .map(|e| (e.pane_id, e.attention))
            .collect()
    }

    #[test]
    fn blocked_needs_you() {
        let got = states(
            &[agent("p1", AgentStatus::Blocked, None)],
            &SeenCompletions::default(),
        );
        assert_eq!(got, [("p1".into(), Attention::NeedsYou)]);
    }

    #[test]
    fn working_is_working() {
        let got = states(
            &[agent("p1", AgentStatus::Working, None)],
            &SeenCompletions::default(),
        );
        assert_eq!(got, [("p1".into(), Attention::Working)]);
    }

    #[test]
    fn completion_beyond_seen_is_finished_unseen() {
        let mut seen = SeenCompletions::default();
        seen.mark_seen("p1", 4);
        let agents = [
            agent("p1", AgentStatus::Idle, Some(5)),
            agent("p2", AgentStatus::Done, Some(1)),
        ];
        assert_eq!(
            states(&agents, &seen),
            [
                ("p1".into(), Attention::FinishedUnseen),
                ("p2".into(), Attention::FinishedUnseen)
            ]
        );
    }

    #[test]
    fn marking_seen_clears_and_reconnect_does_not_duplicate() {
        let agents = [agent("p1", AgentStatus::Done, Some(5))];
        let mut seen = SeenCompletions::default();
        assert_eq!(reduce(&agents, &seen).len(), 1);
        seen.mark_seen("p1", 5);
        assert!(reduce(&agents, &seen).is_empty());
        // Reconexão: mesmo snapshot (mesmo completion_seq), mesmo Done.
        assert!(reduce(&agents.clone(), &seen).is_empty());
        // Uma nova conclusão sinaliza de novo.
        let next = [agent("p1", AgentStatus::Idle, Some(6))];
        assert_eq!(reduce(&next, &seen).len(), 1);
    }

    #[test]
    fn mark_seen_never_regresses() {
        let mut seen = SeenCompletions::default();
        seen.mark_seen("p1", 5);
        seen.mark_seen("p1", 3);
        assert!(reduce(&[agent("p1", AgentStatus::Idle, Some(5))], &seen).is_empty());
    }

    #[test]
    fn mark_all_seen_covers_current_completions() {
        let agents = [
            agent("p1", AgentStatus::Idle, Some(2)),
            agent("p2", AgentStatus::Working, None),
        ];
        let mut seen = SeenCompletions::default();
        seen.mark_all_seen(&agents);
        assert_eq!(states(&agents, &seen), [("p2".into(), Attention::Working)]);
    }

    #[test]
    fn mark_pane_seen_is_idempotent_and_targets_one_pane() {
        let agents = [
            agent("p1", AgentStatus::Idle, Some(2)),
            agent("p2", AgentStatus::Idle, Some(3)),
        ];
        let mut seen = SeenCompletions::default();
        assert!(seen.mark_pane_seen(&agents, "p1"));
        let once = seen.clone();
        assert!(seen.mark_pane_seen(&agents, "p1"));
        assert_eq!(seen, once);
        assert_eq!(
            states(&agents, &seen),
            [("p2".into(), Attention::FinishedUnseen)]
        );
        assert!(!seen.mark_pane_seen(&agents, "nope"));
        // Uma conclusão mais nova do mesmo pane volta a alertar.
        let next = [agent("p1", AgentStatus::Idle, Some(7))];
        assert_eq!(states(&next, &seen).len(), 1);
    }

    #[test]
    fn returning_to_work_clears_needs_you() {
        let seen = SeenCompletions::default();
        let blocked = [agent("p1", AgentStatus::Blocked, None)];
        assert_eq!(states(&blocked, &seen)[0].1, Attention::NeedsYou);
        let working = [agent("p1", AgentStatus::Working, None)];
        assert_eq!(states(&working, &seen), [("p1".into(), Attention::Working)]);
    }

    #[test]
    fn unknown_and_launch_pending_do_not_alert() {
        let mut pending = agent("p2", AgentStatus::Blocked, Some(9));
        pending.launch_pending = true;
        let agents = [
            agent("p1", AgentStatus::Unknown, Some(3)),
            pending,
            agent("p3", AgentStatus::Idle, None),
        ];
        assert!(reduce(&agents, &SeenCompletions::default()).is_empty());
    }

    #[test]
    fn ordered_by_urgency_then_input_order() {
        let agents = [
            agent("p1", AgentStatus::Working, None),
            agent("p2", AgentStatus::Idle, Some(1)),
            agent("p3", AgentStatus::Blocked, None),
            agent("p4", AgentStatus::Blocked, None),
            agent("p5", AgentStatus::Working, None),
        ];
        let order: Vec<_> = states(&agents, &SeenCompletions::default())
            .into_iter()
            .map(|(pane, _)| pane)
            .collect();
        assert_eq!(order, ["p3", "p4", "p2", "p1", "p5"]);
    }
}
