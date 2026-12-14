import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  TABLES, LANGS, DEFAULT_LANG, STORAGE_KEY, resolveLang, setLang, getLang, t, format, onLangChange,
} from "../i18n.js";
import { STATES, URGENCY_ORDER, groupByUrgency, buildSessions } from "../lib.js";

const reset = () => setLang("en");
const placeholders = (text) => [...text.matchAll(/\{(\d+)\}/g)].map((m) => m[1]).sort();

test("padrao e ingles e os idiomas sao en e pt-BR", () => {
  assert.equal(DEFAULT_LANG, "en");
  assert.deepEqual(LANGS, ["en", "pt-BR"]);
  assert.equal(getLang(), "en");
});

test("toda chave existe nos dois idiomas e nao ha valores vazios", () => {
  const en = Object.keys(TABLES.en).sort();
  const pt = Object.keys(TABLES["pt-BR"]).sort();
  assert.deepEqual(en.filter((k) => !pt.includes(k)), [], "faltam em pt-BR");
  assert.deepEqual(pt.filter((k) => !en.includes(k)), [], "faltam em en");
  for (const lang of LANGS) {
    for (const [key, value] of Object.entries(TABLES[lang])) {
      assert.equal(typeof value, "string", lang + ":" + key);
      assert.notEqual(value.trim(), "", lang + ":" + key);
    }
  }
  assert.ok(en.length > 100, "chaves: " + en.length);
});

test("placeholders sao iguais nos dois idiomas", () => {
  for (const key of Object.keys(TABLES.en)) {
    assert.deepEqual(placeholders(TABLES["pt-BR"][key]), placeholders(TABLES.en[key]), key);
  }
});

test("textos novos sem emoji nem travessao; ingles sem acentos", () => {
  const emoji = /\p{Extended_Pictographic}/u;
  for (const lang of LANGS) {
    for (const [key, value] of Object.entries(TABLES[lang])) {
      assert.ok(!emoji.test(value), lang + ":" + key);
      if (lang === "en") assert.ok(!value.includes("\u2014") && !value.includes("\u2013"), key);
    }
  }
});

test("PT-BR preserva o texto original palavra por palavra", () => {
  const pt = TABLES["pt-BR"];
  assert.equal(pt["urgency.needs_you.group"], "Precisa de você");
  assert.equal(pt["urgency.finished_unseen.group"], "Terminou e não visto");
  assert.equal(pt["urgency.working.group"], "Trabalhando");
  assert.equal(pt["tab.queue"], "Fila");
  assert.equal(pt["tab.path"], "Caminho colado");
  assert.equal(pt["btn.enqueue"], "Enfileirar");
  assert.equal(pt["btn.send"], "Enviar");
  assert.equal(pt["voice.unavailable"], "Ditado indisponível na IDE: ditado disponível na TUI (prefix+shift+v) nesta versão.");
});

test("voz segue explicitamente indisponivel nos dois idiomas", () => {
  assert.match(TABLES.en["voice.unavailable"], /not available in the IDE/);
  assert.match(TABLES.en["voice.unavailable"], /available in the TUI \(prefix\+shift\+v\)/);
  assert.match(TABLES["pt-BR"]["voice.unavailable"], /indisponível na IDE/);
});

test("resolucao: salvo > URL > padrao en", () => {
  assert.equal(resolveLang({}), "en");
  assert.equal(resolveLang({ stored: null, search: "" }), "en");
  assert.equal(resolveLang({ search: "?lang=pt-BR" }), "pt-BR");
  assert.equal(resolveLang({ search: "?x=1&lang=en" }), "en");
  assert.equal(resolveLang({ stored: "pt-BR", search: "?lang=en" }), "pt-BR");
  assert.equal(resolveLang({ stored: "en", search: "?lang=pt-BR" }), "en");
});

test("resolucao: valores invalidos caem em ingles e nunca em navigator.language", () => {
  for (const bad of ["fr", "pt", "PT-BR", "pt-br", "", "<script>", "__proto__", "constructor"]) {
    assert.equal(resolveLang({ stored: bad }), "en", bad);
    assert.equal(resolveLang({ search: "?lang=" + encodeURIComponent(bad) }), "en", bad);
  }
  // Salvo invalido nao bloqueia um ?lang= valido.
  assert.equal(resolveLang({ stored: "fr", search: "?lang=pt-BR" }), "pt-BR");
  assert.equal(resolveLang({ stored: 42, search: "" }), "en");
  const source = readFileSync(new URL("../i18n.js", import.meta.url), "utf8");
  assert.ok(!/navigator\s*\.\s*language/.test(source.replace(/\/\/.*$/gm, "")));
});

test("setLang troca o idioma, persiste so o codigo e invalido vira en", () => {
  const store = new Map();
  globalThis.localStorage = { setItem: (k, v) => store.set(k, v), getItem: (k) => store.get(k) ?? null };
  try {
    setLang("pt-BR", { persist: true });
    assert.equal(getLang(), "pt-BR");
    assert.equal(store.get(STORAGE_KEY), "pt-BR");
    setLang("fr", { persist: true });
    assert.equal(getLang(), "en");
    assert.equal(store.get(STORAGE_KEY), "en");
    setLang("pt-BR");
    assert.equal(store.get(STORAGE_KEY), "en", "sem persist nao grava");
    assert.deepEqual([...store.keys()], [STORAGE_KEY]);
  } finally {
    delete globalThis.localStorage;
    reset();
  }
});

