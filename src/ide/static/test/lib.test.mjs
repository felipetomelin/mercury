import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { spawnSync } from "node:child_process";

// Node 26 `--check file.js` pode tratar um módulo ambíguo como CommonJS.
// Exija a gramática ESM que o navegador realmente usa, inclusive para app.js.
test("todos os módulos compilam como ESM", () => {
  for (const name of ["app.js", "lib.js", "i18n.js", "test/browser-smoke.mjs"]) {
    const result = spawnSync(process.execPath, ["--input-type=module", "--check"], {
      input: readFileSync(new URL("../" + name, import.meta.url), "utf8"), encoding: "utf8",
    });
    assert.equal(result.status, 0, name + ": " + result.stderr);
  }
});
import {
  MIB, MAX_FILES, formatPastePath, normalizePastedPath, planAttachments, overflowMessage,
  groupByUrgency, buildSessions, composePrompt, fmtSize, makeMessageId, relativeInside,
} from "../lib.js";

import * as queueLib from '../lib.js';
import { setLang } from "../i18n.js";

// Os testes de texto fixam o idioma explicitamente (o padrão é inglês).
const inLang = (code, fn) => () => { setLang(code); try { fn(); } finally { setLang("en"); } };

test('fila fixa pane e terminal exibidos e preserva texto exato', () => {
  assert.equal(typeof queueLib.queueRequest, 'function');
  assert.deepEqual(queueLib.queueRequest({id:'w1:p1', terminalId:'term-old'}, '  texto\nseguinte\t'),
    {target:'w1:p1', expected_terminal_id:'term-old', text:'  texto\nseguinte\t'});
});

test('fila mostra os cinco estados e cancela somente queued (PT-BR)', inLang('pt-BR', () => {
  assert.equal(typeof queueLib.queueItemState, 'function');
  const cases = {queued:'Na fila',sending:'Submetendo',sent:'Submetida à PTY',cancelled:'Cancelada',failed:'Falhou — sem reenvio automático'};
  for (const [state,label] of Object.entries(cases)) assert.deepEqual(queueLib.queueItemState(state), {label,cancellable:state==='queued'});
  assert.deepEqual(queueLib.queueItemState('unknown'),{label:'Estado desconhecido',cancellable:false});
}));

test('fila mostra os cinco estados e cancela somente queued (EN padrão)', () => {
  const cases = {queued:'Queued',sending:'Submitting',sent:'Submitted to the PTY',cancelled:'Cancelled',failed:'Failed, no automatic resend'};
  for (const [state,label] of Object.entries(cases)) assert.deepEqual(queueLib.queueItemState(state), {label,cancellable:state==='queued'});
  assert.deepEqual(queueLib.queueItemState('unknown'),{label:'Unknown state',cancellable:false});
});

const cfg = (extra) => ({ absolute: false, quote: false, prefix: "@", ...extra });
const fmt = (path, root, config) => {
  const out = formatPastePath(path, root, cfg(config));
  assert.equal(out.ok, true, JSON.stringify(out));
  return out.text;
};

// Espelha os testes de src/server/attachment_paste.rs.
test("dentro do workspace: relativo com @ por padrão", () => {
  assert.equal(fmt("/work/app/.mercury/img.png", "/work/app"), "@.mercury/img.png");
  assert.equal(fmt("/work/app/a.png", "/work/app/"), "@a.png");
});

test("fora do workspace, irmão com mesmo prefixo, '..' e sem raiz: absoluto", () => {
  assert.equal(fmt("/tmp/x/img.png", "/work/app"), "@/tmp/x/img.png");
  assert.equal(fmt("/work/app2/img.png", "/work/app"), "@/work/app2/img.png");
  assert.equal(fmt("/work/app/../secret/img.png", "/work/app"), "@/work/app/../secret/img.png");
  assert.equal(fmt("/work/app/a.png", null), "@/work/app/a.png");
  assert.equal(fmt("/work/app/a.png", "/work/app", { absolute: true }), "@/work/app/a.png");
  assert.equal(fmt("/work/app", "/work/app"), "@/work/app");
  assert.equal(relativeInside("/work/app/a.png", "relativo"), null);
});

test("prefixo configurável e pode ser vazio", () => {
  assert.equal(fmt("/w/a.png", "/w", { prefix: "" }), "a.png");
  assert.equal(fmt("/w/a.png", "/w", { prefix: "#" }), "#a.png");
});

test("espaços, aspas e metacaracteres levam barra invertida", () => {
  assert.equal(fmt("/w/my dir/it's \"x\" (1).png", "/w"), "@my\\ dir/it\\'s\\ \\\"x\\\"\\ \\(1\\).png");
  assert.equal(fmt("/w/a$b`c.png", "/w"), "@a\\$b\\`c.png");
});

