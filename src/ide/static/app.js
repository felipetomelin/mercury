import { STATES, buildSessions, groupByUrgency, formatPastePath, relativeInside,
  normalizePastedPath, planAttachments, overflowMessage, composePrompt, fmtSize, makeMessageId, queueRequest, queueItemState, queueControlsDisabled } from './lib.js';

const $ = (s) => document.querySelector(s);
const $$ = (s) => [...document.querySelectorAll(s)];
// sessionStorage is scoped to this origin (including port) and browser tab.
// Capture and scrub the fragment before any API call; never use a query/cookie.
let authToken = '';
const fragmentToken = new URLSearchParams(location.hash.slice(1)).get('t');
if (location.hash) history.replaceState(null, '', location.pathname + location.search);
try { authToken = sessionStorage.getItem('mercury-ide-token') || ''; } catch (_) {}
function setToken(value) {
  authToken = value;
  try { sessionStorage.setItem('mercury-ide-token', value); } catch (_) {}
}
if (fragmentToken !== null) setToken(fragmentToken);

// Explicit Authorization is required for RPC, reads and fetch-streamed SSE.
async function api(path, options = {}) {
  const headers = { 'X-Mercury-IDE': '1', ...(authToken ? { Authorization: 'Bearer ' + authToken } : {}), ...(options.body ? { 'Content-Type': 'application/json' } : {}) };
  const response = await fetch(path, { ...options, credentials: 'omit', headers });
  if (!response.ok) {
    const error = new Error('HTTP ' + response.status);
    error.status = response.status;
    throw error;
  }
  return response;
}
async function rpc(method, params = {}) {
  const response = await api('/api/rpc', { method: 'POST', body: JSON.stringify({ id: 'ide:' + Date.now(), method, params }) });
  const data = await response.json();
  if (data.error) throw new Error(data.error.message || 'O servidor recusou a operação');
  return data.result;
}
function el(tag, attrs = {}, ...children) {
  const node = document.createElement(tag);
  for (const [key, value] of Object.entries(attrs)) {
    if (value === false || value == null) continue;
    if (key.startsWith('on')) node.addEventListener(key.slice(2), value);
    else node.setAttribute(key, value === true ? '' : String(value));
  }
  for (const child of children.flat(Infinity)) {
    if (child !== false && child != null) node.append(child.nodeType ? child : document.createTextNode(String(child)));
  }
  return node;
}
const S = { sessions: [], selected: null, ui: 'loading', view: 'list', tab: 'info', drafts: new Map(), output: new Map(), sent: new Map(), settings: { absolute: false, quote: false, prefix: '@' }, sequence: 0, busy: false, queues: [], queueError: '', queueActionError: '', queueBusy: false };
// Remove legacy persisted drafts; prompts now live only in page memory.
try { for (const key of Object.keys(localStorage)) if (key.startsWith('mercury-draft:')) localStorage.removeItem(key); } catch (_) {}
const current = () => S.sessions.find((s) => s.id === S.selected);
function draft(id = S.selected) {
  if (!S.drafts.has(id)) {
    S.drafts.set(id, { text: '', files: [], paths: [], messageId: makeMessageId(Math.random) });
  }
  return S.drafts.get(id);
}
function save() {
  if (!current()) return;
  draft().text = $('#msg').value;
}
function mark(key) {
  const st = STATES[key];
  return el('span', { class: 'g ' + st.cls, 'aria-hidden': 'true' }, st.glyph);
}
async function acknowledgeDisplayed() {
  const session = current();
  if (session?.state !== 'finished_unseen' || session.completionSeq == null) return;
  try {
    await rpc('attention.mark_seen', { pane_id: session.id, completion_seq: session.completionSeq });
    refresh();
  } catch (error) {
    if (error.status === 401) { S.ui = 'token'; render(); }
  }
}
function setView(view) {
  if (view === 'detail') acknowledgeDisplayed();
  S.view = view;
  $('#app').dataset.view = view;
  $$('.mnav button').forEach((b) => b.setAttribute('aria-current', b.dataset.view === view ? 'page' : 'false'));
}
function setTheme(theme) {
  document.documentElement.dataset.theme = theme;
  $('#themeName').textContent = theme === 'light' ? 'claro' : 'escuro';
  try { localStorage.setItem('mercury-theme', theme); } catch (_) {}
}
let savedTheme;
try { savedTheme = localStorage.getItem('mercury-theme'); } catch (_) {}
setTheme(savedTheme === 'light' ? 'light' : 'dark');
$('#theme').onclick = () => setTheme(document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark');

let refreshing = false;
async function refresh() {
  if (refreshing || S.ui === 'token') return;
  refreshing = true;
  try {
    const result = await rpc('session.snapshot');
    if (!result.snapshot) throw new Error('Resposta sem snapshot');
    const response = await api('/api/attention');
    S.sessions = buildSessions(result.snapshot, await response.json());
    S.ui = S.sessions.length ? 'normal' : 'empty';
    await readQueues();
    if (!current()) S.selected = S.sessions.length ? groupByUrgency(S.sessions)[0].items[0].id : null;
    render();
    await readOutput();
  } catch (error) {
    S.ui = error.status === 401 ? 'token' : 'connection';
    if (S.ui === 'token') setView('chat');
    render();
  } finally { refreshing = false; }
}
async function readOutput() {
  const session = current();
  if (!session || S.ui !== 'normal') return;
  try {
    const result = await rpc('agent.read', { target: session.id, source: 'recent', lines: 80 });
    if (result.read) S.output.set(session.id, result.read.text);
  } catch (error) {
    if (error.status === 401) { S.ui = 'token'; render(); return; }
    if (!S.output.has(session.id)) S.output.set(session.id, 'Não foi possível ler a saída deste agente agora.');
  }
  if (S.selected === session.id) renderFeed();
}
let eventRefresh;
async function events() {
  // fetch permite header Bearer também no SSE, sem token em query.
  for (;;) {
    if (S.ui !== 'token') {
      try {
        const response = await api('/api/events');
        const reader = response.body.getReader();
        const decoder = new TextDecoder();
        let buffer = '';
        for (;;) {
          const { value, done } = await reader.read();
          if (done) break;
          buffer += decoder.decode(value, { stream: true }).replace(/\r\n/g, '\n');
          const messages = buffer.split('\n\n');
          buffer = messages.pop();
          if (messages.some((m) => m.includes('data:') && !m.includes('subscription_started'))) {
            clearTimeout(eventRefresh);
            eventRefresh = setTimeout(refresh, 150);
          }
          if (buffer.length > 262144) buffer = '';
        }
      } catch (error) {
        if (error.status === 401) { S.ui = 'token'; render(); }
      }
    }
    await new Promise((resolve) => setTimeout(resolve, 3000));
  }
}
function renderList() {
  const focus = $('#rows').contains(document.activeElement) ? document.activeElement.dataset.id : null;
  const groups = groupByUrgency(S.sessions);
  $('#sum').replaceChildren(...['needs_you', 'finished_unseen', 'working'].map((key) => el('span', { class: STATES[key].cls }, mark(key), ' ', S.sessions.filter((s) => s.state === key).length, ' ', STATES[key].label)));
  $('#nbNeed').textContent = S.sessions.filter((s) => s.state === 'needs_you').length || '';
  const nodes = [];
  if (S.ui === 'token') nodes.push(el('div', { class: 'empty' }, el('h2', {}, 'Sem acesso'), 'Valide o token para ver as sessões.'));
  else if (!groups.length) nodes.push(el('div', { class: 'empty' }, el('h2', {}, S.ui === 'loading' ? 'Carregando sessões…' : 'Nenhum agente em execução'), el('p', {}, 'Abra um agente no terminal do Mercury. Ele aparece aqui, com quem precisa de você primeiro.'), el('p', {}, 'O painel só mostra sessões deste computador.')));
  else for (const group of groups) {
    nodes.push(el('h2', { class: 'grp' }, el('span', {}, group.state.group), el('span', {}, group.items.length)));
    nodes.push(el('ul', { class: 'rows' }, group.items.map((s) => el('li', {}, el('button', { class: 'row', type: 'button', 'data-id': s.id, 'aria-current': String(s.id === S.selected) },
      el('span', { class: 'l1' }, mark(s.state), el('span', { class: 'nm' }, s.name)),
      el('span', { class: 'l2' }, el('b', { class: group.state.cls }, group.state.label)),
      el('span', { class: 'l3' }, el('span', { class: 'pj' }, [s.project, s.agent].filter(Boolean).join(' · '))))))));
  }
  $('#rows').replaceChildren(...nodes);
  if (focus) [...$('#rows').querySelectorAll('.row')].find((b) => b.dataset.id === focus)?.focus();
}
function gate() {
  const form = el('form', {}, el('label', { for: 'tok' }, 'Token do servidor local'), el('input', { id: 'tok', autocomplete: 'off', spellcheck: 'false', 'aria-describedby': 'tokm' }), el('p', { id: 'tokm', class: 'err', role: 'alert' }), el('button', { type: 'submit', class: 'btn pri' }, 'Validar token'));
  form.onsubmit = (event) => {
    event.preventDefault();
    const value = $('#tok').value.trim();
    if (!value) { $('#tokm').textContent = 'Cole o token para validar.'; return; }
    setToken(value);
    $('#tok').value = '';
    S.ui = 'loading';
    refresh();
  };
  return el('div', { class: 'gate' }, el('h2', {}, 'Token inválido ou expirado'), el('p', {}, 'O servidor local recusou o acesso (401). Abra de novo a URL impressa por mercury ide, ou cole o token abaixo.'), form);
}
function renderFeed() {
  const session = current();
  if (!session || S.ui === 'token') return;
  const feed = $('#feed');
  const bottom = feed.scrollHeight - feed.scrollTop - feed.clientHeight < 40;
  const text = S.output.get(session.id);
  const nodes = [el('div', {}, el('div', { class: 'who' }, 'Saída recente do agente (somente leitura)'), text ? el('pre', { class: 'out' }, text.trimEnd()) : el('p', { class: 'muted' }, text === undefined ? 'Lendo a saída…' : 'O agente ainda não escreveu nada visível.'))];
  for (const turn of S.sent.get(session.id) || []) nodes.push(el('div', { class: 'turn me' }, el('div', { class: 'who' }, 'você'), el('p', {}, turn)));
  if (session.state === 'needs_you') nodes.push(el('div', { class: 'pending' }, mark('needs_you'), el('span', { class: 't need' }, 'Este agente espera uma decisão sua.'), el('button', { type: 'button', class: 'btn', onclick: () => { S.tab = 'info'; renderPanel(); setView('detail'); } }, 'Ver detalhes')));
  // Atualizações sem mudança não destroem seleção ou foco da saída.
  const signature = JSON.stringify([session.id, text, S.sent.get(session.id), session.state]);
  if (feed.dataset.signature !== signature) {
    feed.dataset.signature = signature;
    feed.replaceChildren(...nodes);
    if (bottom) feed.scrollTop = feed.scrollHeight;
  }
}
function renderChat() {
  const session = current();
  if (S.ui === 'token') {
    $('#ch').replaceChildren(el('h1', {}, 'Sem acesso'));
    if (!$('#tok')) $('#feed').replaceChildren(gate());
    $('#destName').textContent = 'nenhuma sessão';
    return;
  }
  if (!session) {
    $('#ch').replaceChildren(el('h1', {}, 'Nenhuma sessão selecionada'));
    $('#feed').replaceChildren(el('div', { class: 'empty' }, el('h2', {}, 'Nada para operar agora'), el('p', {}, 'A saída e os detalhes do agente aparecem quando houver uma sessão.')));
    $('#destName').textContent = 'nenhuma sessão';
    return;
  }
  $('#ch').replaceChildren(el('h1', {}, session.name), el('span', { class: 'st ' + STATES[session.state].cls }, mark(session.state), ' ', STATES[session.state].label), el('span', { class: 'meta' }, [session.agent, session.workspace, session.cwd].filter(Boolean).join(' · ')));
  $('#destName').textContent = session.name;
  renderFeed();
}
function renderPanel() {
  $$('.tab').forEach((tab) => { const on = tab.dataset.tab === S.tab; tab.setAttribute('aria-selected', on); tab.tabIndex = on ? 0 : -1; });
  $('#tp').setAttribute('aria-labelledby', 'tab-' + S.tab);
  if (S.ui === 'token') { $('#tp').replaceChildren(el('h2', {}, 'Detalhes indisponíveis')); return; }
  if (S.tab === 'queue') { renderQueue(); return; }
  if (S.tab === 'path') {
    const cfg = S.settings;
    const radio = (value, label) => el('label', { class: 'rd' }, el('input', { type: 'radio', name: 'mode', value, checked: cfg.absolute === (value === 'abs') }), ' ', label);
    $('#tp').replaceChildren(el('h2', {}, 'Caminho colado'), el('p', { class: 'muted' }, 'Vale para caminhos colados neste navegador. Anexos usam o paste_text do servidor, conforme [attachments].'),
      el('form', { class: 'pf', onsubmit: (e) => e.preventDefault() }, el('fieldset', {}, el('legend', {}, 'Forma'), el('div', { class: 'rg' }, radio('rel', 'Relativo ao workspace'), radio('abs', 'Absoluto'))),
        el('div', { class: 'fld' }, el('label', { for: 'setPrefix' }, 'Prefixo'), el('input', { id: 'setPrefix', type: 'text', value: cfg.prefix, maxlength: '8', spellcheck: 'false' })),
        el('label', { class: 'ck' }, el('input', { id: 'setQuote', type: 'checkbox', checked: cfg.quote }), ' Entre aspas'), el('p', { class: 'fine', id: 'setNote', 'aria-live': 'polite' }, 'Padrão: relativo com @. Fora do workspace, sempre absoluto.')));
    return;
  }
  const session = current();
  if (!session) { $('#tp').replaceChildren(el('h2', {}, 'Sem sessão'), el('p', { class: 'muted' }, 'Os detalhes do agente aparecem quando houver uma sessão.')); return; }
  const fields = [['Estado', STATES[session.state].label], ['Agente', session.agent], ['Workspace', session.workspace], ['Pasta', session.cwd || 'desconhecida'], ['Painel', session.id], ['Revisão', session.revision]];
  $('#tp').replaceChildren(el('h2', {}, session.name), el('dl', { class: 'kv' }, fields.map(([key, value]) => [el('dt', {}, key), el('dd', {}, value)])), el('p', { class: 'fine' }, 'Permitir ou negar um pedido ainda é no terminal. Esta versão não envia teclas nem simula decisões.'));
}
function pathText(path, session = current()) {
  return formatPastePath(path.raw, session?.root, { absolute: path.mode === 'abs', quote: path.quote, prefix: path.prefix });
}
function fullText() {
  if (!current()) return '';
  const d = draft();
  const paths = d.paths.map((p) => pathText(p)).filter((p) => p.ok).map((p) => p.text);
  return composePrompt($('#msg').value, [...paths, ...d.files.filter((f) => f.state === 'ready').map((f) => f.paste)]);
}
function reason() {
  if (S.ui === 'token') return 'Valide o token para enviar';
  if (!current()) return 'Selecione uma sessão';
  if (S.ui !== 'normal') return 'Sem conexão com o servidor local. Use Copiar rascunho.';
  if (S.busy) return 'Enviando…';
  if (draft().files.some((f) => f.state === 'sending')) return 'Aguardando os anexos terminarem de enviar';
  if (draft().files.some((f) => f.state === 'error')) return 'Remova ou reenvie o anexo com erro';
  if (draft().paths.some((p) => !pathText(p).ok)) return 'Corrija ou remova o caminho com erro';
  if (!fullText().trim()) return 'Escreva uma mensagem';
  return '';
}
function updateSend() {
  const off = !current() || S.ui === 'token';
  $('#msg').disabled = off || S.busy;
  $('#send').setAttribute('aria-disabled', String(!!reason()));
  $('#enqueue').setAttribute('aria-disabled', String(!!reason() || !current()?.terminalId || draft().files.length > 0 || draft().paths.length > 0));
  $('#attach').setAttribute('aria-disabled', String(S.ui !== 'normal' || S.busy));
  $('#copy').setAttribute('aria-disabled', String(off));
  if (!$('#why').dataset.hold) $('#why').textContent = reason();
}
function flash(text) {
  $('#why').textContent = text; $('#why').dataset.hold = '1';
  clearTimeout(flash.timer);
  flash.timer = setTimeout(() => { delete $('#why').dataset.hold; updateSend(); }, 4000);
}
function alert(text) {
  $('#alerts').replaceChildren(...(text ? [el('div', { class: 'alert err', role: 'alert' }, el('span', { class: 't' }, text), el('button', { type: 'button', class: 'btn', onclick: () => { alert(''); $('#msg').focus(); } }, 'Entendi'))] : []));
}
function renderFiles() {
  const files = current() ? draft().files : [];
  $('#count').textContent = files.length ? files.length + ' de 20 anexos' : '';
  if (!files.length) { $('#attWrap').replaceChildren(); return; }
  $('#attWrap').replaceChildren(el('div', { class: 'atth' }, 'Anexos: imagem até 16 MiB, até 20 arquivos'), el('ul', { class: 'att', 'aria-label': 'Anexos da mensagem' }, files.map((file) => {
    const words = { sending: ['◐ enviando', 'work'], ready: ['✓ pronto', 'acc'], error: ['× erro', 'need'] };
    const [word, cls] = words[file.state];
    const session = current();
    const d = draft();
    return el('li', {}, el('div', { class: 'ai' }, el('div', { class: 'n1' }, el('span', { class: 'nn' }, file.name), el('span', { class: 'sz' }, fmtSize(file.size))), el('div', { class: 'n2' }, el('span', { class: cls }, word), file.state === 'sending' && el('progress', { 'aria-label': 'Enviando ' + file.name }), file.error && el('span', { class: 'need' }, file.error))), el('div', { class: 'ab' },
      file.state === 'error' && file.retry && el('button', { class: 'ib', type: 'button', onclick: () => stage(session, d, file) }, 'Tentar de novo'),
      el('button', { class: 'ib x', type: 'button', 'aria-label': 'Remover ' + file.name, onclick: () => { if (S.busy) return; d.files = d.files.filter((f) => f !== file); renderFiles(); updateSend(); ($('#attWrap .x') || $('#msg')).focus(); } }, '×')));
  })));
}
function base64(blob) {
  return new Promise((resolve, reject) => { const reader = new FileReader(); reader.onload = () => resolve(String(reader.result).split(',')[1]); reader.onerror = () => reject(new Error('Não foi possível ler o arquivo.')); reader.readAsDataURL(blob); });
}
async function stage(session, d, file) {
  if (S.busy) return;
  file.state = 'sending'; file.error = '';
  if (session.id === S.selected) { renderFiles(); updateSend(); }
  try {
    const result = await rpc('attachment.stage', { message_id: d.messageId, name: file.name, data_base64: await base64(file.blob), workspace_id: session.workspaceId, ...(session.agentKind ? { agent: session.agentKind } : {}) });
    if (!result.attachment?.paste_text) throw new Error('Resposta sem caminho do anexo');
    file.paste = result.attachment.paste_text; file.state = 'ready';
  } catch (error) {
    file.state = 'error'; file.retry = true;
    file.error = error.status === 403 ? 'O servidor não aceita attachment.stage nesta versão (método bloqueado).' : error.status === 413 ? 'O servidor recusou o tamanho da requisição.' : error.status === 401 ? 'Token inválido. Valide o token e tente de novo.' : 'Falha no envio: ' + error.message;
  }
  if (session.id === S.selected) { renderFiles(); updateSend(); }
}
function addFiles(list) {
  if (!current() || S.ui !== 'normal' || S.busy) return;
  const session = current(); const d = draft(); const originals = [...list];
  const plan = planAttachments(originals, d.files.length);
  plan.accepted.forEach((item, i) => {
    const file = { name: item.name, size: item.size, blob: originals[i], state: item.error ? 'error' : 'sending', error: item.error, retry: false };
    d.files.push(file);
    if (!item.error) stage(session, d, file);
  });
  alert(overflowMessage(plan.overflow)); renderFiles(); updateSend();
}
function addPath(raw) {
  if (!current() || S.busy) return;
  const inside = relativeInside(raw, current().root) !== null;
  draft().paths.push({ id: ++S.sequence, raw, inside, mode: inside && !S.settings.absolute ? 'rel' : 'abs', prefix: S.settings.prefix, quote: S.settings.quote, open: false });
  renderPaths(); updateSend();
}
function renderPaths() {
  const paths = current() ? draft().paths : [];
  $('#paths').replaceChildren(...paths.map((path) => {
    const result = pathText(path); const shown = result.ok ? result.text : result.error;
    const editId = 'pe' + path.id;
    const refreshPath = () => { updateSend(); const box = document.getElementById('pc' + path.id); box.querySelector('code').textContent = pathText(path).text || pathText(path).error; const out = box.querySelector('output'); if (out) out.textContent = pathText(path).text || pathText(path).error; };
    const editor = path.open && el('div', { class: 'pe', id: editId }, el('fieldset', {}, el('legend', {}, 'Forma do caminho'), ['rel', 'abs'].map((mode) => el('label', {}, el('input', { type: 'radio', name: 'mode' + path.id, value: mode, checked: mode === path.mode, disabled: mode === 'rel' && !path.inside, onchange: () => { path.mode = mode; refreshPath(); } }), mode === 'rel' ? ' Relativo ao workspace' : ' Absoluto'))),
      !path.inside && el('div', { class: 'note' }, 'Fora do workspace: só o caminho absoluto é possível.'),
      el('div', { class: 'fld' }, el('label', { for: 'pp' + path.id }, 'Prefixo'), el('input', { id: 'pp' + path.id, type: 'text', value: path.prefix, maxlength: '8', oninput: (e) => { path.prefix = e.target.value.replace(/[\s\u0000-\u001f\u007f]/g, ''); e.target.value = path.prefix; refreshPath(); } }),
        el('label', {}, el('input', { type: 'checkbox', checked: path.quote, onchange: (e) => { path.quote = e.target.checked; refreshPath(); } }), ' Entre aspas')),
      el('output', { 'aria-live': 'polite' }, shown));
    return el('div', { class: 'pc', id: 'pc' + path.id }, el('div', { class: 'ph' }, el('div', { class: 'pr' }, el('span', { class: 'muted' }, 'Caminho, entra na mensagem como'), el('br'), el('code', {}, shown)),
      el('button', { class: 'ib', type: 'button', 'aria-controls': editId, 'aria-expanded': String(path.open), onclick: () => { path.open = !path.open; renderPaths(); document.querySelector('#pc' + path.id + ' .ib').focus(); } }, path.open ? 'Fechar' : 'Editar'),
      el('button', { class: 'ib x', type: 'button', 'aria-label': 'Remover caminho ' + path.raw, onclick: () => { if (S.busy) return; draft().paths = draft().paths.filter((p) => p !== path); renderPaths(); updateSend(); $('#msg').focus(); } }, '×')), editor);
  }));
}
function render() {
  $('#conn').hidden = S.ui !== 'connection';
  renderList(); renderChat();
  // Não destrua controles sob o foco durante o polling.
  if (S.tab === 'queue' || !$('#tp').contains(document.activeElement)) renderPanel();
  if (current() && $('#msg').dataset.for !== S.selected) { $('#msg').dataset.for = S.selected; $('#msg').value = draft().text; alert(''); }
  if (!current()) { $('#msg').dataset.for = ''; $('#msg').value = ''; }
  if (!$('#attWrap').contains(document.activeElement)) renderFiles();
  if (!$('#paths').contains(document.activeElement)) renderPaths();
  updateSend();
}
async function send() {
  const why = reason();
  if (why) { flash(why); return; }
  const session = current(); const d = draft(); const text = fullText();
  S.busy = true; updateSend();
  try {
    await rpc('agent.prompt', { target: session.id, text });
    const sent = S.sent.get(session.id) || []; sent.push(text); S.sent.set(session.id, sent);
    d.text = ''; d.files = []; d.paths = []; d.messageId = makeMessageId(Math.random);
    try { localStorage.removeItem('mercury-draft:' + session.id); } catch (_) {}
    if (S.selected === session.id) { $('#msg').value = ''; alert(''); renderFeed(); renderFiles(); renderPaths(); flash('Mensagem enviada.'); }
  } catch (error) {
    if (error.status === 401) { S.ui = 'token'; setView('chat'); render(); }
    else alert('Falha ao enviar: ' + error.message + '. O rascunho continua aqui. Se a conexão caiu após o envio, confira a saída antes de tentar novamente.');
  } finally { S.busy = false; updateSend(); }
}
let queueReadSequence = 0;
async function readQueues() {
  const sequence = ++queueReadSequence;
  try {
    const result = await rpc('queue.list');
    if (sequence !== queueReadSequence) return;
    if (!Array.isArray(result.queues)) throw new Error('Resposta sem filas');
    S.queues = result.queues; S.queueError = '';
  } catch (error) {
    if (sequence !== queueReadSequence) return;
    S.queueError = 'Não foi possível atualizar a fila. Os dados podem estar velhos.';
    if (error.status === 401) throw error;
  }
}
function renderQueue() {
  const focus = document.activeElement;
  const focusedQueue = focus?.closest('[data-queue-id]')?.dataset.queueId;
  const focusedAction = focus?.dataset.queueAction;
  const focusedItem = focus?.dataset.queueItem;
  const session = current();
  const queues = S.queues.filter(q => q.pane_id === session?.id);
  $('#tp').replaceChildren(el('h2', {}, 'Fila de mensagens'),
    el('p', { class: 'fine' }, 'Só texto digitado. Enfileirar é separado de Enviar. Em memória: reiniciar o servidor descarta a fila. Submissão não significa conclusão do turno.'),
    ...[S.queueError, S.queueActionError].filter(Boolean).map(text => el('p', { role: 'alert', class: 'need' }, text)),
    ...(!queues.length ? [el('p', { class: 'muted' }, 'Nenhuma mensagem enfileirada nesta sessão.')] : []),
    ...queues.map(q => el('section', { class: 'queue', 'data-queue-id': q.id },
      el('h3', {}, q.paused ? 'Fila pausada' : 'Fila ativa'),
      el('p', { class: 'fine' }, 'Destino fixo: ', q.pane_id, ' / ', q.terminal_id,
        q.terminal_id !== session?.terminalId ? ' (terminal anterior)' : ''),
      el('button', { type: 'button', class: 'btn', disabled: queueControlsDisabled({ queueBusy: S.queueBusy, queueReadError: S.queueError, ui: S.ui }),
        'data-queue-action': q.paused ? 'resume' : 'pause', onclick: () => queueAction(q.paused ? 'resume' : 'pause', q.id) }, q.paused ? 'Retomar fila' : 'Pausar fila'),
      el('ol', {}, q.items.map(item => el('li', {},
        el('strong', {}, queueItemState(item.state).label),
        el('p', { class: 'fine' }, item.id, ' · ', new Date(item.created_at_ms).toLocaleString()),
        item.text && el('p', { class: 'queue-text' }, item.text),
        queueItemState(item.state).cancellable && el('button', { type: 'button', class: 'btn', disabled: queueControlsDisabled({ queueBusy: S.queueBusy, queueReadError: S.queueError, ui: S.ui }),
          'data-queue-action': 'cancel', 'data-queue-item': item.id, onclick: () => queueAction('cancel', q.id, item.id) }, 'Cancelar mensagem')))))));
  if (focusedQueue) [...$('#tp').querySelectorAll('[data-queue-action]')].find(b =>
    b.closest('[data-queue-id]').dataset.queueId === focusedQueue && b.dataset.queueAction === focusedAction && b.dataset.queueItem === focusedItem)?.focus();
}
async function queueAction(action, queueId, itemId) {
  if (queueControlsDisabled({ queueBusy: S.queueBusy, queueReadError: S.queueError, ui: S.ui })) return;
  S.queueBusy = true; S.queueActionError = ''; renderPanel();
  try {
    await rpc('queue.' + action, { queue_id: queueId, ...(itemId ? { item_id: itemId } : {}) });
    await readQueues();
  } catch (error) {
    S.queueActionError = 'Falha ao alterar fila: ' + error.message + '. Confira o estado antes de tentar novamente.';
    if (error.status === 401) { S.ui = 'token'; setView('chat'); render(); }
  } finally { S.queueBusy = false; renderPanel(); }
}
async function enqueue() {
  const why = reason();
  if (why) { flash(why); return; }
  if (!current().terminalId || draft().files.length || draft().paths.length) {
    flash('A fila aceita somente texto digitado, sem anexos ou caminhos adicionados.'); return;
  }
  const session = current(); const d = draft();
  const params = queueRequest(session, $('#msg').value);
  S.busy = true; updateSend();
  try {
    const result = await rpc('queue.enqueue', params);
    if (!result.queues?.some(q => q.pane_id === params.target && q.terminal_id === params.expected_terminal_id)) throw new Error('Resposta sem confirmação do destino');
    d.text = ''; d.messageId = makeMessageId(Math.random);
    if (S.selected === session.id) { $('#msg').value = ''; alert(''); flash('Mensagem enfileirada. Consulte a aba Fila.'); }
    await readQueues();
    renderPanel();
  } catch (error) {
    if (error.status === 401) { S.ui = 'token'; setView('chat'); render(); }
    else alert('Falha ao enfileirar: ' + error.message + '. O rascunho continua aqui. Confira a fila antes de tentar novamente; não há reenvio automático.');
  } finally { S.busy = false; updateSend(); }
}
async function copy() {
  if (!current() || S.ui === 'token') return;
  const text = fullText();
  if (!text.trim()) { flash('Nada para copiar: o rascunho está vazio.'); return; }
  try { await navigator.clipboard.writeText(text); flash('Rascunho copiado. Cole onde quiser.'); return; } catch (_) {}
  const area = el('textarea', { class: 'sr', tabindex: '-1' }); area.value = text; document.body.append(area); area.select();
  let ok = false; try { ok = document.execCommand('copy'); } catch (_) {} area.remove();
  flash(ok ? 'Rascunho copiado. Cole onde quiser.' : 'Não foi possível copiar. Selecione o texto e copie manualmente.');
}
$('#rows').onclick = (e) => { const row = e.target.closest('.row'); if (!row || S.busy) return; save(); S.selected = row.dataset.id; setView('chat'); render(); readOutput(); acknowledgeDisplayed(); };
$('#rows').onkeydown = (e) => { if (!['ArrowUp', 'ArrowDown'].includes(e.key)) return; const rows = $$('.row'); const i = rows.indexOf(document.activeElement); if (i < 0) return; e.preventDefault(); rows[Math.max(0, Math.min(rows.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)))].focus(); };
$('.mnav').onclick = (e) => { const b = e.target.closest('button'); if (b) setView(b.dataset.view); };
$('#tabs').onclick = (e) => { const tab = e.target.closest('.tab'); if (tab) { S.tab = tab.dataset.tab; renderPanel(); } };
$('#tabs').onkeydown = (e) => {
  if (!['ArrowRight', 'ArrowLeft', 'Home', 'End'].includes(e.key)) return;
  e.preventDefault();
  const tabs = $$('#tabs .tab'); const index = tabs.findIndex(tab => tab.dataset.tab === S.tab);
  const next = e.key === 'Home' ? 0 : e.key === 'End' ? tabs.length - 1 : (index + (e.key === 'ArrowRight' ? 1 : -1) + tabs.length) % tabs.length;
  S.tab = tabs[next].dataset.tab; renderPanel(); tabs[next].focus();
};
$('#tp').onchange = (e) => { if (e.target.name === 'mode') S.settings.absolute = e.target.value === 'abs'; if (e.target.id === 'setQuote') S.settings.quote = e.target.checked; };
$('#tp').oninput = (e) => { if (e.target.id !== 'setPrefix') return; if (/[\s\u0000-\u001f\u007f]/.test(e.target.value)) { $('#setNote').textContent = 'Prefixo: até 8 caracteres, sem espaço ou controle.'; return; } S.settings.prefix = e.target.value; $('#setNote').textContent = 'Salvo para este navegador nesta execução.'; };
$('#retry').onclick = () => { $('#connNote').textContent = 'Tentando conectar…'; refresh(); };
$('#attach').onclick = () => { if ($('#attach').getAttribute('aria-disabled') !== 'true') $('#file').click(); };
$('#file').onchange = (e) => { addFiles(e.target.files); e.target.value = ''; };
$('#dictate').onclick = () => flash('Ditado indisponível na IDE: ditado disponível na TUI (prefix+shift+v) nesta versão.');
$('#copy').onclick = copy;
$('#enqueue').onclick = () => enqueue();
$('#send').onclick = (e) => { e.preventDefault(); send(); };
$('#composer').onsubmit = (e) => e.preventDefault();
$('#msg').oninput = () => { save(); updateSend(); };
$('#msg').onkeydown = (e) => { if (e.key === 'Enter' && (e.ctrlKey || e.metaKey) && !e.isComposing) { e.preventDefault(); send(); } };
$('#msg').onpaste = (e) => {
  if (!e.clipboardData || !current()) return;
  if (e.clipboardData.files.length) { e.preventDefault(); addFiles(e.clipboardData.files); return; }
  const path = normalizePastedPath(e.clipboardData.getData('text'));
  if (path) { e.preventDefault(); addPath(path); }
};
for (const type of ['dragenter', 'dragover']) $('#composer').addEventListener(type, (e) => { if ([...(e.dataTransfer?.types || [])].includes('Files')) { e.preventDefault(); $('#composer').classList.add('drop'); } });
for (const type of ['dragleave', 'drop']) $('#composer').addEventListener(type, () => $('#composer').classList.remove('drop'));
$('#composer').addEventListener('drop', (e) => { if (e.dataTransfer?.files.length) { e.preventDefault(); addFiles(e.dataTransfer.files); } });
setView('list'); render(); refresh(); events();
// Polling também reconcilia eventos perdidos e servidores sem assinatura SSE.
setInterval(refresh, 3000);
