//! Interface language for the TUI and the CLI.
//!
//! English is the default; `[ui] language = "pt-BR"` selects Brazilian
//! Portuguese. User-facing text lives in one static table (`Msg`), keyed by a
//! typed variant, so a missing translation is a compile error. Texts with
//! arguments use positional `{0}`, `{1}` placeholders and are rendered whole by
//! `Msg::fmt`; sentences are never assembled from translated fragments.
//!
//! Not translated on purpose: identifiers, API and JSON keys, stable error
//! codes, command names, debug logs and machine-consumed API error messages.

use std::fmt::Display;

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
pub enum Language {
    #[default]
    #[serde(rename = "en")]
    En,
    #[serde(rename = "pt-BR")]
    PtBr,
}

impl Language {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::PtBr => "pt-BR",
        }
    }
}

/// Language configured in `config.toml`, for CLI commands that run without a
/// loaded UI state. Falls back to English when the config cannot be parsed.
pub fn configured_language() -> Language {
    crate::config::Config::load().config.ui.language
}

macro_rules! messages {
    ($($variant:ident => ($en:expr, $pt:expr),)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Msg {
            $($variant,)*
        }

        impl Msg {
            #[cfg_attr(not(test), allow(dead_code))]
            pub const ALL: &'static [Msg] = &[$(Msg::$variant,)*];

            pub const fn text(self, lang: Language) -> &'static str {
                match self {
                    $(Msg::$variant => match lang {
                        Language::En => $en,
                        Language::PtBr => $pt,
                    },)*
                }
            }
        }
    };
}

impl Msg {
    /// Renders the text replacing `{0}`, `{1}`, ... with `args` in order.
    pub fn fmt(self, lang: Language, args: &[&dyn Display]) -> String {
        let template = self.text(lang);
        let mut out = String::with_capacity(template.len() + 16);
        let mut rest = template;
        while let Some(start) = rest.find('{') {
            out.push_str(&rest[..start]);
            let tail = &rest[start + 1..];
            let parsed = tail.find('}').and_then(|end| {
                tail[..end]
                    .parse::<usize>()
                    .ok()
                    .and_then(|index| args.get(index))
                    .map(|arg| (end, arg))
            });
            match parsed {
                Some((end, arg)) => {
                    out.push_str(&arg.to_string());
                    rest = &tail[end + 1..];
                }
                None => {
                    out.push('{');
                    rest = tail;
                }
            }
        }
        out.push_str(rest);
        out
    }
}

