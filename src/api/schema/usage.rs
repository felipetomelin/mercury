use serde::{Deserialize, Serialize};

/// `usage.report_statusline`: the Claude Code statusline payload, forwarded
/// verbatim by `mercury statusline` (the bridge installed by
/// `mercury integration install claude`) for the pane it runs in.
///
/// `payload` is the JSON object Claude Code pipes into its `statusLine`
/// command (`session_id`, `transcript_path`, `cwd`, `model`, `workspace`,
/// `cost`, `context_window`, `rate_limits`, ...). It is the exact source for
/// context fill, session cost and, on plans that report them, account
/// windows; fields the server does not understand are ignored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct UsageReportStatuslineParams {
    pub pane_id: String,
    pub payload: serde_json::Value,
}

/// `usage.snapshot` result: read-only view of what the Usage tab shows.
/// Projected from the same in-memory model as the TUI
/// (`App::usage_summary_wire`); nothing here triggers a provider query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct UsageSnapshotInfo {
    /// `false` when `[usage].enabled` is off: no providers are reported.
    pub enabled: bool,
    pub generated_at_unix_ms: i64,
    pub providers: Vec<UsageProviderInfo>,
    pub budgets: Vec<UsageBudgetInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity: Option<UsageActivityInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct UsageProviderInfo {
    pub provider: String,
    /// Source status as shown in the TUI (`atualizado`, `desatualizado`,
    /// `indisponível`, `consultando`).
    pub status: String,
    pub detail: String,
    /// `false` when the provider reports no quota; `limits` is then empty and
    /// `unavailable_reason` explains why instead of inventing a number.
    pub available: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unavailable_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_at_unix_ms: Option<i64>,
    /// Age of the reading at `generated_at_unix_ms`; absent without a reading.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub age_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan_type: Option<String>,
    pub limits: Vec<UsageLimitInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credits: Option<UsageCreditsInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct UsageLimitInfo {
    pub key: String,
    pub used_permille: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_minutes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets_at_unix_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct UsageCreditsInfo {
    pub has_credits: bool,
    pub unlimited: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub balance: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct UsageBudgetInfo {
    pub name: String,
    pub scope: String,
    /// `ok`, `warn`, `exceeded` or `unavailable`.
    pub level: String,
    /// `usd`, `tokens` or `percent`.
    pub unit: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub used_permille: Option<u16>,
    pub used_scaled: u64,
    pub limit_scaled: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets_at_unix_ms: Option<i64>,
    pub partial: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct UsageActivityInfo {
    pub tokens_today: u64,
    pub cache_read_today: u64,
    pub input_today: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_microusd_today: Option<u64>,
    /// Seven UTC days, oldest first. Local logs, not account quota.
    pub daily_tokens: Vec<u64>,
}
