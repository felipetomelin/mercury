// Página mínima sem build. O token vem do fragmento da URL (nunca enviado ao
// servidor) e fica só em memória.
const params = new URLSearchParams(location.hash.slice(1));
const token = params.get("token");
history.replaceState(null, "", location.pathname);

// Estado = forma + palavra + cor (a cor vem de style.css pela classe).
const STATES = {
  needs_you: { glyph: "×", label: "precisa de você" },
  working: { glyph: "◐", label: "trabalhando sozinho" },
  finished_unseen: { glyph: "✓", label: "terminou e não visto" },
};

const THEME_KEY = "mercury-theme";
function applyTheme(theme) {
  document.documentElement.dataset.theme = theme;
  document.getElementById("theme").textContent = "tema: " + (theme === "light" ? "claro" : "escuro");
}
function initTheme() {
  let saved = null;
  try {
    saved = localStorage.getItem(THEME_KEY);
  } catch (_) {}
  applyTheme(saved === "light" ? "light" : "dark");
  document.getElementById("theme").addEventListener("click", () => {
    const next = document.documentElement.dataset.theme === "light" ? "dark" : "light";
    applyTheme(next);
    try {
      localStorage.setItem(THEME_KEY, next);
    } catch (_) {}
  });
}
initTheme();

async function api(path, init) {
  const response = await fetch(path, {
    ...init,
    headers: { Authorization: "Bearer " + token, "Content-Type": "application/json" },
  });
  if (!response.ok) throw new Error(path + ": HTTP " + response.status);
  return response.json();
}

function fill(id, lines) {
  const list = document.getElementById(id);
  list.replaceChildren(
    ...lines.map((text) => {
      const item = document.createElement("li");
      item.textContent = text;
      return item;
    }),
  );
}

function fillAttention(entries) {
  const list = document.getElementById("attention");
  if (entries.length === 0) {
    const item = document.createElement("li");
    item.className = "empty";
    item.textContent = "nenhum agente esperando";
    list.replaceChildren(item);
    return;
  }
  list.replaceChildren(
    ...entries.map((e) => {
      const state = STATES[e.attention] || { glyph: "?", label: e.attention };
      const item = document.createElement("li");
      item.className = "state-" + e.attention;
      const parts = [
        ["state-glyph", state.glyph],
        ["state-label", state.label],
        ["state-name", e.name || e.agent || e.pane_id],
      ];
      item.replaceChildren(
        ...parts.map(([cls, text]) => {
          const span = document.createElement("span");
          span.className = cls;
          span.textContent = text;
          return span;
        }),
      );
      return item;
    }),
  );
}

async function refresh() {
  const status = document.getElementById("status");
  try {
    const rpc = await api("/api/rpc", {
      method: "POST",
      body: JSON.stringify({ id: "ide:snapshot", method: "session.snapshot", params: {} }),
    });
    const snapshot = rpc.result && rpc.result.snapshot;
    if (!snapshot) throw new Error(JSON.stringify(rpc.error || rpc));
    fill(
      "sessions",
      snapshot.workspaces.map((w) => `${w.label} (${w.pane_count} painéis)`),
    );
    const attention = await api("/api/attention");
    fillAttention(attention);
    status.textContent = "conectado";
  } catch (error) {
    status.textContent = "erro: " + error.message;
  }
}

if (!token) {
  document.getElementById("status").textContent = "token ausente: abra a URL impressa por `mercury ide`";
} else {
  refresh();
  setInterval(refresh, 3000);
}