test("unicode é preservado", () => {
  assert.equal(fmt("/w/captura é 日本.png", "/w"), "@captura\\ é\\ 日本.png");
});

test("modo aspas: só o que as aspas duplas interpretam", () => {
  assert.equal(fmt("/w/my dir/it's \"x\" $a.png", "/w", { quote: true }), '@"my dir/it\'s \\"x\\" \\$a.png"');
  assert.equal(fmt("/w/é 日.png", "/w", { quote: true }), '@"é 日.png"');
});

test("caractere de controle é recusado", () => {
  for (const bad of ["/w/a\nb.png", "/w/a\u001b[2Jb.png", "/w/a\u0085b.png"]) {
    const out = formatPastePath(bad, "/w", cfg());
    assert.equal(out.ok, false, JSON.stringify(bad));
    assert.match(out.error, /control character/);
  }
});

test("normalizePastedPath aceita caminhos e recusa prosa", () => {
  assert.equal(normalizePastedPath("/Users/ana/a.png"), "/Users/ana/a.png");
  assert.equal(normalizePastedPath("  /Users/ana/a.png \n"), "/Users/ana/a.png");
  assert.equal(normalizePastedPath("'/Users/ana/Meu Doc.md'"), "/Users/ana/Meu Doc.md");
  assert.equal(normalizePastedPath("/Users/ana/Meu\\ Doc.md"), "/Users/ana/Meu Doc.md");
  assert.equal(normalizePastedPath("file:///Users/ana/Meu%20Doc.md"), "/Users/ana/Meu Doc.md");
  assert.equal(normalizePastedPath("/Users/ana/plano de migração.md"), "/Users/ana/plano de migração.md");
  assert.equal(normalizePastedPath("/clear"), null);
  assert.equal(normalizePastedPath("/help me with this"), null);
  assert.equal(normalizePastedPath("rode isso em /tmp/x"), null);
  assert.equal(normalizePastedPath("/a/b\n/c/d"), null);
  assert.equal(normalizePastedPath(""), null);
});

test("anexos: 16 MiB por arquivo (PT-BR)", inLang("pt-BR", () => {
  const ok = planAttachments([{ name: "a.png", size: 16 * MIB, type: "image/png" }], 0);
  assert.equal(ok.accepted[0].error, "");
  const big = planAttachments([{ name: "g.png", size: 16 * MIB + 1, type: "image/png" }], 0);
  assert.match(big.accepted[0].error, /Imagem de 16,0 MiB excede o limite de 16 MiB/);
  const log = planAttachments([{ name: "t.log", size: 18 * MIB, type: "text/plain" }], 0);
  assert.match(log.accepted[0].error, /^Arquivo de 18,0 MiB/);
}));

test("anexos: 16 MiB por arquivo (EN padrão)", () => {
  const big = planAttachments([{ name: "g.png", size: 16 * MIB + 1, type: "image/png" }], 0);
  assert.match(big.accepted[0].error, /^Image of 16\.0 MiB exceeds the 16 MiB limit\./);
  const log = planAttachments([{ name: "t.log", size: 18 * MIB, type: "text/plain" }], 0);
  assert.match(log.accepted[0].error, /^File of 18\.0 MiB/);
});

test("anexos: no máximo 20 por mensagem", inLang("pt-BR", () => {
  const files = Array.from({ length: 21 }, (_, i) => ({ name: `d${i}.md`, size: 10, type: "text/markdown" }));
  const plan = planAttachments(files, 0);
  assert.equal(plan.accepted.length, MAX_FILES);
  assert.deepEqual(plan.overflow, ["d20.md"]);
  const more = planAttachments(files.slice(0, 5), 18);
  assert.equal(more.accepted.length, 2);
  assert.equal(more.overflow.length, 3);
  assert.match(overflowMessage(plan.overflow), /Limite de 20 arquivos por mensagem\. 1 arquivo não foi adicionado: d20\.md\./);
  assert.equal(overflowMessage([]), "");
  assert.match(overflowMessage(["a", "b", "c", "d", "e"]), /a, b, c e mais 2/);
}));

test("anexos: mensagem de excesso em inglês", () => {
  assert.equal(overflowMessage(["d20.md"]), "Limit of 20 files per message. 1 file was not added: d20.md. Send the rest in another message.");
  assert.match(overflowMessage(["a", "b", "c", "d", "e"]), /5 files were not added: a, b, c and 2 more\./);
});