messages! {
    // Attention (`mercury attention`, shared reduction).
    AttentionNeedsYou => ("needs you", "precisa de você"),
    AttentionFinishedUnseen => ("finished, not yet seen", "terminou e ainda não foi visto"),
    AttentionWorking => ("working on its own", "trabalhando sozinho"),

    // Shared fragments.
    NotReported => ("not reported", "não informado"),
    Default => ("default", "padrão"),
    SearchLabel => ("Search: {0}", "Busca: {0}"),
    LoadingParen => ("(loading…)", "(carregando…)"),
    StateActive => ("active", "ativo"),
    StatePaused => ("paused", "pausado"),
    RelativePast => ("{0} ago", "há {0}"),
    RelativeFuture => ("in {0}", "em {0}"),

    // Usage view.
    UsageTitle => ("Usage · connected accounts", "Usage · contas conectadas"),
    UsageHint => (
        "r refresh · ↑↓ agents · Enter open · PgUp/PgDn scroll · q quit",
        "r atualizar · ↑↓ agentes · Enter abrir · PgUp/PgDn rolar · q sair"
    ),
    UsageDataFrom => ("data from {0}", "dados de {0}"),
    UsageNoDataYet => ("no data yet", "sem dados ainda"),
    UsageSectionProvider => ("Provider", "Provedor"),
    UsageSectionBudgets => ("Budgets", "Orçamentos"),
    UsageSectionAgents => ("Agents", "Agentes"),
    UsagePlanUnknown => ("plan not reported", "plano não informado"),
    UsageProviderHeader => (
        "  {0} · current profile · plan {1}",
        "  {0} · perfil atual · plano {1}"
    ),
    UsageNoSample => ("no sample", "sem amostra"),
    UsageCredits => ("  Credits: {0}", "  Créditos: {0}"),
    UsageCreditsUnlimited => ("unlimited", "ilimitados"),
    UsageCreditsAvailable => ("available", "disponíveis"),
    UsageCreditsExhausted => ("exhausted", "esgotados"),
    UsageNoWindows => (
        "  Plan reported no limit windows in this query",
        "  Plano não informou janelas de limite nesta consulta"
    ),
    UsageAwaitingLimits => (
        "  Waiting for account limits · r refresh",
        "  Aguardando limites da conta · r atualizar"
    ),
    UsageRemainingUsed => ("{0}% left · {1}% used", "{0}% restante · {1}% utilizado"),
    UsageUsedPercent => ("{0}% used", "{0}% utilizado"),
    UsageAccountQuota => ("account quota", "cota da conta"),
    UsageResets => ("  {0} · resets {1}", "  {0} · renova {1}"),
    UsageQuerying => ("  Querying connected accounts…", "  Consultando contas conectadas…"),
    UsageNoBudgets => ("  no budgets configured yet", "  nenhum orçamento configurado ainda"),
    UsageBudgetNa => (
        "  n/a (window not reported by the source)",
        "  n/a (janela não reportada pela fonte)"
    ),
    UsageBudgetReset => ("  reset {0}", "  reset {0}"),
    UsageBudgetForecast => ("  runs out {0}", "  estoura {0}"),
    UsageBudgetPartial => (" · partial", " · parcial"),
    UsageNoAgents => ("  no agents reporting usage", "  nenhum agente com usage reportado"),
    UsageLocalHistory => ("─ Local history · Today (UTC)", "─ Histórico local · Hoje (UTC)"),
    UsageTokensCache => (
        "  {0} tokens · {1}% of input cached",
        "  {0} tokens · {1}% da entrada em cache"
    ),
    UsageCostReported => (
        "≥ ${0} reported · partial coverage",
        "≥ ${0} informado · cobertura parcial"
    ),
    UsageCostUnknown => ("Cost not reported by the sources", "Custo não informado pelas fontes"),
    UsageLogsNote => (
        "  Local logs may include earlier logins; they are not the account quota.",
        "  Logs locais podem incluir logins anteriores; não são a cota da conta."
    ),
    UsageLastActivity => ("  {0}: last activity {1}", "  {0}: última atividade {1}"),
    UsageTrend => (
        "  7-day UTC trend: {0} · last day = today",
        "  Tendência 7 dias UTC: {0} · último dia = hoje"
    ),
    // Provider status and detail texts produced by the server in pt-BR.
    UsageStatusUpdated => ("updated", "atualizado"),
    UsageStatusStale => ("stale", "desatualizado"),
    UsageStatusUnavailable => ("unavailable", "indisponível"),
    UsageStatusQuerying => ("querying", "consultando"),
    UsageDetailNoLogin => (
        "Not logged in · connect the account in the CLI",
        "Sem login · conecte a conta no CLI"
    ),
    UsageDetailCliMissing => (
        "CLI missing · check the installation",
        "CLI ausente · confira a instalação"
    ),
    UsageDetailIncompatible => (
        "Incompatible version · update the CLI",
        "Versão incompatível · atualize o CLI"
    ),
    UsageDetailAccountChanged => (
        "Account changed · query again",
        "Conta alterada · consulte novamente"
    ),
    UsageDetailSourceStale => (
        "Source out of date · try querying again",
        "Fonte desatualizada · tente consultar novamente"
    ),
    UsageDetailTimedOut => (
        "Query timed out · try refreshing",
        "Consulta expirou · tente atualizar"
    ),
    UsageDetailFailed => (
        "Query failed · try refreshing",
        "Falha na consulta · tente atualizar"
    ),
    UsageDetailSessionSource => (
        "Session source · account not confirmed yet",
        "Fonte de sessão · conta ainda não confirmada"
    ),
    UsageDetailWaiting => ("Waiting for account query", "Aguardando consulta da conta"),
    UsageDetailRefreshingSuffix => (" · refreshing…", " · atualizando…"),

    // Knowledge view.
    KnowledgeTitle => ("Knowledge · local memory", "Knowledge · memória local"),
    KnowledgeHint => (
        "/ search  Enter source  ↑↓ select  r status  q quit",
        "/ buscar  Enter fonte  ↑↓ selecionar  r status  q sair"
    ),
    KnowledgeSource => (
        "Source: {0} · {1} · revision {2}",
        "Fonte: {0} · {1} · revisão {2}"
    ),
    KnowledgeNoSources => (
        "No sources found · add notes to the vault and index again",
        "Nenhuma fonte encontrada · adicione notas ao vault e indexe novamente"
    ),
    KnowledgeDisabled => (
        "Memory disabled · configure [knowledge] to get started",
        "Memória desativada · configure [knowledge] para começar"
    ),
    KnowledgeActive => ("Local memory active", "Memória local ativa"),
    KnowledgeSessions => (
        "Registered sessions: {0} · blocked: {1}",
        "Sessões registradas: {0} · bloqueadas: {1}"
    ),
    KnowledgeAutoPaused => ("paused", "pausada"),
    KnowledgeAutoMonitorDown => (
        "monitor unavailable · see knowledge doctor",
        "monitor indisponível · consulte knowledge doctor"
    ),
    KnowledgeAutoLocalOnly => (
        "local indexing · models waiting for configuration",
        "indexação local · modelos aguardam configuração"
    ),
    KnowledgeAutoError => (
        "attention: see the diagnostics below",
        "atenção: consulte o diagnóstico abaixo"
    ),
    KnowledgeAutoWatching => (
        "active · watching notes and registered checkpoints",
        "ativa · observando notas e checkpoints registrados"
    ),
    KnowledgeAutoStarting => ("starting or processing", "iniciando ou processando"),
    KnowledgeAutomation => ("Automation: {0}", "Automação: {0}"),
    KnowledgeCaptures => (
        "Captures: {0} done · {1} pending · {2} failed",
        "Capturas: {0} concluídas · {1} pendentes · {2} falhas"
    ),
    KnowledgeGraphWaiting => (
        "GraphRAG waiting for recovery: {0}",
        "GraphRAG aguardando recuperação: {0}"
    ),
    KnowledgeNotes => ("Notes", "Notas"),
    KnowledgeChunks => ("Chunks", "Trechos"),
    KnowledgeRelations => ("Explicit relations", "Relações explícitas"),
    KnowledgeEntities => ("Entities", "Entidades"),
    KnowledgeInferred => ("Inferred relations", "Relações inferidas"),
    KnowledgeSummaries => ("Summaries", "Resumos"),
    KnowledgeEmptyVault => (
        "Empty vault · add notes or finish a session to capture learnings",
        "Vault vazio · adicione notas ou conclua uma sessão para capturar aprendizados"
    ),
    KnowledgeQuerying => ("Querying memory…", "Consultando memória…"),
    KnowledgeIdle => (
        "r query status · / search local sources",
        "r consulta status · / busca nas fontes locais"
    ),

    // Crons view.
    CronsDeleteTitle => ("Delete schedule: {0}", "Excluir agendamento: {0}"),
    CronsDeleteInfoRemoves => (
        "Removes future runs and keeps history/logs.",
        "Remove execuções futuras e preserva histórico/logs."
    ),
    CronsDeleteInfoRunning => ("A run already started continues.", "Execução já iniciada continua."),
    CronsDeleteConfirm => ("y confirm delete · Esc cancel", "y confirmar exclusão · Esc cancelar"),
    CronsTitleJobs => ("Crons · jobs", "Crons · jobs"),
    CronsHintJobs => (
        "a create  Enter detail  n run  p pause  e edit  d delete  r refresh",
        "a criar  Enter detalhe  n executar  p pausar  e editar  d excluir  r atualizar"
    ),
    CronsTitleRuns => ("Crons · detail and history", "Crons · detalhe e histórico"),
    CronsHintRuns => (
        "Enter log  e edit  d delete  p pause  r refresh  Esc back",
        "Enter log  e editar  d excluir  p pausar  r atualizar  Esc voltar"
    ),
    CronsTitleLog => ("Crons · log", "Crons · log"),
    CronsHintLog => ("↑↓ scroll  Esc detail  q quit", "↑↓ rolar  Esc detalhe  q sair"),
    CronsButtonResume => ("[p Resume]", "[p Retomar]"),
    CronsButtonPause => ("[p Pause]", "[p Pausar]"),
    CronsButtonCreate => ("[a Create]", "[a Criar]"),
    CronsButtonEdit => ("[e Edit]", "[e Editar]"),
    CronsButtonDelete => ("[d Delete]", "[d Excluir]"),
    CronsButtonRun => ("[n Run]", "[n Executar]"),
    CronsButtonRefresh => ("[r Refresh]", "[r Atualizar]"),
    CronsJobRow => (
        "{0}  {1}  [{2}]  next {3}  last {4}",
        "{0}  {1}  [{2}]  próximo {3}  último {4}"
    ),
    CronsDetailSchedule => ("Schedule: {0}  Next: {1}", "Agenda: {0}  Próximo: {1}"),
    CronsDetailState => ("State: {0}  Last: {1}", "Estado: {0}  Último: {1}"),
    CronsDetailTarget => ("Target: {0}", "Alvo: {0}"),
    CronsDetailTimeout => ("Timeout: {0}  Timezone: {1}", "Timeout: {0}  Fuso: {1}"),
    CronsDetailLoading => ("Loading definition…", "Carregando definição…"),
    CronsHistoryHeader => ("History (up to 50 runs):", "Histórico (até 50 execuções):"),
    CronsRunRow => (
        "{0}  {1}  {2}  start {3}  end {4}  error {5}  {6}",
        "{0}  {1}  {2}  início {3}  fim {4}  erro {5}  {6}"
    ),
    CronsHistoryLoading => ("Loading history…", "Carregando histórico…"),
    CronsNoRuns => ("No runs", "Nenhuma execução"),
    CronsLoading => ("Loading…", "Carregando…"),
    CronsNoJobs => ("No scheduled jobs", "Nenhum job agendado"),
    CronsEmptyLog => ("Empty log", "Log vazio"),
    CronsTargetHeadless => (
        "{0} headless  model {1}  effort {2}",
        "{0} headless  modelo {1}  effort {2}"
    ),
    CronsListFailed => (
        "Crons · could not query the list on the active endpoint",
        "Crons · não foi possível consultar a listagem no endpoint ativo"
    ),
    CronsDetailFailed => (
        "Crons · could not load the full detail",
        "Crons · não foi possível carregar o detalhe completo"
    ),
    CronsSavedConfirmed => (
        "Crons · saved and confirmed in the list",
        "Crons · salvo e confirmado na listagem"
    ),
    CronsConfirmedMissing => (
        "Crons · server confirmed {0}, but the list did not return it; check the active instance",
        "Crons · servidor confirmou {0}, mas a listagem não o retornou; verifique a instância ativa"
    ),
    CronsHistoryError => ("Crons · history: {0}", "Crons · histórico: {0}"),
    CronsDetailError => ("Crons · detail: {0}", "Crons · detalhe: {0}"),
    CronsGenericError => ("Crons · {0}", "Crons · {0}"),
    CronsServerConfirmed => (
        "Crons · server confirmed; checking the list…",
        "Crons · servidor confirmou; verificando listagem…"
    ),
    CronsNotSaved => ("Crons · not saved: {0}", "Crons · não salvo: {0}"),
    CronsDeleted => (
        "Schedule deleted; history kept",
        "Agendamento excluído; histórico preservado"
    ),
    CronsDeleteUnconfirmed => (
        "Deletion not confirmed by the server",
        "Exclusão não confirmada pelo servidor"
    ),
    CronsEditorFailed => (
        "Could not open the editor: {0}",
        "Não foi possível abrir o editor: {0}"
    ),

    // Cron form.
    CronPresetWeekdays => ("Weekdays", "Dias úteis"),
    CronPresetDaily => ("Daily", "Diariamente"),
    CronPresetWeekly => ("Weekly", "Semanalmente"),
    CronPresetMonthly => ("Monthly", "Mensalmente"),
    CronPresetInterval => ("Every interval", "A cada intervalo"),
    CronPresetIn => ("In… (once)", "Daqui a… (uma vez)"),
    CronPresetDateTime => ("Date and time (once)", "Data e hora (uma vez)"),
    CronPresetAdvanced => ("Advanced · expression", "Avançado · expressão"),
    CronTargetClaude => ("Claude · background", "Claude · segundo plano"),
    CronTargetCodex => ("Codex · background", "Codex · segundo plano"),
    CronTargetPane => ("Existing pane", "Painel existente"),
    CronTargetProgram => ("Local program", "Programa local"),
    CronLabelName => ("Name", "Nome"),
    CronLabelPreset => ("Schedule · ← → select", "Agenda · ← → selecionar"),
    CronLabelNumber => ("Amount", "Quantidade"),
    CronLabelUnit => ("Unit · ← →", "Unidade · ← →"),
    CronLabelDate => ("Date · YYYY-MM-DD", "Data · AAAA-MM-DD"),
    CronLabelTime => ("Time · HH:MM", "Horário · HH:MM"),
    CronLabelDays => ("Days · ← → move, Space toggle", "Dias · ← → mover, Espaço marcar"),
    CronLabelMonthDay => ("Day of month · 1 to 31", "Dia do mês · 1 a 31"),
    CronLabelRaw => (
        "Advanced expression · cron, every or RFC3339",
        "Expressão avançada · cron, every ou RFC3339"
    ),
    CronLabelOffset => (
        "Fixed UTC offset · +HH:MM/-HH:MM (no daylight saving)",
        "Fuso UTC fixo · +HH:MM/-HH:MM (sem ajuste de verão)"
    ),
    CronLabelKind => ("Run with · ← → select", "Executar com · ← → selecionar"),
    CronLabelAddressPane => ("Pane · ← → select", "Painel · ← → selecionar"),
    CronLabelAddressProgram => ("Program · absolute path", "Programa · caminho absoluto"),
    CronLabelArgs => (
        "Arguments · one per line; Alt+Enter new line",
        "Argumentos · um por linha; Alt+Enter nova linha"
    ),
    CronLabelPrompt => (
        "Instruction · Alt+Enter new line; long text scrolls",
        "Instrução · Alt+Enter nova linha; texto longo é rolável"
    ),
    CronLabelDirectoryMode => ("Directory · ← → select", "Diretório · ← → selecionar"),
    CronLabelDirectory => ("Absolute path", "Caminho absoluto"),
    CronLabelTimeout => (
        "Timeout in seconds · empty uses default",
        "Timeout em segundos · vazio usa padrão"
    ),
    CronLabelEnabled => ("Initial state · ← → change", "Estado inicial · ← → alterar"),
    CronLabelSave => ("Save schedule", "Salvar agendamento"),
    CronLabelReview => ("Review schedule", "Revisar agendamento"),
    CronLabelBack => ("Back to form", "Voltar ao formulário"),
    CronLabelCancel => ("Cancel", "Cancelar"),
    CronUnitMinutes => ("minutes", "minutos"),
    CronUnitHours => ("hours", "horas"),
    CronDirCurrentWorkspace => ("Current workspace · {0}", "Workspace atual · {0}"),
    CronDirCustom => ("Custom path", "Caminho personalizado"),
    CronEnabledOn => ("Active", "Ativo"),
    CronEnabledOff => ("Paused", "Pausado"),
    CronSelectPane => ("← → select a pane", "← → selecione um painel"),
    CronQueryingOffset => ("Querying server timezone…", "Consultando fuso do servidor…"),
    CronDaySun => ("Sun", "Dom"),
    CronDayMon => ("Mon", "Seg"),
    CronDayTue => ("Tue", "Ter"),
    CronDayWed => ("Wed", "Qua"),
    CronDayThu => ("Thu", "Qui"),
    CronDayFri => ("Fri", "Sex"),
    CronDaySat => ("Sat", "Sáb"),
    CronDayFullSun => ("Sunday", "Domingo"),
    CronDayFullMon => ("Monday", "Segunda"),
    CronDayFullTue => ("Tuesday", "Terça"),
    CronDayFullWed => ("Wednesday", "Quarta"),
    CronDayFullThu => ("Thursday", "Quinta"),
    CronDayFullFri => ("Friday", "Sexta"),
    CronDayFullSat => ("Saturday", "Sábado"),
    CronTitleReview => ("Crons · review before saving", "Crons · revisar antes de salvar"),
    CronTitleEdit => ("Crons · edit schedule", "Crons · editar agendamento"),
    CronTitleNew => ("Crons · new schedule", "Crons · novo agendamento"),
    CronKeysHint => (
        "Tab/↑↓ field · ← → option · Enter next · Esc back/cancel",
        "Tab/↑↓ campo · ← → opção · Enter avançar · Esc voltar/cancelar"
    ),
    CronNext => ("Next: {0}", "Próxima: {0}"),
    CronNoNextOccurrence => ("Schedule has no next occurrence", "Agenda sem próxima ocorrência"),
    CronPreviewQuerying => (
        "Preview: querying server schedule and timezone…",
        "Prévia: consultando agenda e fuso do servidor…"
    ),
    CronReviewName => ("Name: {0} · {1}", "Nome: {0} · {1}"),
    CronReviewSchedule => ("Schedule: {0} · UTC {1}", "Agenda: {0} · UTC {1}"),
    CronReviewTarget => ("Target: {0}", "Destino: {0}"),
    CronReviewDirectory => ("Directory: {0}", "Diretório: {0}"),
    CronReviewServerDefault => ("server default", "padrão do servidor"),
    CronReviewTimeout => ("Timeout: {0}", "Timeout: {0}"),
    CronReviewProgram => (
        "Program: {0} · arguments {1}",
        "Programa: {0} · argumentos {1}"
    ),
    CronReviewPrompt => ("Instruction: {0}", "Instrução: {0}"),
    CronKindNoteBackground => (
        "  New background run using your connected account.",
        "  Nova execução em segundo plano pela sua conta conectada."
    ),
    CronKindNotePane => (
        "  Sends the instruction to the chosen pane; does not open a new agent.",
        "  Envia a instrução ao painel escolhido; não abre novo agente."
    ),
    CronKindNoteScript => (
        "  Runs the file with separate arguments; does not use a shell.",
        "  Executa o arquivo com argumentos separados; não usa shell."
    ),
    CronErrorLine => ("Error: {0}", "Erro: {0}"),
    CronNextRunsHeader => (
        "Next runs · server time and offset:",
        "Próximas execuções · horário e offset do servidor:"
    ),
    CronPressTab => (
        "  Press Tab/Enter to fetch the updated preview",
        "  Pressione Tab/Enter para consultar a prévia atualizada"
    ),
    CronMonthsSkipped => (
        "  Months without the chosen day are skipped.",
        "  Meses sem o dia escolhido são pulados."
    ),
    CronSaving => (
        "Saving… do not close this form",
        "Salvando… não feche este formulário"
    ),
    CronFooterHint => (
        "Ctrl+S review/save · Esc back/cancel · Alt+Enter new line in the instruction",
        "Ctrl+S revisar/salvar · Esc voltar/cancelar · Alt+Enter nova linha na instrução"
    ),
    CronButtonSave => ("[Ctrl+S Save]", "[Ctrl+S Salvar]"),
    CronButtonReview => ("[Ctrl+S Review]", "[Ctrl+S Revisar]"),
    CronButtonBack => ("[Esc Back]", "[Esc Voltar]"),
    CronButtonCancel => ("[Esc Cancel]", "[Esc Cancelar]"),
    CronErrValueRange => ("Value must be between {0} and {1}", "Valor deve estar entre {0} e {1}"),
    CronErrTimeFormat => ("Time must be HH:MM", "Horário deve ser HH:MM"),
    CronErrHour => ("Invalid hour", "Hora inválida"),
    CronErrMinute => ("Invalid minute", "Minuto inválido"),
    CronErrNoDays => ("Select at least one day", "Selecione ao menos um dia"),
    CronErrWaitOffset => (
        "Wait for the server timezone query",
        "Aguarde a consulta do fuso do servidor"
    ),
    CronErrName => ("Name must be 1 to 120 bytes", "Nome deve ter 1–120 bytes"),
    CronErrWaitOrOffset => (
        "Wait for the timezone query or enter +HH:MM/-HH:MM",
        "Aguarde a consulta do fuso ou informe +HH:MM/-HH:MM"
    ),
    CronErrPrompt => ("Write the task instruction", "Escreva a instrução da tarefa"),
    CronErrPane => ("Select an existing pane", "Selecione um painel existente"),
    CronErrProgram => (
        "Program must be an absolute path",
        "Programa deve ter caminho absoluto"
    ),
    CronErrDirectory => ("Directory must be absolute", "Diretório deve ser absoluto"),
    CronErrTimeout => (
        "Timeout must be a positive number of seconds",
        "Timeout deve ser número positivo em segundos"
    ),
    CronErrSchedule => ("Schedule: {0}", "Agenda: {0}"),
    CronErrPreviewUnsupported => (
        "Server does not support preview; update Mercury",
        "Servidor sem suporte à prévia; atualize o Mercury"
    ),
    CronErrWaitPreview => (
        "Wait for a valid preview before saving",
        "Aguarde a prévia válida antes de salvar"
    ),
    CronErrEndpoint => ("Endpoint unavailable", "Endpoint indisponível"),

    // History view and `mercury history`.
    HistoryTitle => (
        "History · Claude + Codex conversations",
        "History · conversas Claude + Codex"
    ),
    HistoryAll => ("all", "todos"),
    HistoryAllDates => ("all", "todas"),
    HistoryHint => (
        "/ search  Enter reopen  p agent:{0}  d date:{1}  w project:{2}  r refresh  q quit",
        "/ buscar  Enter reabrir  p agente:{0}  d data:{1}  w projeto:{2}  r atualizar  q sair"
    ),
    HistorySearching => ("Searching conversations…", "Buscando conversas…"),
    HistoryNone => ("No conversations found", "Nenhuma conversa encontrada"),
    HistoryUntitled => ("Untitled conversation", "Conversa sem título"),
    HistoryReopened => ("Session reopened in pane {0}", "Sessão reaberta no pane {0}"),
    HistoryResolveUnavailable => (
        "History · original session or project unavailable",
        "History · sessão ou projeto original indisponível"
    ),
    HistorySessionChanged => (
        "History · session changed during the query",
        "History · sessão mudou durante a consulta"
    ),
    HistoryInvalidSession => (
        "History · invalid session after creating pane",
        "History · sessão inválida após criar pane"
    ),
    HistoryResumeUnavailable => (
        "History · native resume unavailable; pane kept",
        "History · resume nativo indisponível; pane preservado"
    ),
    HistoryAgentNotStarted => (
        "History · agent did not start; pane kept for inspection",
        "History · agente não iniciou; pane preservado para inspeção"
    ),

    // Learn view and `mercury learn`.
    LearnTitlePaused => ("Learn · paused", "Learn · pausado"),
    LearnTitleAwaitingAuth => (
        "Learn · models awaiting authorization",
        "Learn · modelos aguardam autorização"
    ),
    LearnTitleReviewerDown => ("Learn · reviewer unavailable", "Learn · revisor indisponível"),
    LearnTitleActive => ("Learn · changes and proposals", "Learn · alterações e propostas"),
    LearnHintProposal => ("Proposal · local review: mercury learn review ID  Esc back", "Proposta · revisão local: mercury learn review ID  Esc voltar"),
    LearnCompactProposal => ("mercury learn review ID · Esc back", "mercury learn review ID · Esc voltar"),
    LearnPendingProposal => ("Not applied · human diff approval pending (ADR 0008)", "Não aplicada · aprovação humana do diff pendente (ADR 0008)"),
    LearnUnavailable => (
        "Learn unavailable · check/restart the server",
        "Learn indisponível · verifique/reinicie servidor"
    ),
    LearnStatusFull => (
        "applied {0}  conflicts {1}  failures {2}  reverted {3}  triggers {4}",
        "aplicadas {0}  conflitos {1}  falhas {2}  revertidas {3}  gatilhos {4}"
    ),
    LearnStatusShort => (
        "applied {0}  conflicts {1}  failures {2}  undo {3}",
        "aplicadas {0}  conflitos {1}  falhas {2}  undo {3}"
    ),
    LearnLedgerEmpty => ("empty ledger", "ledger vazio"),
    LearnStatusLoading => ("loading status…", "status carregando…"),
    LearnHintList => (
        "↑↓ select  Enter detail  t triggers  m metrics  r refresh  q quit",
        "↑↓ selecionar  Enter detalhe  t gatilhos  m métricas  r atualizar  q sair"
    ),
    LearnHintDetail => (
        "u twice to revert  r refresh  Esc back  q quit",
        "u duas vezes para reverter  r atualizar  Esc voltar  q sair"
    ),
    LearnHintTriggers => (
        "↑↓ triggers  t/Esc changes  r refresh  q quit",
        "↑↓ gatilhos  t/Esc alterações  r atualizar  q sair"
    ),
    LearnHintMetrics => (
        "↑↓ samples  m/Esc changes  r refresh  q quit",
        "↑↓ amostras  m/Esc alterações  r atualizar  q sair"
    ),
    LearnCompactList => (
        "Enter detail  t triggers  m metrics  q quit",
        "Enter detalhe  t gatilhos  m métricas  q sair"
    ),
    LearnCompactDetail => ("u twice to revert  Esc back", "u duas vezes para reverter  Esc voltar"),
    LearnCompactTriggers => ("↑↓ triggers  Esc changes  q quit", "↑↓ gatilhos  Esc alterações  q sair"),
    LearnCompactMetrics => ("↑↓ samples  Esc changes  q quit", "↑↓ amostras  Esc alterações  q sair"),
    LearnMetricsComparison => (
        "Descriptive before/after · {0}→{1} runs · average tokens {2}→{3}",
        "Antes/depois descritivo · {0}→{1} runs · tokens médios {2}→{3}"
    ),
    LearnMetricsShort => (
        "Metrics · not enough data to compare",
        "Métricas · dados insuficientes para comparar"
    ),
    LearnMetricsLong => (
        "Observed samples · not enough data to compare before/after",
        "Amostras observadas · dados insuficientes para comparar antes/depois"
    ),
    LearnNoSamples => ("No samples observed", "Nenhuma amostra observada"),
    LearnIncreaseHeight => (
        "Increase the height to see the samples",
        "Aumente a altura para ver as amostras"
    ),
    LearnInvalidDate => ("invalid date", "data inválida"),
    LearnOutcomeFailed => ("failed", "falha"),
    LearnOutcomeUnknown => ("unknown", "desconhecido"),
    LearnLoadingChanges => ("Loading changes…", "Carregando alterações…"),
    LearnNoChanges => ("No Learn changes found", "Nenhuma alteração Learn encontrada"),
    LearnNoChangesDate => (
        "No Learn changes found for this date",
        "Nenhuma alteração Learn encontrada nesta data"
    ),
    LearnUndoInterrupted => (
        "Undo interrupted; {0} item(s) not attempted. Check the ledger before trying again",
        "Undo interrompido; {0} item(ns) não tentados. Confira o ledger antes de tentar novamente"
    ),
    LearnDetailTarget => ("Target: {0}", "Alvo: {0}"),
    LearnDetailState => ("State: {0}", "Estado: {0}"),
    LearnDetailCreated => ("Created at (ms UTC): {0}", "Criada em (ms UTC): {0}"),
    LearnConfirmUndo => (
        "Confirm undo: press u again; Esc cancels",
        "Confirmar undo: pressione u novamente; Esc cancela"
    ),
    LearnHashBefore => ("Hash before: {0}", "Hash anterior: {0}"),
    LearnHashAfter => ("Hash after: {0}", "Hash posterior: {0}"),
    LearnReasonRedacted => ("Reason: [redacted]", "Motivo: [redigido]"),
    LearnBackup => ("Private backup: {0}", "Backup privado: {0}"),
    LearnBackupVerified => ("verified", "verificado"),
    LearnBackupUnavailable => ("unavailable", "indisponível"),
    LearnDiffSummary => (
        "Diff: -{0} +{1} lines; prefix {2} / suffix {3} unchanged",
        "Diff: -{0} +{1} linhas; prefixo {2} / sufixo {3} iguais"
    ),
    LearnDiffRedacted => ("Diff content: [redacted]", "Conteúdo do diff: [redigido]"),
    LearnDiffUnavailable => (
        "Diff unavailable: later snapshot missing",
        "Diff indisponível: snapshot posterior ausente"
    ),
    LearnDiffLoading => ("Diff: loading…", "Diff: carregando…"),
    LearnTriggersLoading => ("Loading triggers…", "Carregando gatilhos…"),
    LearnNoTriggers => ("No recent Learn triggers", "Nenhum gatilho Learn recente"),
    LearnPending => ("pending", "pendente"),
    LearnCannotUndo => (
        "Learn · change cannot be reverted in this state",
        "Learn · alteração não pode ser revertida neste estado"
    ),

    // Voice dictation review.
    VoiceUnavailablePlatform => (
        "Dictation unavailable on this platform",
        "Ditado indisponível nesta plataforma"
    ),
    VoiceDisabled => (
        "Dictation off: set enabled = true in [voice]",
        "Ditado desligado: defina enabled = true em [voice]"
    ),
    VoiceRemote => (
        "Dictation unavailable on a remote endpoint",
        "Ditado indisponível em endpoint remoto"
    ),
    VoiceNoTerminal => (
        "Dictation unavailable: no local terminal identified",
        "Ditado indisponível: sem terminal local identificado"
    ),
    VoiceBusy => (
        "Dictation unavailable right now: close the open panel or finish another terminal's draft",
        "Ditado indisponível agora: feche o painel aberto ou conclua o rascunho de outro terminal"
    ),
    VoiceNoCapture => ("No audio capture", "Sem captura de áudio"),
    VoiceNothingRecognized => ("Nothing was recognized", "Nada foi reconhecido"),
    VoiceDiscardedControl => (
        "Transcription discarded: contains control characters",
        "Transcrição descartada: contém caracteres de controle"
    ),
    VoiceTranscriptionFailed => ("Transcription failed: {0}", "Falha na transcrição: {0}"),
    VoicePhaseRecording => (
        "● Recording (microphone on). {0} stops, Esc cancels",
        "● Gravando (microfone ativo). {0} para, Esc cancela"
    ),
    VoicePhaseTranscribing => ("Transcribing. Esc cancels", "Transcrevendo. Esc cancela"),
    VoicePhaseReview => (
        "Review. Enter adds a line, {0} records again, Esc closes",
        "Revisão. Enter acrescenta linha, {0} grava de novo, Esc fecha"
    ),
    VoicePhaseRecovered => (
        "Recovered (target unavailable). Esc closes",
        "Recuperado (destino indisponível). Esc fecha"
    ),
    VoiceDraftTitle => ("Voice draft: {0}", "Rascunho de voz: {0}"),
    VoiceCopyHint => ("F6: Copy draft · ", "F6: Copiar rascunho · "),
    VoiceTargetLine => ("{0}{1}/{2} (not sent)", "{0}{1}/{2} (não enviado)"),

    // Context and budget alerts.
    ContextAlert => (
        "context {0}{1}%: consider /compact",
        "contexto {0}{1}% — considere /compact"
    ),
    BudgetReached => ("budget {0}: reached {1}%", "orçamento {0}: atingiu {1}%"),
    BudgetExceeded => ("budget {0}: exceeded {1}%", "orçamento {0}: estourou {1}%"),
}

