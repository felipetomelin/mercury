//! `usage.*` API methods (Fase 2, D10 in `docs/dev/usage-ui-design.md`).

use crate::api::schema::{
    ResponseResult, UsageActivityInfo, UsageBudgetInfo, UsageCreditsInfo, UsageLimitInfo,
    UsageProviderInfo, UsageReportStatuslineParams, UsageSnapshotInfo,
};
use crate::app::App;
use crate::protocol::{ClientShellBudgetLevel, ClientShellBudgetUnit, ClientShellUsageSummary};

use super::responses::{encode_error, encode_success};

impl App {
    /// `usage.snapshot`: read-only view of the Usage tab model. Reuses
    /// `usage_summary_wire` (the TUI source); never queries a provider.
    pub(super) fn handle_usage_snapshot(&self, id: String) -> String {
        let now_ms = (time::OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000) as i64;
        let summary = self.usage_summary_wire();
        encode_success(
            id,
            ResponseResult::UsageSnapshot {
                usage: usage_snapshot_info(summary.as_ref(), now_ms),
            },
        )
    }

    /// `usage.report_statusline`: exact context/cost/limits for one pane,
    /// forwarded by the `mercury statusline` bridge. The payload is parsed and
    /// validated here; everything else (overlay onto the pane's usage, cost
    /// ledger, provider limits) lives in `src/app/usage.rs`.
    pub(super) fn handle_usage_report_statusline(
        &mut self,
        id: String,
        params: UsageReportStatuslineParams,
    ) -> String {
        let Some((ws_idx, pane_id)) = self.parse_pane_id(&params.pane_id) else {
            return encode_error(
                id,
                "pane_not_found",
                format!("pane {} not found", params.pane_id),
            );
        };
        let Some(terminal_id) = self
            .state
            .workspaces
            .get(ws_idx)
            .and_then(|workspace| workspace.pane_state(pane_id))
            .map(|pane| pane.attached_terminal_id.clone())
        else {
            return encode_error(
                id,
                "pane_not_found",
                format!("pane {} not found", params.pane_id),
            );
        };
        let snapshot = match mercury_usage::StatuslineSnapshot::from_value(
            &params.payload,
            time::OffsetDateTime::now_utc(),
        ) {
            Ok(snapshot) => snapshot,
            Err(err) => return encode_error(id, "invalid_statusline", err.to_string()),
        };
        // The session id ends up in the cost ledger and is matched against
        // hook-reported ids; refuse anything that is not a plain id.
        if !mercury_usage::locate::is_safe_session_id(&snapshot.session_id) {
            return encode_error(
                id,
                "invalid_statusline",
                "statusline session_id is not a valid session id",
            );
        }
        if self.apply_statusline_report(&terminal_id, snapshot) {
            self.render_dirty.request_generic();
            self.render_notify.notify_one();
        }
        encode_success(id, ResponseResult::Ok {})
    }
}

