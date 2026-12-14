// Funções puras da IDE web: sem DOM, sem rede, testáveis com `node --test`.

export const MIB = 1024 * 1024;
export const MAX_FILE_BYTES = 16 * MIB;
export const MAX_FILES = 20;

// Estado = forma + palavra + cor (a cor vem de style.css pela classe).
export const STATES = {
  needs_you: { key: "needs_you", glyph: "×", label: "precisa de você", group: "Precisa de você", cls: "need" },
  finished_unseen: { key: "finished_unseen", glyph: "✓", label: "terminou e não visto", group: "Terminou e não visto", cls: "done" },
  working: { key: "working", glyph: "◐", label: "trabalhando sozinho", group: "Trabalhando", cls: "work" },
  idle: { key: "idle", glyph: "·", label: "sem pendência", group: "Sem pendência", cls: "muted" },
};
export const URGENCY_ORDER = ["needs_you", "finished_unseen", "working", "idle"];

export function fmtSize(bytes) {
  if (bytes >= MIB) return (bytes / MIB).toFixed(1).replace(".", ",") + " MiB";
  if (bytes >= 1024) return Math.round(bytes / 1024) + " KiB";
  return bytes + " B";
}

export function isImage(file) {
  return /^image\//.test(file.type || "") || /\.(png|jpe?g|gif|webp|heic|bmp|tiff?)$/i.test(file.name || "");
}

/// Decide quais arquivos entram. `existing` é quantos anexos a mensagem já tem.
/// `accepted` mantém a ordem; um item com `error` aparece na lista em estado de
/// erro (sem envio). `overflow` são os nomes que passaram de 20 por mensagem.
export function planAttachments(files, existing) {
  const accepted = [];
  const overflow = [];
  let room = MAX_FILES - existing;
  for (const file of files) {
    if (room <= 0) {
      overflow.push(file.name);
      continue;
    }
    room -= 1;
    const item = { name: file.name, size: file.size, type: file.type || "", image: isImage(file), error: "" };
    if (file.size > MAX_FILE_BYTES) {
      item.error =
        (item.image ? "Imagem" : "Arquivo") +
        " de " + fmtSize(file.size) + " excede o limite de 16 MiB. Reduza o arquivo e anexe de novo.";
    }
    accepted.push(item);
  }
  return { accepted, overflow };
}

export function overflowMessage(names) {
  if (names.length === 0) return "";
  const shown = names.slice(0, 3).join(", ") + (names.length > 3 ? " e mais " + (names.length - 3) : "");
  return (
    "Limite de " + MAX_FILES + " arquivos por mensagem. " + names.length +
    (names.length === 1 ? " arquivo não foi adicionado" : " arquivos não foram adicionados") +
    ": " + shown + ". Envie o restante em outra mensagem."
  );
}

// ---- caminho colado (espelha src/server/attachment_paste.rs, só Unix) ----

export const DEFAULT_PASTE = { absolute: false, quote: false, prefix: "@" };

function components(path) {
  return path.split("/").filter((part) => part !== "" && part !== ".");
}

/// Relativo a `root` só quando está lexicalmente dentro e nunca sobe (`..`).
export function relativeInside(path, root) {
  if (!path || !root || path[0] !== "/" || root[0] !== "/") return null;
  const rootParts = components(root);
  const parts = components(path);
  if (parts.length <= rootParts.length) return null;
  if (!rootParts.every((part, index) => part === parts[index])) return null;
  const rel = parts.slice(rootParts.length);
  if (rel.some((part) => part === "..")) return null;
  return rel.join("/");
}

const LITERAL = /[A-Za-z0-9_\-./~:+,=%@]/;

function escapeShell(text) {
  let out = "";
  for (const ch of text) {
    const code = ch.codePointAt(0);
    out += code > 127 || LITERAL.test(ch) ? ch : "\\" + ch;
  }
  return out;
}

function quoteDouble(text) {
  let out = '"';
  for (const ch of text) {
    if (ch === '"' || ch === "\\" || ch === "$" || ch === "`") out += "\\";
    out += ch;
  }
  return out + '"';
}

/// `{ok:true,text}` ou `{ok:false,error}` (caractere de controle é recusado).
export function formatPastePath(path, root, config) {
  const cfg = { ...DEFAULT_PASTE, ...(config || {}) };
  let shown = path;
  if (!cfg.absolute) {
    const rel = relativeInside(path, root);
    if (rel !== null) shown = rel;
  }
  if (/[\u0000-\u001f\u007f-\u009f]/.test(shown)) {
    return { ok: false, error: "O caminho tem caractere de controle e não pode ir para a mensagem." };
  }
  return { ok: true, text: cfg.prefix + (cfg.quote ? quoteDouble(shown) : escapeShell(shown)) };
}