test("setLang atualiza lang do html e notifica ouvintes", () => {
  const prev = globalThis.document;
  globalThis.document = { documentElement: { lang: "en" } };
  const seen = [];
  const off = onLangChange((code) => seen.push(code));
  try {
    setLang("pt-BR");
    assert.equal(document.documentElement.lang, "pt-BR");
    setLang("en");
    assert.equal(document.documentElement.lang, "en");
    assert.deepEqual(seen, ["pt-BR", "en"]);
  } finally {
    off();
    globalThis.document = prev;
    if (prev === undefined) delete globalThis.document;
    reset();
  }
});

test("t troca placeholders, cai em en e na propria chave", () => {
  assert.equal(t("att.count", 3), "3 of 20 attachments");
  setLang("pt-BR");
  assert.equal(t("att.count", 3), "3 de 20 anexos");
  assert.equal(t("chave.inexistente"), "chave.inexistente");
  assert.equal(t("__proto__"), "__proto__");
  assert.equal(format("a {0} {1} {2}", ["x", "y"]), "a x y {2}");
  reset();
});

test("rotulos de urgencia mantem chaves estaveis e mudam com o idioma", () => {
  assert.deepEqual(URGENCY_ORDER, ["needs_you", "finished_unseen", "working", "idle"]);
  assert.deepEqual(Object.keys(STATES), ["needs_you", "finished_unseen", "working", "idle"]);
  for (const key of URGENCY_ORDER) assert.equal(STATES[key].key, key);
  assert.equal(STATES.needs_you.group, "Needs you");
  assert.equal(STATES.needs_you.label, "needs you");
  assert.equal(STATES.finished_unseen.group, "Finished, not seen");
  assert.equal(STATES.working.group, "Working");
  setLang("pt-BR");
  assert.equal(STATES.needs_you.group, "Precisa de você");
  assert.equal(STATES.needs_you.label, "precisa de você");
  assert.equal(STATES.finished_unseen.group, "Terminou e não visto");
  assert.equal(STATES.finished_unseen.label, "terminou e não visto");
  assert.equal(STATES.working.group, "Trabalhando");
  assert.equal(STATES.working.label, "trabalhando sozinho");
  assert.equal(STATES.idle.group, "Sem pendência");
  reset();
  assert.equal(STATES.working.label, "working on its own");
});

test("grupos ja criados acompanham a troca de idioma", () => {
  const sessions = buildSessions({ workspaces: [], agents: [{ pane_id: "p", terminal_id: "t", agent: "pi", workspace_id: "w" }] },
    [{ attention: "needs_you", pane_id: "p" }]);
  const [group] = groupByUrgency(sessions);
  assert.equal(group.state.group, "Needs you");
  setLang("pt-BR");
  assert.equal(group.state.group, "Precisa de você");
  reset();
});

test("nomes de sessao e codigos vindos do servidor nao sao traduzidos", () => {
  const sessions = buildSessions({ workspaces: [], agents: [{ pane_id: "p9", terminal_id: "t", name: "Precisa de você", agent: "pi", workspace_id: "w" }] }, []);
  setLang("en");
  assert.equal(sessions[0].name, "Precisa de você");
  assert.equal(sessions[0].agent, "pi");
  reset();
});

test("index.html: toda chave data-i18n existe e nao ha texto visivel em portugues solto", () => {
  const html = readFileSync(new URL("../index.html", import.meta.url), "utf8");
  const used = [...html.matchAll(/data-i18n(?:-[a-z-]+)?="([^"]+)"/g)].map((m) => m[1]);
  assert.ok(used.length >= 25, "usos: " + used.length);
  for (const key of used) {
    assert.ok(key in TABLES.en && key in TABLES["pt-BR"], key);
  }
  assert.match(html, /<html lang="en"/);
  assert.ok(!/\saria-label="/.test(html), "aria-label deve usar data-i18n-aria-label");
  assert.ok(!/placeholder="/.test(html.replace(/data-i18n-placeholder="/g, "")));
  const visible = html.replace(/<svg[\s\S]*?<\/svg>/g, "").replace(/<[^>]*>/g, "\n").split("\n").map((x) => x.trim()).filter(Boolean);
  for (const text of visible) assert.ok(!/[ãõçáéíóúê]/i.test(text), text);
  assert.equal((html.match(/<script/g) || []).length, 1);
  assert.match(html, /id="langEn"[^>]*aria-pressed/);
});

test("app.js: sem literais PT-BR visiveis fora de i18n.js", () => {
  const app = readFileSync(new URL("../app.js", import.meta.url), "utf8")
    .split("\n").filter((line) => !/^\s*\/\//.test(line)).join("\n");
  const literals = [...app.matchAll(/'([^'\n]*[ãõçáéíóúê][^'\n]*)'/gi)].map((m) => m[1]);
  assert.deepEqual(literals, []);
  const lib = readFileSync(new URL("../lib.js", import.meta.url), "utf8").split("\n").filter((l) => !/^\s*\/\//.test(l)).join("\n");
  assert.deepEqual([...lib.matchAll(/"([^"\n]*[ãõçáéíóúê][^"\n]*)"/gi)].map((m) => m[1]), []);
});
