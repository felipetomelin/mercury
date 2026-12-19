import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import vm from 'node:vm';
const source = (await readFile(new URL('../app.js', import.meta.url), 'utf8')).split('const $ =')[1].split('async function rpc(')[0];
function page(hash = '', stored = null, blocked = false) {
  const values = new Map(stored ? [['mercury-ide-token', stored]] : []);
  const requests = []; const replacements = [];
  const context = vm.createContext({ URLSearchParams, location: { hash, pathname: '/', search: '' }, history: { replaceState: (...args) => replacements.push(args) }, sessionStorage: { getItem: k => { if (blocked) throw Error('blocked'); return values.get(k); }, setItem: (k,v) => { if (blocked) throw Error('blocked'); values.set(k,v); } }, fetch: async (...args) => { requests.push(args); return {ok:true}; }, document: {} });
  vm.runInContext('const $ =' + source, context);
  return { context, values, requests, replacements, request: path => vm.runInContext(`api(${JSON.stringify(path)})`, context) };
}
test('fragment bootstrap is removed and sent only as explicit Bearer, never cookies', async () => {
  const p = page('#t=SYNTHETIC', 'OLD');
  assert.equal(p.values.get('mercury-ide-token'), 'SYNTHETIC');
  assert.equal(p.replacements.length, 1);
  assert.equal(p.replacements[0][2], '/');
  for (const path of ['/api/rpc', '/api/attention', '/api/events']) {
    await p.request(path);
    const [url, options] = p.requests.at(-1);
    assert.equal(url, path);
    assert.equal(options.headers.Authorization, 'Bearer SYNTHETIC');
    assert.equal(options.headers['X-Mercury-IDE'], '1');
    assert.equal(options.credentials, 'omit');
  }
});
test('reload uses tab storage; independent tab has no token', async () => {
  const reload = page('', 'SYNTHETIC'); await reload.request('/api/attention');
  assert.equal(reload.requests[0][1].headers.Authorization, 'Bearer SYNTHETIC');
  const fresh = page(); await fresh.request('/api/attention');
  assert.equal(fresh.requests[0][1].headers.Authorization, undefined);
});
test('blocked storage keeps fragment token in memory and clears the URL', async () => {
  const p = page('#t=SYNTHETIC', null, true); await p.request('/api/events');
  assert.equal(p.replacements.length, 1);
  assert.equal(p.requests[0][1].headers.Authorization, 'Bearer SYNTHETIC');
});
