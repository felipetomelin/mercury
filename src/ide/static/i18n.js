// Internacionalização da IDE web: sem DOM obrigatório, testável com `node --test`.
// Idioma padrão: inglês. Só o código do idioma é salvo (nunca texto de usuário).

export const LANGS = ["en", "pt-BR"];
export const DEFAULT_LANG = "en";
export const STORAGE_KEY = "mercury-lang";

export const TABLES = {
  en: {
    "skip": "Skip to the composer",
    "conn.title": "No connection to the local server.",
    "conn.note": "The data below may be stale. Your draft stays in this page's memory.",
    "conn.retrying": "Trying to connect…",
    "common.retry": "Try again",
    "list.aria": "Sessions, by urgency",
    "theme.aria": "Toggle light or dark theme",
    "theme.label": "Theme:",
    "theme.dark": "dark",
    "theme.light": "light",
    "lang.label": "Language",
    "chat.aria": "Selected session",
    "feed.aria": "Recent agent output",
    "dest.to": "To",
    "dest.none": "no session",
    "msg.label": "Message to the selected session",
    "msg.placeholder": "Write your message. Paste a path or drag files here.",
    "btn.attach": "Attach",
    "btn.dictate": "Dictate",
    "btn.copy": "Copy draft",
    "btn.enqueue": "Add to queue",
    "btn.send": "Send",
    "voice.unavailable": "Dictation is not available in the IDE: dictation is available in the TUI (prefix+shift+v) in this version.",
    "voice.note": "Dictation is not available in the IDE: dictation is available in the TUI (prefix+shift+v) in this version. Copy draft takes the text wherever you like.",
    "hint.newline": "inserts a new line",
    "hint.or": "or",
    "hint.sends": "sends",
    "hint.attach": "Attachment: image up to 16 MiB, up to 20 per message",
    "detail.aria": "Agent details",
    "tab.info": "Agent",
    "tab.queue": "Queue",
    "tab.path": "Pasted path",
    "mnav.aria": "Sections",
    "mnav.sessions": "Sessions",
    "mnav.chat": "Conversation",
    "mnav.detail": "Details",
    "urgency.needs_you.label": "needs you",
    "urgency.needs_you.group": "Needs you",
    "urgency.finished_unseen.label": "finished, not seen",
    "urgency.finished_unseen.group": "Finished, not seen",
    "urgency.working.label": "working on its own",
    "urgency.working.group": "Working",
    "urgency.idle.label": "nothing pending",
    "urgency.idle.group": "Nothing pending",
    "agent.fallback": "agent",
    "list.noAccess": "No access",
    "list.noAccessBody": "Validate the token to see the sessions.",
    "list.loading": "Loading sessions…",
    "list.none": "No agent running",
    "list.noneBody1": "Open an agent in the Mercury terminal. It shows up here, with whoever needs you first.",
    "list.noneBody2": "The panel only shows sessions from this computer.",
    "gate.title": "Invalid or expired token",
    "gate.body": "The local server refused access (401). Open the URL printed by mercury ide again, or paste the token below.",
    "gate.label": "Local server token",
    "gate.submit": "Validate token",
    "gate.empty": "Paste the token to validate.",
    "feed.title": "Recent agent output (read only)",
    "feed.reading": "Reading output…",
    "feed.nothing": "The agent has not written anything visible yet.",
    "feed.me": "you",
    "feed.pending": "This agent is waiting for a decision from you.",
    "feed.details": "View details",
    "feed.readFail": "Could not read this agent's output right now.",
    "chat.none": "No session selected",
    "chat.empty": "Nothing to operate right now",
    "chat.emptyBody": "Agent output and details appear when there is a session.",
    "panel.unavailable": "Details unavailable",
    "path.help": "Applies to pasted paths in this browser. Attachments use the server's paste_text, per [attachments].",
    "path.form": "Form",
    "path.rel": "Relative to the workspace",
    "path.abs": "Absolute",
    "path.prefix": "Prefix",
    "path.quote": "In quotes",
    "path.default": "Default: relative with @. Outside the workspace, always absolute.",
    "path.prefixBad": "Prefix: up to 8 characters, no spaces or control characters.",
    "path.saved": "Saved for this browser in this run.",
    "path.label": "Path, enters the message as",
    "path.edit": "Edit",
    "path.close": "Close",
    "path.formLegend": "Path form",
    "path.outside": "Outside the workspace: only the absolute path is possible.",
    "path.removeAria": "Remove path {0}",
    "path.controlChar": "The path has a control character and cannot go into the message.",
    "info.noSession": "No session",
    "info.noSessionBody": "Agent details appear when there is a session.",
    "info.state": "State",
    "info.agent": "Agent",
    "info.workspace": "Workspace",
    "info.folder": "Folder",
    "info.pane": "Pane",
    "info.revision": "Revision",
    "info.unknown": "unknown",
    "info.note": "Allowing or denying a request is still done in the terminal. This version does not send keys or simulate decisions.",
    "reason.token": "Validate the token to send",
    "reason.select": "Select a session",
    "reason.offline": "No connection to the local server. Use Copy draft.",
    "reason.sending": "Sending…",
    "reason.waitAtt": "Waiting for attachments to finish uploading",
    "reason.attErr": "Remove or resend the attachment with an error",
    "reason.pathErr": "Fix or remove the path with an error",
    "reason.empty": "Write a message",
    "alert.ack": "Got it",
    "att.count": "{0} of 20 attachments",
    "att.header": "Attachments: image up to 16 MiB, up to 20 files",
    "att.list": "Message attachments",
    "att.sending": "◐ sending",
    "att.ready": "✓ ready",
    "att.error": "× error",
    "att.sendingAria": "Sending {0}",
    "att.removeAria": "Remove {0}",
    "att.tooBig.image": "Image of {0} exceeds the 16 MiB limit. Shrink the file and attach it again.",
    "att.tooBig.file": "File of {0} exceeds the 16 MiB limit. Shrink the file and attach it again.",
    "att.notAdded.one": "{0} file was not added",
    "att.notAdded.many": "{0} files were not added",
    "att.andMore": "and {0} more",
    "att.overflow": "Limit of {0} files per message. {1}: {2}. Send the rest in another message.",
    "att.err403": "The server does not accept attachment.stage in this version (method blocked).",
    "att.err413": "The server refused the request size.",
    "att.err401": "Invalid token. Validate the token and try again.",
    "att.errGeneric": "Upload failed: {0}",
    "att.readFail": "Could not read the file.",
    "err.refused": "The server refused the operation",
    "err.noSnapshot": "Response without snapshot",
    "err.noQueues": "Response without queues",
    "err.noConfirm": "Response without destination confirmation",
    "err.noPasteText": "Response without attachment path",
    "send.sent": "Message sent.",
    "send.fail": "Failed to send: {0}. The draft is still here. If the connection dropped after sending, check the output before trying again.",
    "queue.readFail": "Could not refresh the queue. The data may be stale.",
    "queue.title": "Message queue",
    "queue.help": "Typed text only. Adding to the queue is separate from Send. In memory: restarting the server discards the queue. Submission does not mean the turn is complete.",
    "queue.none": "No queued messages in this session.",
    "queue.paused": "Queue paused",
    "queue.active": "Queue active",
    "queue.target": "Fixed destination: {0} / {1}",
    "queue.prevTerminal": " (previous terminal)",
    "queue.resume": "Resume queue",
    "queue.pause": "Pause queue",
    "queue.cancel": "Cancel message",
    "queue.actionFail": "Failed to change the queue: {0}. Check the state before trying again.",
    "queue.state.queued": "Queued",
    "queue.state.sending": "Submitting",
    "queue.state.sent": "Submitted to the PTY",
    "queue.state.cancelled": "Cancelled",
    "queue.state.failed": "Failed, no automatic resend",
    "queue.state.unknown": "Unknown state",
    "enqueue.noAtt": "The queue accepts only typed text, with no attachments or added paths.",
    "enqueue.ok": "Message queued. See the Queue tab.",
    "enqueue.fail": "Failed to queue: {0}. The draft is still here. Check the queue before trying again; there is no automatic resend.",
    "copy.empty": "Nothing to copy: the draft is empty.",
    "copy.ok": "Draft copied. Paste it wherever you like.",
    "copy.fail": "Could not copy. Select the text and copy it manually.",
  },
  "pt-BR": {
    "skip": "Ir para o composer",
    "conn.title": "Sem conexão com o servidor local.",
    "conn.note": "Os dados abaixo podem estar velhos. Seu rascunho continua na memória desta página.",
    "conn.retrying": "Tentando conectar…",
    "common.retry": "Tentar de novo",
    "list.aria": "Sessões, por urgência",
    "theme.aria": "Alternar tema claro ou escuro",
    "theme.label": "Tema:",
    "theme.dark": "escuro",
    "theme.light": "claro",
    "lang.label": "Idioma",
    "chat.aria": "Sessão selecionada",
    "feed.aria": "Saída recente do agente",
    "dest.to": "Para",
    "dest.none": "nenhuma sessão",
    "msg.label": "Mensagem para a sessão selecionada",
    "msg.placeholder": "Escreva a mensagem. Cole um caminho ou arraste arquivos aqui.",
    "btn.attach": "Anexar",
    "btn.dictate": "Ditar",
    "btn.copy": "Copiar rascunho",
    "btn.enqueue": "Enfileirar",
    "btn.send": "Enviar",
    "voice.unavailable": "Ditado indisponível na IDE: ditado disponível na TUI (prefix+shift+v) nesta versão.",
    "voice.note": "Ditado indisponível na IDE: ditado disponível na TUI (prefix+shift+v) nesta versão. Copiar rascunho leva o texto para onde você quiser.",
    "hint.newline": "quebra linha",
    "hint.or": "ou",
    "hint.sends": "envia",
    "hint.attach": "Anexo: imagem até 16 MiB, até 20 por mensagem",
    "detail.aria": "Detalhes do agente",
    "tab.info": "Agente",
    "tab.queue": "Fila",
    "tab.path": "Caminho colado",
    "mnav.aria": "Seções",
    "mnav.sessions": "Sessões",
    "mnav.chat": "Conversa",
    "mnav.detail": "Detalhes",
    "urgency.needs_you.label": "precisa de você",
    "urgency.needs_you.group": "Precisa de você",
    "urgency.finished_unseen.label": "terminou e não visto",
    "urgency.finished_unseen.group": "Terminou e não visto",
    "urgency.working.label": "trabalhando sozinho",
    "urgency.working.group": "Trabalhando",
    "urgency.idle.label": "sem pendência",
    "urgency.idle.group": "Sem pendência",
    "agent.fallback": "agente",
    "list.noAccess": "Sem acesso",
    "list.noAccessBody": "Valide o token para ver as sessões.",
    "list.loading": "Carregando sessões…",
    "list.none": "Nenhum agente em execução",
    "list.noneBody1": "Abra um agente no terminal do Mercury. Ele aparece aqui, com quem precisa de você primeiro.",
    "list.noneBody2": "O painel só mostra sessões deste computador.",
    "gate.title": "Token inválido ou expirado",
    "gate.body": "O servidor local recusou o acesso (401). Abra de novo a URL impressa por mercury ide, ou cole o token abaixo.",
    "gate.label": "Token do servidor local",
    "gate.submit": "Validar token",
    "gate.empty": "Cole o token para validar.",
    "feed.title": "Saída recente do agente (somente leitura)",
    "feed.reading": "Lendo a saída…",
    "feed.nothing": "O agente ainda não escreveu nada visível.",
    "feed.me": "você",
    "feed.pending": "Este agente espera uma decisão sua.",
    "feed.details": "Ver detalhes",
    "feed.readFail": "Não foi possível ler a saída deste agente agora.",
    "chat.none": "Nenhuma sessão selecionada",
    "chat.empty": "Nada para operar agora",
    "chat.emptyBody": "A saída e os detalhes do agente aparecem quando houver uma sessão.",
    "panel.unavailable": "Detalhes indisponíveis",
    "path.help": "Vale para caminhos colados neste navegador. Anexos usam o paste_text do servidor, conforme [attachments].",
    "path.form": "Forma",
    "path.rel": "Relativo ao workspace",
    "path.abs": "Absoluto",
    "path.prefix": "Prefixo",
    "path.quote": "Entre aspas",
    "path.default": "Padrão: relativo com @. Fora do workspace, sempre absoluto.",
    "path.prefixBad": "Prefixo: até 8 caracteres, sem espaço ou controle.",
    "path.saved": "Salvo para este navegador nesta execução.",
    "path.label": "Caminho, entra na mensagem como",
    "path.edit": "Editar",
    "path.close": "Fechar",
    "path.formLegend": "Forma do caminho",
    "path.outside": "Fora do workspace: só o caminho absoluto é possível.",
    "path.removeAria": "Remover caminho {0}",
    "path.controlChar": "O caminho tem caractere de controle e não pode ir para a mensagem.",
    "info.noSession": "Sem sessão",
    "info.noSessionBody": "Os detalhes do agente aparecem quando houver uma sessão.",
    "info.state": "Estado",
    "info.agent": "Agente",
    "info.workspace": "Workspace",
    "info.folder": "Pasta",
    "info.pane": "Painel",
    "info.revision": "Revisão",
    "info.unknown": "desconhecida",
    "info.note": "Permitir ou negar um pedido ainda é no terminal. Esta versão não envia teclas nem simula decisões.",
    "reason.token": "Valide o token para enviar",
    "reason.select": "Selecione uma sessão",
    "reason.offline": "Sem conexão com o servidor local. Use Copiar rascunho.",
    "reason.sending": "Enviando…",
    "reason.waitAtt": "Aguardando os anexos terminarem de enviar",
    "reason.attErr": "Remova ou reenvie o anexo com erro",
    "reason.pathErr": "Corrija ou remova o caminho com erro",
    "reason.empty": "Escreva uma mensagem",
    "alert.ack": "Entendi",
    "att.count": "{0} de 20 anexos",
    "att.header": "Anexos: imagem até 16 MiB, até 20 arquivos",
    "att.list": "Anexos da mensagem",
    "att.sending": "◐ enviando",
    "att.ready": "✓ pronto",
    "att.error": "× erro",
    "att.sendingAria": "Enviando {0}",
    "att.removeAria": "Remover {0}",
    "att.tooBig.image": "Imagem de {0} excede o limite de 16 MiB. Reduza o arquivo e anexe de novo.",
    "att.tooBig.file": "Arquivo de {0} excede o limite de 16 MiB. Reduza o arquivo e anexe de novo.",
    "att.notAdded.one": "{0} arquivo não foi adicionado",
    "att.notAdded.many": "{0} arquivos não foram adicionados",
    "att.andMore": "e mais {0}",
    "att.overflow": "Limite de {0} arquivos por mensagem. {1}: {2}. Envie o restante em outra mensagem.",
    "att.err403": "O servidor não aceita attachment.stage nesta versão (método bloqueado).",
    "att.err413": "O servidor recusou o tamanho da requisição.",
    "att.err401": "Token inválido. Valide o token e tente de novo.",
    "att.errGeneric": "Falha no envio: {0}",
    "att.readFail": "Não foi possível ler o arquivo.",
    "err.refused": "O servidor recusou a operação",
    "err.noSnapshot": "Resposta sem snapshot",
    "err.noQueues": "Resposta sem filas",
    "err.noConfirm": "Resposta sem confirmação do destino",
    "err.noPasteText": "Resposta sem caminho do anexo",
    "send.sent": "Mensagem enviada.",
    "send.fail": "Falha ao enviar: {0}. O rascunho continua aqui. Se a conexão caiu após o envio, confira a saída antes de tentar novamente.",
    "queue.readFail": "Não foi possível atualizar a fila. Os dados podem estar velhos.",
    "queue.title": "Fila de mensagens",
    "queue.help": "Só texto digitado. Enfileirar é separado de Enviar. Em memória: reiniciar o servidor descarta a fila. Submissão não significa conclusão do turno.",
    "queue.none": "Nenhuma mensagem enfileirada nesta sessão.",
    "queue.paused": "Fila pausada",
    "queue.active": "Fila ativa",
    "queue.target": "Destino fixo: {0} / {1}",
    "queue.prevTerminal": " (terminal anterior)",
    "queue.resume": "Retomar fila",
    "queue.pause": "Pausar fila",
    "queue.cancel": "Cancelar mensagem",
    "queue.actionFail": "Falha ao alterar fila: {0}. Confira o estado antes de tentar novamente.",
    "queue.state.queued": "Na fila",
    "queue.state.sending": "Submetendo",
    "queue.state.sent": "Submetida à PTY",
    "queue.state.cancelled": "Cancelada",
    "queue.state.failed": "Falhou — sem reenvio automático",
    "queue.state.unknown": "Estado desconhecido",
    "enqueue.noAtt": "A fila aceita somente texto digitado, sem anexos ou caminhos adicionados.",
    "enqueue.ok": "Mensagem enfileirada. Consulte a aba Fila.",
    "enqueue.fail": "Falha ao enfileirar: {0}. O rascunho continua aqui. Confira a fila antes de tentar novamente; não há reenvio automático.",
    "copy.empty": "Nada para copiar: o rascunho está vazio.",
    "copy.ok": "Rascunho copiado. Cole onde quiser.",
    "copy.fail": "Não foi possível copiar. Selecione o texto e copie manualmente.",
  },
};

