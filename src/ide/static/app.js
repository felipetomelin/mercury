// Página mínima sem build. O token vem do fragmento da URL (nunca enviado ao
// servidor) e fica só em memória.
const params = new URLSearchParams(location.hash.slice(1));
const token = params.get("token");
history.replaceState(null, "", location.pathname);

const LABELS = {
  needs_you: "precisa de você",
  finished_unseen: "terminou e ainda não foi visto",
  working: "trabalhando sozinho",
};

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
    fill(
      "attention",
      attention.map((e) => `${LABELS[e.attention] || e.attention}: ${e.name || e.agent || e.pane_id}`),
    );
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