#[cfg(test)]
mod tests {
    use super::*;

    const LANGS: [Language; 2] = [Language::En, Language::PtBr];

    fn placeholders(text: &str) -> Vec<String> {
        let mut found = Vec::new();
        let mut rest = text;
        while let Some(start) = rest.find('{') {
            let tail = &rest[start + 1..];
            let Some(end) = tail.find('}') else { break };
            found.push(tail[..end].to_owned());
            rest = &tail[end + 1..];
        }
        found.sort();
        found
    }

    #[test]
    fn every_message_exists_and_is_not_empty_in_both_languages() {
        assert!(!Msg::ALL.is_empty());
        for msg in Msg::ALL {
            for lang in LANGS {
                assert!(
                    !msg.text(lang).trim().is_empty(),
                    "{msg:?} is empty in {lang:?}"
                );
            }
        }
    }

    #[test]
    fn placeholders_match_between_languages_and_are_positional() {
        for msg in Msg::ALL {
            let en = placeholders(msg.text(Language::En));
            let pt = placeholders(msg.text(Language::PtBr));
            assert_eq!(en, pt, "{msg:?} placeholders differ");
            for (index, name) in en.iter().enumerate() {
                assert!(
                    name.parse::<usize>().is_ok(),
                    "{msg:?} has non positional placeholder {name:?}"
                );
                assert!(
                    en.contains(&index.to_string()),
                    "{msg:?} placeholders are not 0..n"
                );
            }
        }
    }