/// Texto colado -> caminho absoluto, ou null quando parece prosa (ex.: `/clear`).
/// Aceita aspas, espaços com barra invertida e `file://`. Espaço solto só
/// vale se o último segmento tiver extensão (formato do "Copiar caminho").
export function normalizePastedPath(text) {
  let t = String(text).trim();
  if (!t || /[\r\n]/.test(t) || t.length > 4096) return null;
  let sure = false;
  if (t.startsWith("file://")) {
    try {
      t = decodeURIComponent(t.slice(7));
    } catch (_) {
      return null;
    }
    sure = true;
  }
  const first = t[0];
  if ((first === '"' || first === "'") && t.length > 2 && t[t.length - 1] === first) {
    t = t.slice(1, -1);
    sure = true;
  }
  if (/\\[^A-Za-z0-9]/.test(t)) {
    t = t.replace(/\\([^A-Za-z0-9])/g, "$1");
    sure = true;
  }
  if (t[0] !== "/" || /[\u0000-\u001f\u007f-\u009f]/.test(t)) return null;
  const parts = components(t);
  if (parts.length < 2) return null;
  if (/\s/.test(t) && !sure && !/\.[A-Za-z0-9]{1,8}$/.test(parts[parts.length - 1])) return null;
  return t;
}

/// Texto final enviado ao agente: a mensagem e, na mesma linha final, os
/// caminhos e anexos separados por espaço (uma quebra no meio poderia enviar
/// o prompt antes da hora em alguns agentes).
export function composePrompt(text, extras) {
  const body = String(text).replace(/\s+$/, "");
  const tail = extras.filter(Boolean).join(" ");
  if (!tail) return body;
  return body ? body + " " + tail : tail;
}

// ---- sessões e urgência ----

/// Une session.snapshot e /api/attention em uma lista de sessões (uma por agente).
export function buildSessions(snapshot, entries) {
  const agents = (snapshot && snapshot.agents) || [];
  const workspaces = new Map(((snapshot && snapshot.workspaces) || []).map((w) => [w.workspace_id, w]));
  const attention = new Map((entries || []).map((e) => [e.pane_id, e]));
  return agents.map((agent) => {
    const entry = attention.get(agent.pane_id);
    const ws = workspaces.get(agent.workspace_id);
    const worktree = ws && ws.worktree;
    return {
      id: agent.pane_id,
      terminalId: agent.terminal_id,
      completionSeq: entry?.completion_seq ?? null,
      name: agent.name || agent.title || agent.display_agent || agent.agent || agent.pane_id,
      agent: agent.display_agent || agent.agent || "agente",
      agentKind: agent.agent || null,
      state: entry && STATES[entry.attention] ? entry.attention : "idle",
      status: agent.agent_status,
      workspaceId: agent.workspace_id,
      workspace: ws ? ws.label : agent.workspace_id,
      project: worktree ? worktree.repo_name : ws ? ws.label : "",
      root: (worktree && worktree.checkout_path) || agent.foreground_cwd || agent.cwd || null,
      cwd: agent.foreground_cwd || agent.cwd || null,
      revision: agent.revision,
      launchPending: !!agent.launch_pending,
    };
  });
}

/// Grupos na ordem de urgência; grupos vazios ficam de fora.
export function groupByUrgency(sessions) {
  return URGENCY_ORDER.map((key) => ({
    key,
    state: STATES[key],
    items: sessions.filter((s) => s.state === key),
  })).filter((group) => group.items.length > 0);
}

export function queueItemState(state) {
  const labels = { queued: 'Na fila', sending: 'Submetendo', sent: 'Submetida à PTY', cancelled: 'Cancelada', failed: 'Falhou — sem reenvio automático' };
  return { label: Object.hasOwn(labels, state) ? labels[state] : 'Estado desconhecido', cancellable: state === 'queued' };
}

// Buttons lock only while an action runs, the UI is not normal, or the last
// list read failed. A failed action must not keep them locked until polling.
export function queueControlsDisabled(state) {
  return !!state.queueBusy || !!state.queueReadError || state.ui !== 'normal';
}

// Fix the displayed destination before starting an asynchronous enqueue.
export function queueRequest(session, text) {
  return { target: session.id, expected_terminal_id: session.terminalId, text };
}

export function makeMessageId(random) {
  let id = "m";
  for (let i = 0; i < 16; i += 1) id += Math.floor(random() * 36).toString(36);
  return id;
}