export function isLang(value) {
  return typeof value === "string" && LANGS.includes(value);
}

/// Salvo > URL (`?lang=`) > inglês. Valor inválido em qualquer fonte é ignorado.
/// O idioma do navegador nunca entra: o padrão é inglês.
export function resolveLang({ stored, search } = {}) {
  if (isLang(stored)) return stored;
  let fromUrl = null;
  try {
    fromUrl = new URLSearchParams(search || "").get("lang");
  } catch (_) {}
  if (isLang(fromUrl)) return fromUrl;
  return DEFAULT_LANG;
}

let lang = DEFAULT_LANG;
const listeners = new Set();

export function getLang() {
  return lang;
}

/// Troca o idioma ativo. `persist` grava só o código; valor inválido vira inglês.
export function setLang(code, { persist = false } = {}) {
  lang = isLang(code) ? code : DEFAULT_LANG;
  if (typeof document !== "undefined" && document.documentElement) document.documentElement.lang = lang;
  if (persist) {
    try {
      localStorage.setItem(STORAGE_KEY, lang);
    } catch (_) {}
  }
  for (const fn of listeners) fn(lang);
  return lang;
}

export function onLangChange(fn) {
  listeners.add(fn);
  return () => listeners.delete(fn);
}

export function format(template, args) {
  return template.replace(/\{(\d+)\}/g, (match, index) => (index < args.length ? String(args[index]) : match));
}