    #[test]
    fn new_texts_have_no_dashes_or_emoji() {
        for msg in Msg::ALL {
            let en = msg.text(Language::En);
            assert!(!en.contains('\u{2014}'), "{msg:?} has an em dash");
            assert!(!en.contains('\u{2013}'), "{msg:?} has an en dash");
        }
    }

    #[test]
    fn fmt_replaces_positional_arguments_in_any_order() {
        assert_eq!(
            Msg::UsageRemainingUsed.fmt(Language::En, &[&70, &30]),
            "70% left · 30% used"
        );
        assert_eq!(
            Msg::UsageRemainingUsed.fmt(Language::PtBr, &[&70, &30]),
            "70% restante · 30% utilizado"
        );
        assert_eq!(
            Msg::CronsDetailSchedule.fmt(Language::En, &[&"daily", &"tomorrow"]),
            "Schedule: daily  Next: tomorrow"
        );
    }

    #[test]
    fn fmt_keeps_unknown_braces_literal() {
        assert_eq!(
            Msg::CronsGenericError.fmt(Language::En, &[&"{x} {9}"]),
            "Crons · {x} {9}"
        );
    }

    #[test]
    fn portuguese_table_keeps_the_legacy_texts() {
        assert_eq!(
            Msg::AttentionNeedsYou.text(Language::PtBr),
            "precisa de você"
        );
        assert_eq!(
            Msg::AttentionFinishedUnseen.text(Language::PtBr),
            "terminou e ainda não foi visto"
        );
        assert_eq!(
            Msg::AttentionWorking.text(Language::PtBr),
            "trabalhando sozinho"
        );
        assert_eq!(
            Msg::KnowledgeTitle.text(Language::PtBr),
            "Knowledge · memória local"
        );
    }

    #[test]
    fn language_defaults_to_english_and_names_round_trip() {
        assert_eq!(Language::default(), Language::En);
        assert_eq!(Language::En.as_str(), "en");
        assert_eq!(Language::PtBr.as_str(), "pt-BR");
    }
}