test("imagem é detectada por tipo ou extensão", () => {
  const plan = planAttachments([{ name: "x.HEIC", size: 1, type: "" }, { name: "x.txt", size: 1, type: "text/plain" }], 0);
  assert.deepEqual(plan.accepted.map((a) => a.image), [true, false]);
});

const snapshot = {
  workspaces: [
    { workspace_id: "w1", label: "api", worktree: { repo_name: "api-repo", checkout_path: "/work/api" } },
    { workspace_id: "w2", label: "docs" },
  ],
  agents: [
    { pane_id: "p1", terminal_id: "t1", name: "work-1", agent: "claude", agent_status: "working", workspace_id: "w1", revision: 1 },
    { pane_id: "p2", terminal_id: "t2", agent: "codex", agent_status: "blocked", workspace_id: "w1", revision: 1 },
    { pane_id: "p3", terminal_id: "t3", name: "done-1", agent: "pi", agent_status: "idle", workspace_id: "w2", cwd: "/home/d", revision: 1 },
    { pane_id: "p4", terminal_id: "t4", name: "quiet", agent: "claude", agent_status: "idle", workspace_id: "w2", revision: 1 },
  ],
};
const entries = [
  { attention: "working", pane_id: "p1" },
  { attention: "needs_you", pane_id: "p2" },
  { attention: "finished_unseen", pane_id: "p3" },
];

test("agrupamento: precisa de você, terminou, trabalhando, sem pendência", () => {
  const groups = groupByUrgency(buildSessions(snapshot, entries));
  assert.deepEqual(groups.map((g) => g.key), ["needs_you", "finished_unseen", "working", "idle"]);
  assert.deepEqual(groups.map((g) => g.items.map((s) => s.id)), [["p2"], ["p3"], ["p1"], ["p4"]]);
  assert.deepEqual(groups.map((g) => g.state.glyph), ["×", "✓", "◐", "·"]);
});

test("agrupamento: grupos vazios somem e a ordem de entrada se mantém", () => {
  const groups = groupByUrgency(buildSessions(snapshot, [{ attention: "working", pane_id: "p1" }, { attention: "working", pane_id: "p3" }]));
  assert.deepEqual(groups.map((g) => g.key), ["working", "idle"]);
  assert.deepEqual(groups[0].items.map((s) => s.id), ["p1", "p3"]);
  assert.deepEqual(groupByUrgency(buildSessions({ workspaces: [], agents: [] }, [])), []);
  assert.deepEqual(groupByUrgency(buildSessions(null, null)), []);
});

test("sessão: raiz do workspace, nome e projeto", () => {
  const [s1, s2, s3] = buildSessions(snapshot, entries);
  assert.equal(s1.root, "/work/api");
  assert.equal(s1.project, "api-repo");
  assert.equal(s2.name, "codex");
  assert.equal(s3.root, "/home/d");
  assert.equal(s3.project, "docs");
});

test("composePrompt junta mensagem e extras na mesma linha", () => {
  assert.equal(composePrompt("veja isso  \n", ["@a.png", "@b.png"]), "veja isso @a.png @b.png");
  assert.equal(composePrompt("", ["@a.png"]), "@a.png");
  assert.equal(composePrompt("oi", []), "oi");
});

test("fmtSize e makeMessageId", () => {
  assert.equal(fmtSize(512), "512 B");
  assert.equal(fmtSize(2048), "2 KiB");
  assert.equal(fmtSize(3.4 * MIB), "3.4 MiB");
  setLang("pt-BR");
  assert.equal(fmtSize(3.4 * MIB), "3,4 MiB");
  assert.equal(fmtSize(18.2 * MIB), "18,2 MiB");
  setLang("en");
  const id = makeMessageId(() => 0.5);
  assert.match(id, /^[A-Za-z0-9_]{1,64}$/);
});

test('controles da fila reabilitam apos falha de acao e travam so por ocupado, UI ou leitura velha', () => {
  assert.equal(typeof queueLib.queueControlsDisabled, 'function');
  assert.equal(queueLib.queueControlsDisabled({ queueBusy: true, queueReadError: '', ui: 'normal' }), true);
  assert.equal(queueLib.queueControlsDisabled({ queueBusy: false, queueReadError: 'velho', ui: 'normal' }), true);
  assert.equal(queueLib.queueControlsDisabled({ queueBusy: false, queueReadError: '', ui: 'token' }), true);
  // Uma falha de acao vive em outro campo e nao trava os botoes ao terminar.
  assert.equal(queueLib.queueControlsDisabled({ queueBusy: false, queueReadError: '', queueActionError: 'falhou', ui: 'normal' }), false);
});