/// `t("chave", a, b)` troca `{0}`, `{1}`. Chave ausente cai em inglês e, por fim, na própria chave.
export function t(key, ...args) {
  const table = TABLES[lang];
  const text = Object.hasOwn(table, key) ? table[key] : Object.hasOwn(TABLES.en, key) ? TABLES.en[key] : key;
  return format(text, args);
}

/// Aplica data-i18n (texto), data-i18n-aria-label, data-i18n-placeholder e data-i18n-title.
export function applyStatic(root = document) {
  const attrs = [["data-i18n-aria-label", "aria-label"], ["data-i18n-placeholder", "placeholder"], ["data-i18n-title", "title"]];
  for (const node of root.querySelectorAll("[data-i18n]")) node.textContent = t(node.getAttribute("data-i18n"));
  for (const [source, target] of attrs) {
    for (const node of root.querySelectorAll("[" + source + "]")) node.setAttribute(target, t(node.getAttribute(source)));
  }
}

/// Resolve o idioma inicial a partir do localStorage e da URL. Nunca grava.
export function initLang() {
  let stored = null;
  try {
    stored = localStorage.getItem(STORAGE_KEY);
  } catch (_) {}
  const search = typeof location !== "undefined" ? location.search : "";
  const code = resolveLang({ stored, search });
  // Só um ?lang= válido, sem escolha salva, vira escolha salva (apenas o código).
  return setLang(code, { persist: !isLang(stored) && code !== DEFAULT_LANG });
}