fn usage_snapshot_info(
    summary: Option<&ClientShellUsageSummary>,
    now_ms: i64,
) -> UsageSnapshotInfo {
    let Some(summary) = summary else {
        return UsageSnapshotInfo {
            enabled: false,
            generated_at_unix_ms: now_ms,
            providers: Vec::new(),
            budgets: Vec::new(),
            activity: None,
        };
    };
    UsageSnapshotInfo {
        enabled: true,
        generated_at_unix_ms: now_ms,
        providers: summary
            .providers
            .iter()
            .map(|p| {
                let available = !p.limits.is_empty();
                UsageProviderInfo {
                    provider: p.provider.clone(),
                    status: p.status.clone(),
                    detail: p.detail.clone(),
                    available,
                    unavailable_reason: (!available).then(|| {
                        if p.detail.is_empty() {
                            "provider reports no quota".to_owned()
                        } else {
                            p.detail.clone()
                        }
                    }),
                    observed_at_unix_ms: p.observed_at_unix_ms,
                    age_ms: p
                        .observed_at_unix_ms
                        .map(|at| now_ms.saturating_sub(at).max(0) as u64),
                    plan_type: p.plan_type.clone(),
                    limits: p
                        .limits
                        .iter()
                        .map(|l| UsageLimitInfo {
                            key: l.key.clone(),
                            used_permille: l.used_permille,
                            window_minutes: l.window_minutes,
                            resets_at_unix_ms: l.resets_at_unix_ms,
                        })
                        .collect(),
                    credits: p.credits.as_ref().map(|c| UsageCreditsInfo {
                        has_credits: c.has_credits,
                        unlimited: c.unlimited,
                        balance: c.balance.clone(),
                    }),
                }
            })
            .collect(),
        budgets: summary
            .budgets
            .iter()
            .map(|b| UsageBudgetInfo {
                name: b.name.clone(),
                scope: b.scope.clone(),
                level: match b.level {
                    ClientShellBudgetLevel::Ok => "ok",
                    ClientShellBudgetLevel::Warn => "warn",
                    ClientShellBudgetLevel::Exceeded => "exceeded",
                    ClientShellBudgetLevel::Unavailable | ClientShellBudgetLevel::Unknown => {
                        "unavailable"
                    }
                }
                .into(),
                unit: match b.unit {
                    ClientShellBudgetUnit::Usd => "usd",
                    ClientShellBudgetUnit::Tokens => "tokens",
                    ClientShellBudgetUnit::Percent => "percent",
                    ClientShellBudgetUnit::Unknown => "unknown",
                }
                .into(),
                used_permille: b.used_permille,
                used_scaled: b.used_scaled,
                limit_scaled: b.limit_scaled,
                resets_at_unix_ms: b.resets_at_unix_ms,
                partial: b.partial,
            })
            .collect(),
        activity: summary.activity.as_ref().map(|a| UsageActivityInfo {
            tokens_today: a.tokens_today,
            cache_read_today: a.cache_read_today,
            input_today: a.input_today,
            cost_microusd_today: a.cost_microusd_today,
            daily_tokens: a.daily_tokens.clone(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::schema::{Method, Request, SuccessResponse};
    use crate::protocol::{ClientShellProviderLimit, ClientShellProviderUsage};

    fn app() -> App {
        App::new(
            &crate::config::Config::default(),
            crate::app::AppPolicy::TEST,
            None,
            tokio::sync::mpsc::unbounded_channel().1,
            crate::api::EventHub::default(),
        )
    }

    fn provider(name: &str, observed: Option<i64>, limits: usize) -> ClientShellProviderUsage {
        ClientShellProviderUsage {
            status: if limits > 0 {
                "atualizado"
            } else {
                "indisponível"
            }
            .into(),
            detail: if limits > 0 {
                "ok"
            } else {
                "Plano sem cota reportada"
            }
            .into(),
            observed_at_unix_ms: observed,
            provider: name.into(),
            limits: (0..limits)
                .map(|_| ClientShellProviderLimit {
                    key: "5h".into(),
                    used_permille: 230,
                    window_minutes: Some(300),
                    resets_at_unix_ms: Some(9_000),
                })
                .collect(),
            credits: None,
            plan_type: None,
        }
    }

    #[test]
    fn snapshot_reports_age_and_explains_missing_quota_without_inventing_numbers() {
        let summary = ClientShellUsageSummary {
            activity: None,
            providers: vec![
                provider("claude", Some(4_000), 1),
                provider("codex", None, 0),
            ],
            budgets: Vec::new(),
        };
        let info = usage_snapshot_info(Some(&summary), 10_000);
        assert!(info.enabled);
        let claude = &info.providers[0];
        assert!(claude.available);
        assert_eq!(claude.age_ms, Some(6_000));
        assert_eq!(claude.limits[0].used_permille, 230);
        assert_eq!(claude.unavailable_reason, None);
        let codex = &info.providers[1];
        assert!(!codex.available);
        assert!(codex.limits.is_empty());
        assert_eq!(codex.age_ms, None);
        assert_eq!(
            codex.unavailable_reason.as_deref(),
            Some("Plano sem cota reportada")
        );
    }

    #[test]
    fn snapshot_future_observation_clamps_age_to_zero() {
        let summary = ClientShellUsageSummary {
            activity: None,
            providers: vec![provider("claude", Some(20_000), 1)],
            budgets: Vec::new(),
        };
        let info = usage_snapshot_info(Some(&summary), 10_000);
        assert_eq!(info.providers[0].age_ms, Some(0));
    }

    #[test]
    fn disabled_usage_reports_enabled_false_with_no_providers() {
        let info = usage_snapshot_info(None, 5);
        assert!(!info.enabled);
        assert!(info.providers.is_empty() && info.activity.is_none());
    }

    #[test]
    fn usage_snapshot_method_is_read_only_and_matches_the_tui_summary() {
        let mut app = app();
        let before = app.usage_summary_wire();
        let request: Request =
            serde_json::from_str(r#"{"id":"u1","method":"usage.snapshot","params":{}}"#).unwrap();
        assert!(matches!(request.method, Method::UsageSnapshot(_)));
        let raw = app.handle_api_request(request);
        let response: SuccessResponse = serde_json::from_str(&raw).unwrap();
        let ResponseResult::UsageSnapshot { usage } = response.result else {
            panic!("unexpected result: {raw}");
        };
        let providers: Vec<_> = usage
            .providers
            .iter()
            .map(|p| p.provider.as_str())
            .collect();
        assert_eq!(providers, ["claude", "codex"]);
        // No sample yet: no quota is fabricated and the reason is explained.
        assert!(usage
            .providers
            .iter()
            .all(|p| !p.available && p.limits.is_empty() && p.unavailable_reason.is_some()));
        assert_eq!(
            app.usage_summary_wire(),
            before,
            "snapshot must not mutate state"
        );
    }
}
