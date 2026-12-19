// Captures the README screenshots of the web IDE against an isolated debug server with
// synthetic sessions (fictional names, no provider). macOS + Chrome. Needs target/debug/mercury.
// The main shots are in English (the IDE default); one extra shot, ide-desktop-pt-br, switches
// the header picker to PT-BR (same effect as opening the URL with ?lang=pt-BR).
// Usage: node scripts/capture_ide_screens.mjs [output-dir]   (default: assets/mercury)
import { spawn } from 'node:child_process';
import { mkdtemp, mkdir, writeFile, readFile, rm } from 'node:fs/promises';
import { createConnection } from 'node:net';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
const repo = fileURLToPath(new URL('../', import.meta.url));
const out = process.argv[2] || join(repo, 'assets/mercury');
const scratch = '/tmp/mercury-ide-shots';
await mkdir(out, { recursive: true });
await mkdir(scratch, { recursive: true });
const base = await mkdtemp(join(scratch, 'iso-'));
const demo = '/tmp/mercury-demo';
const sock = scratch + '/m' + process.pid + '.sock';
const binary = process.env.MERCURY_BIN || join(repo, 'target/debug/mercury');
const env = { PATH: '/usr/bin:/bin:/usr/sbin:/sbin', TERM: 'xterm-256color', HOME: base, XDG_CONFIG_HOME: base+'/config', XDG_DATA_HOME: base+'/data', XDG_CACHE_HOME: base+'/cache', XDG_RUNTIME_DIR: base+'/run', MERCURY_SOCKET_PATH: sock, MERCURY_CLIENT_SOCKET_PATH: scratch + '/c' + process.pid + '.sock', SHELL: '/bin/sh', CLAUDE_CONFIG_DIR: base+'/claude', CODEX_HOME: base+'/codex', TMPDIR: base+'/tmp', PS1: '$ ' };
await mkdir(base+'/tmp', { recursive: true });
for (const name of ['mercury-dev', 'mercury']) {
  await mkdir(base+'/config/'+name, { recursive: true });
  await writeFile(base+'/config/'+name+'/config.toml', 'onboarding = false\n[learn]\nenabled = false\n[knowledge]\nenabled = false\n[session]\nauto_install_agent_integrations = false\n');
}
const children = []; const logs = [];
function start(command, args) {
  const c = spawn(command, args, { env, stdio: ['ignore', 'pipe', 'pipe'] }); children.push(c);
  c.stdout.on('data', d => logs.push(String(d))); c.stderr.on('data', d => logs.push(String(d))); return c;
}
function call(method, params = {}) {
  return new Promise((resolve, reject) => { const s = createConnection(sock); let data = ''; s.on('error', reject);
    s.on('connect', () => s.write(JSON.stringify({ id: 'x', method, params }) + '\n'));
    s.on('data', ch => { data += ch; if (data.includes('\n')) { s.destroy(); resolve(JSON.parse(data.split('\n')[0])); } });
    s.setTimeout(10000, () => { s.destroy(); reject(Error('socket timeout')); }); });
}
const sleep = ms => new Promise(r => setTimeout(r, ms));
async function until(fn) { let last; for (let i = 0; i < 100; i++) { try { const v = await fn(); if (v) return v; } catch (e) { last = e; } await sleep(100); } throw last || Error('wait timeout'); }
let ws;
try {
  start(binary, ['server']);
  await until(async () => (await call('ping')).result);
  const sessions = [
    ['acme-api', 'blocked', 'claude', 'I need your confirmation to run migration 0042 on staging.', 'Preciso da sua confirmação para rodar a migração 0042 em staging.'],
    ['billing-web', 'blocked', 'codex', 'Can I remove the old currency fallback? Waiting for your decision.', 'Posso remover o fallback de moeda antiga? Aguardando sua decisão.'],
    ['docs-site', 'idle', 'claude', 'Install guide reviewed. 14 links checked, none broken.', 'Guia de instalação revisado. 14 links verificados, nenhum quebrado.'],
    ['infra-tools', 'idle', 'codex', 'Backup module tests passed (38 ok, 0 failures).', 'Testes do módulo de backup passaram (38 ok, 0 falhas).'],
    ['mobile-app', 'working', 'claude', 'Updating the login and sign-up screens...', 'Atualizando as telas de login e cadastro...'],
    ['data-pipeline', 'working', 'codex', 'Reprocessing yesterday\'s batch (62%).', 'Reprocessando o lote de ontem (62%).'],
  ];
  const panes = {}; const workspaces = {};
  for (const [name, state, agent, line, linePt] of sessions) {
    await mkdir(demo + '/' + name + '/src/handlers', { recursive: true });
    const created = await call('workspace.create', { cwd: demo + '/' + name, label: name });
    const pane = created.result.root_pane.pane_id; panes[name] = pane; workspaces[name] = created.result.workspace?.workspace_id;
    const p = { pane_id: pane, source: 'test', agent, state: 'working', seq: 1 };
    console.log(name, JSON.stringify(await call('pane.report_agent', p)).slice(0, 80));
    if (state !== 'working') await call('pane.report_agent', { ...p, state, seq: 2 });
    await sleep(1500);
    await call('pane.send_text', { pane_id: pane, text: `PS1='$ '\n` }); await sleep(600);
    await writeFile(demo + '/' + name + '.txt', line + '\n'); await writeFile(demo + '/' + name + '.pt.txt', linePt + '\n');
    await call('pane.send_text', { pane_id: pane, text: `clear;cat ${demo}/${name}.txt\n` });
  }
  const ide = start(binary, ['ide']);
  const url = await new Promise((resolve, reject) => { let t = ''; ide.stdout.on('data', d => { t += d; const m = t.match(/http:\/\/127\.0\.0\.1:\d+\/[^\s]*/); if (m) resolve(m[0]); }); setTimeout(() => reject(Error('no url')), 10000); });
  const chrome = process.env.CHROME_BIN || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
  start(chrome, ['--headless=new', '--disable-gpu', '--password-store=basic', '--use-mock-keychain', '--no-first-run', '--no-default-browser-check', '--disable-background-networking', '--hide-scrollbars', '--remote-debugging-port=0', '--user-data-dir=' + base + '/chrome', 'about:blank']);
  const port = await until(async () => Number((await readFile(base + '/chrome/DevToolsActivePort', 'utf8')).split('\n')[0]));
  const targets = await (await fetch('http://127.0.0.1:' + port + '/json')).json();
  ws = new WebSocket(targets.find(t => t.type === 'page').webSocketDebuggerUrl); await new Promise((r, j) => { ws.onopen = r; ws.onerror = j; });
  let id = 0; const pending = new Map();
  ws.onmessage = e => { const m = JSON.parse(e.data); if (m.id) { const p = pending.get(m.id); pending.delete(m.id); m.error ? p?.reject(Error(JSON.stringify(m.error))) : p?.resolve(m.result); } };
  const cmd = (method, params = {}) => new Promise((resolve, reject) => { const n = ++id; pending.set(n, { resolve, reject }); ws.send(JSON.stringify({ id: n, method, params })); });
  const ev = async expr => { const r = await cmd('Runtime.evaluate', { expression: expr, returnByValue: true, awaitPromise: true }); if (r.exceptionDetails) throw Error(JSON.stringify(r.exceptionDetails)); return r.result.value; };
  const shot = async (name, w, h, scale, mobile) => {
    await cmd('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: scale, mobile: !!mobile });
    await sleep(600);
    const r = await cmd('Page.captureScreenshot', { format: 'png' });
    await writeFile(out + '/' + name + '.png', Buffer.from(r.data, 'base64')); console.log('shot', name);
  };
  await cmd('Page.enable'); await cmd('Runtime.enable');
  await cmd('Emulation.setDeviceMetricsOverride', { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
  await cmd('Page.navigate', { url });
  await until(() => ev(`document.querySelectorAll('#rows .row').length===6`));
  // Cosmetic only: show a neutral workspace root instead of the temporary demo directory.
  await ev(`(() => { const fix = () => { const w = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT); let n; while ((n = w.nextNode())) { const t = n.nodeValue.replace(/(\\/private)?\\/tmp\\/mercury-demo/g, '/workspace'); if (t !== n.nodeValue) n.nodeValue = t; } }; fix(); new MutationObserver(fix).observe(document.body, { subtree: true, childList: true, characterData: true }); })()`);
  await sleep(1200);
  // Select a "needs you" session; keep unseen completions unopened.
  await ev(`document.querySelector('.row[data-id="${panes['acme-api']}"]').click()`);
  await sleep(1500);
  await ev(`document.querySelector('#tab-info').click()`);
  console.log('state', await ev(`document.querySelector('#sum').innerText + ' | ' + document.querySelector('#ch').innerText`));
  await shot('ide-desktop', 1440, 900, 1);
  // Queue items (real queue API, synthetic working agent), then composer with attachment + path.
  const wp = panes['mobile-app'];
  const snap = (await call('session.snapshot')).result.snapshot;
  await ev(`document.querySelector('.row[data-id="${wp}"]').click()`);
  await sleep(800);
  const setDraft = t => ev(`(() => { const m = document.querySelector('#msg'); m.value = ${JSON.stringify(t)}; m.dispatchEvent(new Event('input')); })()`);
  for (const t of ['After login, adjust the sign-up layout on small screens.', 'Run the test suite and summarize the failures.']) {
    await setDraft(t); await ev(`document.querySelector('#enqueue').click()`); await sleep(900);
  }
  const png = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aWQAAAABJRU5ErkJggg==';
  await setDraft('Compare with the attached screen and follow the plan.');
  await ev(`(() => { const input = document.querySelector('#file'); const t = new DataTransfer(); t.items.add(new File([Uint8Array.from(atob('${png}'), c => c.charCodeAt(0))], 'signup-screen.png', { type: 'image/png' })); input.files = t.files; input.dispatchEvent(new Event('change')); })()`);
  await until(() => ev(`document.querySelector('#attWrap .n2')?.textContent.includes('ready')`));
  await ev(`(() => { const msg = document.querySelector('#msg'); const t = new DataTransfer(); t.setData('text/plain', ${JSON.stringify(demo + '/mobile-app/src/handlers/signup.rs')}); msg.dispatchEvent(new ClipboardEvent('paste', { clipboardData: t, bubbles: true, cancelable: true })); })()`);
  await ev(`document.querySelector('#tab-queue').click()`);
  await sleep(2500);
  console.log('composer', await ev(`document.querySelector('#paths').innerText + ' | ' + document.querySelector('#tp').innerText.slice(0,300)`));
  await ev(`document.querySelector('#msg').blur()`);
  await shot('ide-composer', 1440, 900, 1);
  // Mobile list (390x844).
  await ev(`document.querySelector('.mnav [data-view="list"]').click()`);
  await shot('ide-mobile', 390, 844, 2, true);
  console.log('overflow', await ev(`Math.max(0, document.documentElement.scrollWidth - innerWidth)`));
  // Extra PT-BR shot: terminal text in Portuguese, picker switched to PT-BR.
  for (const name of Object.keys(panes)) await call('pane.send_text', { pane_id: panes[name], text: `clear;cat ${demo}/${name}.pt.txt\n` });
  await ev(`document.querySelector('#langPt').click()`);
  console.log('lang', await ev(`document.documentElement.lang + ' ' + [...document.querySelectorAll('.langsw button')].map(b => b.textContent + ':' + b.getAttribute('aria-pressed')).join(',')`));
  await cmd('Emulation.setDeviceMetricsOverride', { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
  await sleep(600);
  await ev(`document.querySelector('.row[data-id="${panes['acme-api']}"]').click()`);
  await sleep(2000);
  await ev(`document.querySelector('#tab-info').click()`);
  await shot('ide-desktop-pt-br', 1440, 900, 1);
} catch (e) { console.error(e); console.error(logs.join('').replace(/([?&#](?:token|t)=)[A-Za-z0-9_-]+/g, '$1REDACTED').slice(-1500)); process.exitCode = 1; }
finally { ws?.close(); for (const c of children.reverse()) c.kill('SIGTERM'); await sleep(500); for (const c of children) c.kill('SIGKILL'); await rm(base, { recursive: true, force: true }); await rm(sock, { force: true }); await rm(env.MERCURY_CLIENT_SOCKET_PATH, { force: true }); await rm(demo, { recursive: true, force: true }); }
