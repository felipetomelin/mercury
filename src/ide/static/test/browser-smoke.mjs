// macOS Chrome real + mercury server/ide reais. Hooks de pi são sintéticos,
// sem executar provedores. Rodar explicitamente, fora de node --test.
import { spawn } from 'node:child_process';
import { mkdtemp, mkdir, writeFile, readFile, rm } from 'node:fs/promises';
import { createConnection } from 'node:net';
import { createServer } from 'node:http';
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';
import { join } from 'node:path';
const root = fileURLToPath(new URL('../../../../', import.meta.url));
const scratch = process.env.MERCURY_SMOKE_TMP || join(root, '.cache', 'ide-smoke');
await mkdir(scratch, { recursive: true });
const base = await mkdtemp(join(scratch, 'isolated-'));
const sock = join(scratch, 'mui-' + process.pid + '.sock');
const binary = process.env.MERCURY_BIN || join(root, 'target/debug/mercury');
const env = { PATH: '/usr/bin:/bin:/usr/sbin:/sbin', TERM: 'xterm-256color', HOME: base, XDG_CONFIG_HOME: base+'/config', XDG_DATA_HOME: base+'/data', XDG_CACHE_HOME: base+'/cache', XDG_RUNTIME_DIR: base+'/run', MERCURY_SOCKET_PATH: sock, MERCURY_CLIENT_SOCKET_PATH: join(scratch, 'muic-'+process.pid+'.sock'), SHELL: '/bin/sh', CLAUDE_CONFIG_DIR: base+'/claude', CODEX_HOME: base+'/codex', TMPDIR: base+'/tmp' };
for (const key of ['HERMES_HOME','MERCURY_SESSION','MERCURY_ENV']) delete env[key];
await mkdir(base+'/config/mercury-dev', { recursive:true });
await mkdir(base+'/tmp', { recursive:true });
for (const name of ['mercury-dev', 'mercury']) {
 await mkdir(base+'/config/'+name, { recursive:true });
 await writeFile(base+'/config/'+name+'/config.toml', 'onboarding = false\n[learn]\nenabled = false\n[knowledge]\nenabled = false\n[session]\nauto_install_agent_integrations = false\n');
}
const children = [];
const logs = [];
const redact = text => String(text).replace(/([?&#](?:token|t)=)[A-Za-z0-9_-]+/g, '$1REDACTED').replace(/Bearer [A-Za-z0-9_-]+/g, 'Bearer REDACTED');
function start(command,args,options={}) {
 const child=spawn(command,args,{env,stdio:['ignore','pipe','pipe'],...options}); children.push(child);
 child.stdout.on('data', d=>logs.push(redact(d))); child.stderr.on('data',d=>logs.push(redact(d))); return child;
}
function socketCall(method,params={}) {
 return new Promise((resolve,reject)=>{const s=createConnection(sock);let data='';s.on('error',reject);s.on('connect',()=>s.write(JSON.stringify({id:'smoke',method,params})+'\n'));s.on('data', chunk=>{ data+=chunk; if(data.includes('\n')) { s.destroy(); resolve(JSON.parse(data.split('\n')[0])); }});s.setTimeout(10000,()=>{s.destroy();reject(Error('socket timeout'));});});
}
async function until(fn) {let last;for(let i=0;i<100;i++){try {const v=await fn();if(v)return v;}catch(e){last=e;} await new Promise(r=>setTimeout(r,100));}throw last||Error('wait timeout');}
let ws;
try {
 start(binary,['server']);
 await until(async()=>{const r=await socketCall('ping');return r.result;});
 console.log('backend ping OK');
 const snapshot=await socketCall('session.snapshot');
 console.log('snapshot',JSON.stringify(snapshot).slice(0,1000));
 if(!snapshot.result.snapshot.workspaces.length) console.log('workspace created',JSON.stringify(await socketCall('workspace.create',{cwd:base,label:'isolated-smoke'})).slice(0,1000));
 const panes = {};
 for (const state of ['blocked','idle','working']) {
  const created=await socketCall('workspace.create',{cwd:base,label:'smoke-'+state});
  const pane=created.result.root_pane.pane_id; panes[state] = pane;
  const params={pane_id:pane,source:'test',agent:'pi',state:'working',seq:1};
  console.log('synthetic hook working',JSON.stringify(await socketCall('pane.report_agent',params)));
  if(state!=='working') console.log('synthetic hook '+state,JSON.stringify(await socketCall('pane.report_agent',{...params,state,seq:2})));
 }
 const ide=start(binary,['ide']);
 const url=await new Promise((resolve,reject)=>{let text='';ide.stdout.on('data',d=>{text+=d;const match=text.match(/http:\/\/127\.0\.0\.1:\d+\/[^\s]*/);if(match)resolve(match[0]);});setTimeout(()=>reject(Error('no IDE URL '+logs.join('').replace(/([?&#](?:token|t)=)[A-Za-z0-9_-]+/g, '$1REDACTED').slice(-1000))),10000);});
 const origin = new URL(url).origin;
 const token = new URLSearchParams(new URL(url).hash.slice(1)).get("t");
 assert.ok(token); assert.equal(new URL(url).search, "");
 for (const path of ["/", "/app.js", "/lib.js", "/i18n.js", "/style.css"]) {
  const response = await fetch(origin+path); assert.equal(response.status,200); assert.equal(response.headers.get("set-cookie"),null);
 }
 assert.equal((await fetch(origin+"/api/attention")).status,401);
 assert.equal((await fetch(origin+"/api/attention?t="+token)).status,401);
 assert.equal((await fetch(origin+"/api/attention",{headers:{Cookie:"mercury_ide="+token}})).status,401);
 const httpRpc = async (method,params={},authorized=true) => {
  const response = await fetch(origin+"/api/rpc",{method:"POST",headers:{"Content-Type":"application/json",...(authorized?{Authorization:"Bearer "+token}:{Cookie:"mercury_ide="+token,"X-Mercury-IDE":"1"})},body:JSON.stringify({id:"http-smoke",method,params})});
  return {status:response.status, data:response.status===200?await response.json():null};
 };
 assert.equal((await httpRpc("session.snapshot",{},false)).status,401);
 assert.equal((await httpRpc("session.snapshot")).status,200);
 const png = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aWQAAAABJRU5ErkJggg==','base64');
 const attachmentParams = (message,data=png)=>({message_id:message,name:'real.png',data_base64:data.toString('base64')});
 for(let n=1;n<=21;n++) {
  const reply=await httpRpc('attachment.stage',attachmentParams('http_smoke'));
  assert.equal(reply.status,200);
  if(n<=20) {assert.equal(reply.data.result.attachment.staged_in_message,n);assert.deepEqual(await readFile(reply.data.result.attachment.path),png);}
  else assert.equal(reply.data.error.code,'too_many_attachments');
 }
 const boundary=Buffer.alloc(16*1024*1024);png.copy(boundary);
 const accepted=await httpRpc('attachment.stage',attachmentParams('boundary',boundary));
 assert.equal(accepted.status,200);assert.equal(accepted.data.result.attachment.bytes,boundary.length);
 assert.deepEqual(await readFile(accepted.data.result.attachment.path),boundary);
 const oversize=Buffer.concat([boundary,Buffer.from([0])]);
 assert.equal((await httpRpc('attachment.stage',attachmentParams('oversize',oversize))).data.error.code,'attachment_too_large');
 assert.equal((await httpRpc('agent.prompt',{target:'nope',text:'x'.repeat(256*1024)})).status,413);
 // Read the real early HTTP refusal while streaming the oversized envelope.
 // fetch can discard a valid 413 when the bounded server drain closes mid-upload.
 const oversizedEnvelope=JSON.stringify({id:'oversized',method:'attachment.stage',params:{data_base64:'x'.repeat(24*1024*1024)}});
 const oversizedStatus=await new Promise((resolve,reject)=>{
  const address=new URL(origin);const socket=createConnection({host:address.hostname,port:Number(address.port)});
  const bytes=Buffer.from(oversizedEnvelope);let offset=0;let response='';let finished=false;
  const stop=(error,status)=>{if(finished)return;finished=true;socket.destroy();error?reject(error):resolve(status);};
  const pump=()=>{if(finished || offset>=bytes.length)return;const chunk=bytes.subarray(offset,offset+65536);offset+=chunk.length;if(socket.write(chunk))setImmediate(pump);else socket.once('drain',pump);};
  socket.on('connect',()=>{socket.write(`POST /api/rpc HTTP/1.1\r\nHost: ${address.host}\r\nAuthorization: Bearer ${token}\r\nX-Mercury-IDE: 1\r\nContent-Type: application/json\r\nContent-Length: ${bytes.length}\r\nConnection: close\r\n\r\n`);pump();});
  socket.on('data',chunk=>{response+=chunk.toString();const match=response.match(/^HTTP\/1\.1 (\d{3}) /);if(match)stop(null,Number(match[1]));});
  socket.on('error',error=>stop(error));socket.on('end',()=>{if(!finished)stop(Error('missing oversized HTTP status'));});socket.setTimeout(10000,()=>stop(Error('oversized HTTP timeout')));
 });
 assert.equal(oversizedStatus,413);
 console.log('HTTP Bearer auth, public shell, cookie/query refusal, CSRF, PNG bytes, 16MiB boundary, size refusal and 21st server attachment: PASS');
 start(process.env.CHROME_BIN || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',['--headless=new','--disable-gpu','--password-store=basic','--use-mock-keychain','--no-first-run','--no-default-browser-check','--disable-background-networking','--disable-component-update','--remote-debugging-port=0','--user-data-dir='+base+'/chrome','about:blank']);
 const port=await until(async()=>Number((await readFile(base+'/chrome/DevToolsActivePort','utf8')).split('\n')[0]));
 const targets=await (await fetch('http://127.0.0.1:'+port+'/json')).json();
 ws=new WebSocket(targets.find(t=>t.type==='page').webSocketDebuggerUrl);await new Promise((r,j)=>{ws.onopen=r;ws.onerror=j;});
 let id=0; const pending=new Map();const errors=[];const failures=[];const prompts=[];const authRequests=[];
 ws.onmessage=(event)=>{const m=JSON.parse(event.data);if(m.method==='Network.requestWillBeSent' && m.params.request.url.startsWith(origin+'/api/')) authRequests.push(m.params.request);if(m.id){const p=pending.get(m.id);pending.delete(m.id);m.error?p?.reject(Error(JSON.stringify(m.error))):p?.resolve(m.result);} else if(m.method==='Runtime.exceptionThrown')errors.push(m.params.exceptionDetails);else if(m.method==='Log.entryAdded'&&m.params.entry.level==='error')errors.push(m.params.entry);else if(m.method==='Network.responseReceived'&&m.params.response.status>=400)failures.push({url:m.params.response.url,status:m.params.response.status});else if(m.method==='Network.requestWillBeSent'&&m.params.request.postData?.includes('agent.prompt')) prompts.push(m.params.request.postData);};
 const cmd=(method,params={},sessionId)=>new Promise((resolve,reject)=>{const n=++id;const timer=setTimeout(()=>{pending.delete(n);reject(Error('CDP command timed out: '+method));},30000);pending.set(n,{resolve:value=>{clearTimeout(timer);resolve(value);},reject:error=>{clearTimeout(timer);reject(error);}});ws.send(JSON.stringify({id:n,method,params,...(sessionId?{sessionId}:{})}));});
 ws.onclose=()=>{for(const p of pending.values())p.reject(Error('CDP connection closed'));pending.clear();};
 const evaluate=async(expression)=>{const r=await cmd('Runtime.evaluate',{expression,returnByValue:true,awaitPromise:true});if(r.exceptionDetails)throw Error(JSON.stringify(r.exceptionDetails));return r.result.value;};
 await cmd('Runtime.enable');await cmd('Log.enable');await cmd('Network.enable');await cmd('Page.enable');
 await cmd('Page.navigate',{url});
 await new Promise(r=>setTimeout(r,1500));
 const groupTitles=()=>evaluate(`[...document.querySelectorAll('.grp span:first-child')].map(e=>e.textContent)`);
 // Default is English with no saved choice; navigator.language is not consulted.
 assert.equal(await evaluate(`document.documentElement.lang`),'en');
 assert.equal(await evaluate(`localStorage.getItem('mercury-lang')`),null);
 assert.deepEqual(await groupTitles(), ['Needs you','Finished, not seen','Working']);
 assert.equal(await evaluate(`document.querySelector('#send').textContent`),'Send');
 assert.equal(await evaluate(`document.querySelector('#msg').placeholder.startsWith('Write your message')`),true);
 await until(()=>evaluate(`!!document.querySelector('#rows .row') || document.querySelector('#rows .empty')?.textContent.includes('No agent')`));
 await new Promise(r=>setTimeout(r,1000));
 await evaluate(`(() => {const input=document.querySelector('#file');const transfer=new DataTransfer();transfer.items.add(new File([Uint8Array.from(atob('${png.toString('base64')}'),c=>c.charCodeAt(0))],'browser.png',{type:'image/png'}));input.files=transfer.files;input.dispatchEvent(new Event('change'));})()`);
 await until(()=>evaluate(`document.querySelector('#attWrap .n2')?.textContent.includes('ready')`));
 await evaluate(`document.querySelector('#attWrap .x').click()`);
 console.log('real browser PNG upload through Bearer and CSRF: PASS');
 console.log('initial state',await evaluate(`({rows:document.querySelectorAll('.row').length, banner:document.querySelector('#conn').hidden, ch:document.querySelector('#ch').innerText})`));
 // Language selector: visible, accessible, switches live, persists, no console errors.
 const picker=await evaluate(`(() => {const g=document.querySelector('.langsw');const b=[...g.querySelectorAll('button')].map(e=>({id:e.id,text:e.textContent,pressed:e.getAttribute('aria-pressed'),w:e.getBoundingClientRect().width,h:e.getBoundingClientRect().height,visible:e.getClientRects().length>0}));return {role:g.getAttribute('role'),aria:g.getAttribute('aria-label'),b};})()`);
 console.log('language picker',JSON.stringify(picker));
 assert.equal(picker.role,'group');assert.equal(picker.aria,'Language');
 for(const b of picker.b){assert.ok(b.visible&&b.w>=44&&b.h>=44,JSON.stringify(b));}
 assert.deepEqual(picker.b.map(b=>b.pressed),['true','false']);
 await evaluate(`document.querySelector('#langPt').click()`);
 assert.equal(await evaluate(`document.documentElement.lang`),'pt-BR');
 assert.equal(await evaluate(`localStorage.getItem('mercury-lang')`),'pt-BR');
 assert.deepEqual(await groupTitles(), ['Precisa de você','Terminou e não visto','Trabalhando']);
 assert.equal(await evaluate(`document.querySelector('#send').textContent`),'Enviar');
 assert.equal(await evaluate(`document.querySelector('#enqueue').textContent`),'Enfileirar');
 assert.equal(await evaluate(`document.querySelector('#theme').getAttribute('aria-label')`),'Alternar tema claro ou escuro');
 assert.equal(await evaluate(`document.querySelector('.langsw').getAttribute('aria-label')`),'Idioma');
 assert.equal(await evaluate(`document.querySelector('#tab-queue').textContent`),'Fila');
 assert.equal(await evaluate(`document.querySelector('#tab-path').textContent`),'Caminho colado');
 assert.equal(await evaluate(`document.querySelector('#dictate').getAttribute('aria-disabled')`),'true');
 assert.match(await evaluate(`document.querySelector('#voiceNote').textContent`),/ditado disponível na TUI \(prefix\+shift\+v\) nesta versão/);
 assert.equal(await evaluate(`document.querySelector('#msg').placeholder.startsWith('Escreva a mensagem')`),true);
 assert.deepEqual(await evaluate(`[...document.querySelectorAll('.langsw button')].map(b=>b.getAttribute('aria-pressed'))`),['false','true']);
 // Persists after reload (same origin cookie), then switches back without reload.
 await cmd('Page.reload');await new Promise(r=>setTimeout(r,1500));
 await until(()=>evaluate(`!!document.querySelector('#rows .row')`));
 assert.equal(await evaluate(`document.documentElement.lang`),'pt-BR');
 assert.deepEqual(await groupTitles(), ['Precisa de você','Terminou e não visto','Trabalhando']);
 assert.equal(await evaluate(`document.querySelector('#rows .row .l2').textContent.length>0`),true);
 assert.ok((await evaluate(`document.querySelector('#rows').innerText`)).match(/precisa de você|terminou e não visto|trabalhando sozinho/));
 // The stored value is only the language code.
 assert.deepEqual(await evaluate(`Object.keys(localStorage).sort().map(k=>[k,localStorage.getItem(k)]).filter(([k])=>k==='mercury-lang')`),[['mercury-lang','pt-BR']]);
 for(const width of [1440,390]){
  await cmd('Emulation.setDeviceMetricsOverride',{width,height:900,deviceScaleFactor:1,mobile:false});
  const ptMeasure=await evaluate(`(() => {const out=[];for(const view of ['list','chat','detail']){document.querySelector('[data-view="'+view+'"]')?.click();out.push({view,overflow:Math.max(0,document.documentElement.scrollWidth-innerWidth),small:[...document.querySelectorAll('button')].filter(e=>e.getClientRects().length).map(e=>({label:e.innerText||e.ariaLabel,w:e.getBoundingClientRect().width,h:e.getBoundingClientRect().height})).filter(e=>e.w<44||e.h<44)});}return out;})()`);
  console.log('pt-BR viewport',width,JSON.stringify(ptMeasure));for(const m of ptMeasure){assert.equal(m.overflow,0);assert.deepEqual(m.small,[]);}
 }
 await cmd('Emulation.clearDeviceMetricsOverride');
 await evaluate(`document.querySelector('[data-view="list"]')?.click();document.querySelector('#langEn').click()`);
 assert.equal(await evaluate(`document.documentElement.lang`),'en');
 assert.deepEqual(await groupTitles(), ['Needs you','Finished, not seen','Working']);
 assert.equal(await evaluate(`localStorage.getItem('mercury-lang')`),'en');
 // Keyboard focus is visible on the picker and URL ?lang= does not override a saved choice.
 await cmd('Page.bringToFront');
 await evaluate(`document.activeElement?.blur();document.body.focus()`);
 let focusStyle=null;
 for(let i=0;i<30&&!focusStyle;i++){
  await cmd('Input.dispatchKeyEvent',{type:'keyDown',key:'Tab',code:'Tab',windowsVirtualKeyCode:9});
  await cmd('Input.dispatchKeyEvent',{type:'keyUp',key:'Tab',code:'Tab',windowsVirtualKeyCode:9});
  focusStyle=await evaluate(`document.activeElement.id==='langPt'?{style:getComputedStyle(document.activeElement).outlineStyle,width:getComputedStyle(document.activeElement).outlineWidth}:null`);
 }
 console.log('language keyboard focus outline',JSON.stringify(focusStyle));
 assert.ok(focusStyle,'Tab never reached the language button');
 assert.equal(focusStyle.style,'solid');assert.equal(focusStyle.width,'2px');
 await cmd('Page.navigate',{url:origin+'/?lang=pt-BR'});await new Promise(r=>setTimeout(r,1500));
 await until(()=>evaluate(`!!document.querySelector('#rows .row')`));
 assert.equal(await evaluate(`document.documentElement.lang`),'en');
 await evaluate(`localStorage.removeItem('mercury-lang')`);
 await cmd('Page.navigate',{url:origin+'/?lang=fr'});await new Promise(r=>setTimeout(r,1500));
 await until(()=>evaluate(`!!document.querySelector('#rows .row')`));
 assert.equal(await evaluate(`document.documentElement.lang`),'en');
 assert.equal(await evaluate(`localStorage.getItem('mercury-lang')`),null);
 console.log('language selector: default en, click to pt-BR and back, persists across reload, saved choice beats URL, invalid URL ignored, targets >=44px, no overflow 1440/390: PASS');
 await cmd('Page.navigate',{url:origin+'/'});await new Promise(r=>setTimeout(r,1500));
 await until(()=>evaluate(`!!document.querySelector('#rows .row')`));
 await evaluate(`(() => {
  document.querySelector('.mnav [data-view="chat"]').click();
  const msg=document.querySelector('#msg');msg.value='revise antes de enviar';msg.dispatchEvent(new Event('input'));
  const transfer=new DataTransfer();transfer.setData('text/plain',${JSON.stringify(base+'/src/plano de revisão.md')});
  msg.dispatchEvent(new ClipboardEvent('paste',{clipboardData:transfer,bubbles:true,cancelable:true}));
  document.querySelector('#paths [aria-expanded]').click();
  const huge=new Blob([new Uint8Array(16*1024*1024+1)],{type:'image/png'});
  const files=new DataTransfer();for(let i=0;i<21;i++)files.items.add(new File([huge],'large-'+i+'.png',{type:'image/png'}));
  const input=document.querySelector('#file');input.files=files.files;input.dispatchEvent(new Event('change'));
 })()`);
 const composer=await evaluate(`({files:document.querySelectorAll('#attWrap li').length,limit:document.querySelector('#alerts').innerText,path:document.querySelector('#paths code').innerText,blocked:document.querySelector('#send').getAttribute('aria-disabled')})`);
 console.log('composer limits and path',composer);assert.equal(composer.files,20);assert.match(composer.limit,/Limit of 20 files/);assert.equal(composer.path, '@src/plano\\ de\\ revisão.md');assert.equal(composer.blocked,'true');
 for(const width of [1440,390]){
  await cmd('Emulation.setDeviceMetricsOverride',{width,height:900,deviceScaleFactor:1,mobile:false});
  const measure=await evaluate(`(() => {const views=['list','chat','detail']; const out=[];for(const view of views){document.querySelector('[data-view="'+view+'"]')?.click();out.push({view,overflow:Math.max(0,document.documentElement.scrollWidth-innerWidth),columns:getComputedStyle(document.querySelector('#app')).gridTemplateColumns,small:[...document.querySelectorAll('button')].filter(e=>e.getClientRects().length).map(e=>({label:e.innerText||e.ariaLabel,w:e.getBoundingClientRect().width,h:e.getBoundingClientRect().height})).filter(e=>e.w<44||e.h<44)});} return out;})()`);
  console.log('viewport',width,JSON.stringify(measure));for(const m of measure){assert.equal(m.overflow,0);assert.deepEqual(m.small,[]);}
 }
 console.log('console errors',JSON.stringify(errors));console.log('failed responses',JSON.stringify(failures));assert.deepEqual(errors,[]);assert.deepEqual(failures,[]);
 assert.equal(prompts.length,0);
 await cmd('Browser.grantPermissions',{origin:new URL(url).origin,permissions:['clipboardReadWrite','clipboardSanitizedWrite']});
 await cmd('Page.bringToFront');
 const originalClipboard = await evaluate(`navigator.clipboard.readText()`);
 await evaluate(`(() => {document.querySelector('.mnav [data-view="chat"]').click();while(document.querySelector('#attWrap .x'))document.querySelector('#attWrap .x').click();document.querySelector('#copy').click();})()`);
 await until(()=>evaluate(`document.querySelector('#why').textContent.includes('Draft copied')`));
 const copied=await evaluate(`navigator.clipboard.readText()`);assert.equal(copied,'revise antes de enviar @src/plano\\ de\\ revisão.md');
 await evaluate(`navigator.clipboard.writeText(${JSON.stringify(originalClipboard)})`);
 await evaluate(`(() => {const m=document.querySelector('#msg');m.focus();m.setSelectionRange(m.value.length,m.value.length);})()`);
 await cmd('Input.dispatchKeyEvent',{type:'keyDown',key:'Enter',code:'Enter',windowsVirtualKeyCode:13,text:'\r'});
 await cmd('Input.dispatchKeyEvent',{type:'keyUp',key:'Enter',code:'Enter',windowsVirtualKeyCode:13});
 assert.equal(prompts.length,0);assert.ok((await evaluate(`document.querySelector('#msg').value`)).includes('\n'));
 await evaluate(`document.querySelector('#send').click()`);
 await until(()=>evaluate(`document.querySelector('#alerts').textContent.includes('Failed to send')`));
 assert.equal(prompts.length,1);assert.match(await evaluate(`document.querySelector('#msg').value`),/revise antes/);
 await evaluate(`document.querySelector('#msg').focus()`);
 await cmd('Input.dispatchKeyEvent',{type:'keyDown',key:'Enter',code:'Enter',windowsVirtualKeyCode:13,modifiers:2});
 await cmd('Input.dispatchKeyEvent',{type:'keyUp',key:'Enter',code:'Enter',windowsVirtualKeyCode:13,modifiers:2});
 await until(()=>prompts.length===2);
 console.log('clipboard real, Enter newline, explicit button/Ctrl+Enter rejected by blocked synthetic agent, draft retained: PASS');
 // Explicit queue UI, real HTTP/socket backend, synthetic working pi only.
 assert.equal(await evaluate(`!!document.querySelector('#enqueue')`), true);
 await until(()=>evaluate(`!document.querySelector('#msg').disabled`));
 const queuePane = panes.working;
 const staleTarget = await httpRpc('queue.enqueue',{target:queuePane,text:'never enqueue stale target',expected_terminal_id:'replaced-terminal'});
 assert.equal(staleTarget.data.error.code,'queue_target_changed');
 assert.equal((await socketCall('queue.list')).result.queues.length,0);
 await evaluate(`document.querySelector('.row[data-id="${queuePane}"]').click()`);
 const setDraft = async text => evaluate(`(() => {const m=document.querySelector('#msg');m.value=${JSON.stringify(text)};m.dispatchEvent(new Event('input'));})()`);
 await setDraft('queue first');
 await evaluate(`document.querySelector('#enqueue').click()`);
 const queue = await until(async () => (await socketCall('queue.list')).result.queues.find(q=>q.pane_id===queuePane));
 assert.equal(queue.items[0].text,'queue first'); assert.equal(queue.items[0].state,'queued');
 await until(()=>evaluate(`document.querySelector('#msg').value === ''`));
 assert.equal(await evaluate(`Object.keys(localStorage).some(k=>k.startsWith('mercury-draft:'))`),false);
 await evaluate(`document.querySelector('.mnav [data-view="detail"]').click();document.querySelector('#tab-info').click();document.querySelector('#tab-info').dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowRight',bubbles:true}));`);
 assert.equal(await evaluate(`document.querySelector('#tab-queue').getAttribute('aria-selected')`),'true');
 await evaluate(`document.querySelector('#tab-queue').click()`);
 await until(()=>evaluate(`!!document.querySelector('[data-queue-action="pause"]')`));
 // Hold an older real list response across the explicit mutation.
 await evaluate(`(() => {const original=window.fetch;window.holdOneQueueRead=true;window.fetch=async(...args)=>{const response=await original(...args);if(window.holdOneQueueRead && args[1]?.body && JSON.parse(args[1].body).method==='queue.list'){window.holdOneQueueRead=false;window.queueReadHeld=true;await new Promise(resolve=>window.releaseQueueRead=resolve);window.queueReadReleased=true;}return response;};})()`);
 await until(()=>evaluate(`window.queueReadHeld === true`));
 await evaluate(`document.querySelector('[data-queue-action="pause"]').click()`);
 await until(async()=>(await socketCall('queue.list',{queue_id:queue.id})).result.queues[0].paused);
 await until(()=>evaluate(`!!document.querySelector('[data-queue-action="resume"]')`));
 await evaluate(`window.releaseQueueRead()`);
 await until(()=>evaluate(`window.queueReadReleased === true`));
 await new Promise(r=>setTimeout(r,100));
 assert.equal(await evaluate(`!!document.querySelector('[data-queue-action="resume"]')`),true);
 await evaluate(`document.querySelector('.mnav [data-view="chat"]').click()`);
 await setDraft('queue second'); await evaluate(`document.querySelector('#enqueue').click()`);
 await until(async()=>(await socketCall('queue.list',{queue_id:queue.id})).result.queues[0].items.length===2);
 await evaluate(`document.querySelector('.mnav [data-view="detail"]').click()`);
 await until(()=>evaluate(`!!document.querySelector('[data-queue-action="resume"]')`));
 await evaluate(`document.querySelector('[data-queue-action="resume"]').click()`);
 await until(async()=>!(await socketCall('queue.list',{queue_id:queue.id})).result.queues[0].paused);
 await until(()=>evaluate(`document.querySelectorAll('[data-queue-action="cancel"]').length===2`));
 await evaluate(`document.querySelector('[data-queue-action="cancel"]').click()`);
 await until(async()=>(await socketCall('queue.list',{queue_id:queue.id})).result.queues[0].items[0].state==='cancelled');
 assert.equal((await httpRpc('queue.cancel',{queue_id:queue.id,item_id:queue.items[0].id})).data.error.code,'queue_rejected');
 for(const width of [1440,390]) {
  await cmd('Emulation.setDeviceMetricsOverride',{width,height:900,deviceScaleFactor:1,mobile:false});
  const m=await evaluate(`({overflow:Math.max(0,document.documentElement.scrollWidth-innerWidth),small:[...document.querySelectorAll('button')].filter(e=>e.getClientRects().length).filter(e=>e.getBoundingClientRect().width<44||e.getBoundingClientRect().height<44).map(e=>e.textContent)})`);
  assert.equal(m.overflow,0);assert.deepEqual(m.small,[]);
 }
 // An uncertain enqueue failure must retain the draft, without an automatic retry.
 await evaluate(`document.querySelector('.mnav [data-view="chat"]').click()`);
 await setDraft('invalid control\u001b'); await evaluate(`document.querySelector('#enqueue').click()`);
 await until(()=>evaluate(`document.querySelector('#alerts').textContent.includes('Failed to queue')`));
 assert.equal(await evaluate(`document.querySelector('#msg').value`),'invalid control\u001b');
 await new Promise(r=>setTimeout(r,3200));
 assert.equal((await socketCall('queue.list',{queue_id:queue.id})).result.queues[0].items.length,2);
 assert.equal(prompts.length,2);
 assert.deepEqual(errors,[]);assert.deepEqual(failures,[]);
 console.log('queue explicit enqueue, pinned terminal, list, pause/resume, queued-only cancel, failed draft retention, memory-only and responsive controls: PASS');
 // A failed queue action must re-enable the controls at once, not at the next poll.
 await evaluate(`document.querySelector('.mnav [data-view="detail"]').click();document.querySelector('#tab-queue').click()`);
 await until(()=>evaluate(`!!document.querySelector('[data-queue-action="pause"]') && !document.querySelector('[data-queue-action="pause"]').disabled`));
 await evaluate(`(() => {const original=window.fetch;window.failNextQueueAction=true;window.fetch=async(...args)=>{if(window.failNextQueueAction && args[1]?.body && /"queue\\.(pause|resume|cancel)"/.test(args[1].body)){window.failNextQueueAction=false;throw new Error('induced queue failure');}return original(...args);};})()`);
 await evaluate(`document.querySelector('[data-queue-action="pause"]').click()`);
 await until(()=>evaluate(`document.querySelector('#tp').textContent.includes('Failed to change the queue')`));
 assert.equal(await evaluate(`[...document.querySelectorAll('[data-queue-action]')].every(b=>!b.disabled)`),true);
 assert.equal((await socketCall('queue.list',{queue_id:queue.id})).result.queues[0].paused,false);
 await evaluate(`document.querySelector('[data-queue-action="pause"]').click()`);
 await until(async()=>(await socketCall('queue.list',{queue_id:queue.id})).result.queues[0].paused);
 await evaluate(`document.querySelector('[data-queue-action="resume"]') && document.querySelector('[data-queue-action="resume"]').click()`);
 await until(async()=>!(await socketCall('queue.list',{queue_id:queue.id})).result.queues[0].paused);
 console.log('failed queue action re-enables controls before the next poll and a retry works: PASS');
 // Hostile text in queue item, agent name and agent output must stay inert text.
 const hostile='<img src=x onerror="window.__xss=1"><script>window.__xss=1</script><svg onload="window.__xss=1"></svg>';
 const appJs=await (await fetch(origin+'/app.js',{})).text();
 assert.doesNotMatch(appJs,/\.innerHTML|insertAdjacentHTML|outerHTML|document\.write/);
 assert.ok((await socketCall('queue.enqueue',{target:queuePane,expected_terminal_id:queue.terminal_id,text:'queue '+hostile})).result);
 // The session name shown in the list comes from the workspace label (free text).
 const workspaceId=(await socketCall('session.snapshot')).result.snapshot.workspaces.find(w=>w.label==='smoke-working').workspace_id;
 const renamed=await socketCall('workspace.rename',{workspace_id:workspaceId,label:'name '+hostile});
 assert.ok(renamed.result,JSON.stringify(renamed));
 const printed=Buffer.from(hostile).toString('base64');
 assert.ok((await socketCall('pane.send_text',{pane_id:queuePane,text:`printf %s ${printed} | base64 -D; echo\n`})).result);
 const scriptsBefore=await evaluate(`document.querySelectorAll("script").length`);
 await evaluate(`document.querySelector('.mnav [data-view="chat"]').click()`);
 await until(()=>evaluate(`document.querySelector('#feed .out')?.textContent.includes('<img src=x')`)).catch(async e=>{throw Error('output wait: '+JSON.stringify(await evaluate(`document.querySelector('#feed').innerText`)))});
 await until(()=>evaluate(`document.body.textContent.includes('name <img src=x')`)).catch(async e=>{throw Error('name wait: '+JSON.stringify(await evaluate(`document.querySelector('#ch').innerText+document.querySelector('#rows').innerText`)))});
 await evaluate(`document.querySelector('.mnav [data-view="detail"]').click();document.querySelector('#tab-queue').click()`);
 await until(()=>evaluate(`[...document.querySelectorAll('.queue-text')].some(e=>e.textContent==='queue ${hostile.replace(/'/g,"\\'")}')`));
 await new Promise(r=>setTimeout(r,3500));
 const inert=await evaluate(`({xss:window.__xss===undefined,injected:document.querySelectorAll('img[src="x"],svg[onload],[onerror],[onload]').length,scripts:document.querySelectorAll('script').length})`);
 assert.deepEqual(inert,{xss:true,injected:0,scripts:scriptsBefore});
 assert.deepEqual(errors,[]);assert.deepEqual(failures,[]);
 console.log('hostile HTML/script in queue text, agent name and agent output stays inert text: PASS');
 await cmd('Page.navigate',{url:'about:blank'});
 await cmd('Network.clearBrowserCookies');
 await cmd('Page.navigate',{url:new URL(url).origin+'/#t=invalid'});
 await until(()=>evaluate(`!!document.querySelector('#tok')`));
 assert.equal(await evaluate('location.hash'), '');
 console.log('401 protected API and login gate for invalid fragment: PASS');
 await cmd('Page.navigate',{url:'about:blank'});
 await cmd('Page.navigate',{url});
 await until(()=>evaluate(`document.querySelectorAll('.row').length===3`));
 authRequests.length=0;
 const completedPane = panes.idle;
 const before = (await socketCall('attention.get')).result.entries.find(e=>e.pane_id===completedPane);
 assert.ok(before?.completion_seq);
 await evaluate(`document.querySelector('.row[data-id="${completedPane}"]').click()`);
 await until(async()=>!(await socketCall('attention.get')).result.entries.some(e=>e.pane_id===completedPane));
 const cliOutput = await new Promise((resolve,reject)=>{
  const cli=start(binary,['attention','--json']);let text='';cli.stdout.on('data',d=>text+=d);cli.on('error',reject);cli.on('close',code=>code===0?resolve(text):reject(Error('CLI attention exit '+code)));
 });
 assert.ok(!JSON.parse(cliOutput).some(e=>e.pane_id===completedPane));
 for (const [state,seq] of [['working',3],['idle',4]]) assert.ok((await socketCall('pane.report_agent',{pane_id:completedPane,source:'test',agent:'pi',state,seq})).result);
 const newer = (await socketCall('attention.get')).result.entries.find(e=>e.pane_id===completedPane);
 assert.ok(newer.completion_seq > before.completion_seq);
 await httpRpc('attention.mark_seen',{pane_id:completedPane,completion_seq:before.completion_seq});
 assert.equal((await socketCall('attention.get')).result.entries.find(e=>e.pane_id===completedPane).completion_seq,newer.completion_seq);
 await until(()=>evaluate(`document.querySelector('.row[data-id="${completedPane}"]')?.textContent.includes('finished, not seen')`));
 await evaluate(`document.querySelector('.mnav [data-view="detail"]').click()`);
 await until(async()=>!(await socketCall('attention.get')).result.entries.some(e=>e.pane_id===completedPane));
 console.log('IDE opening session/detail shares seen with CLI; stale acknowledgement preserves a new completion: PASS');
 await cmd('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
 await until(()=>evaluate(`!document.querySelector('#conn').hidden`));
 await cmd('Network.emulateNetworkConditions',{offline:false,latency:0,downloadThroughput:-1,uploadThroughput:-1});
 await evaluate(`document.querySelector('#retry').click()`);
 await until(()=>evaluate(`document.querySelector('#conn').hidden`));
 console.log('connection error and real retry: PASS');
 // Verify actual browser storage and explicit auth on all API paths, including SSE.
 await cmd('Page.reload');
 await until(()=>evaluate("!!document.querySelector('#rows .row')"));
 assert.equal(await evaluate('location.hash'), '');
 assert.equal(await evaluate("localStorage.getItem('mercury-ide-token')"), null);
 assert.equal(await evaluate("sessionStorage.getItem('mercury-ide-token') === " + JSON.stringify(token)), true);
 for (const path of ['/api/rpc','/api/attention','/api/events']) assert.ok(authRequests.some(r=>new URL(r.url).pathname===path), path);
 for (const request of authRequests) {
  assert.equal(new URL(request.url).search, '');
  assert.equal(request.headers.Authorization, 'Bearer '+token);
  assert.equal(request.headers.Cookie, undefined);
 }
 await cmd('Page.reload');
 await until(()=>evaluate("!!document.querySelector('#rows .row')"));
 assert.equal(await evaluate('location.hash'), '');
 // A hostile service on a different port cannot receive cookies/Bearer or read storage.
 const probeRequests=[];
 const probe=createServer((req,res)=>{probeRequests.push(req.headers);res.end('<!doctype html><title>isolated port</title>');});
 await new Promise(resolve=>probe.listen(0,'127.0.0.1',resolve));
 try {
  await cmd('Page.navigate',{url:'http://127.0.0.1:'+probe.address().port+'/'});
  await until(()=>evaluate("document.title === 'isolated port'"));
  assert.equal(await evaluate("sessionStorage.getItem('mercury-ide-token')"),null);
  await evaluate("fetch('/probe')");
  for (const headers of probeRequests) { assert.equal(headers.cookie,undefined); assert.equal(headers.authorization,undefined); }
 } finally { await new Promise(resolve=>probe.close(resolve)); }
 await cmd('Page.navigate',{url:origin+'/'});
 await until(()=>evaluate("!!document.querySelector('#rows .row')"));
 // Independent target has no opener and no tab storage. Login rejects a bad token,
 // then recovers via explicit paste without query, cookie, or navigation.
 const {targetId}=await cmd('Target.createTarget',{url:'about:blank'});
 try {
  const {sessionId}=await cmd('Target.attachToTarget',{targetId,flatten:true});
  const tabEval=async expression=>{
   const result=await cmd('Runtime.evaluate',{expression,returnByValue:true,awaitPromise:true},sessionId);
   if(result.exceptionDetails) throw Error('independent tab evaluation failed');
   return result.result.value;
  };
  await cmd('Page.enable',{},sessionId);
  await cmd('Page.navigate',{url:origin+'/'},sessionId);
  await until(()=>tabEval("!!document.querySelector('#tok')"));
  assert.equal(await tabEval("sessionStorage.getItem('mercury-ide-token')"),null);
  await tabEval("document.querySelector('#tok').value='WRONG';document.querySelector('#tok').form.requestSubmit()");
  await until(()=>tabEval("!!document.querySelector('#tok') && document.querySelector('#tok').value === ''"));
  await tabEval("document.querySelector('#tok').value="+JSON.stringify(token)+";document.querySelector('#tok').form.requestSubmit()");
  await until(()=>tabEval("!!document.querySelector('#rows .row')"));
  assert.equal(await tabEval('location.search + location.hash'),'');
  await cmd('Page.reload',{},sessionId);
  await until(()=>tabEval("!!document.querySelector('#rows .row')"));
 } finally { await cmd('Target.closeTarget',{targetId}); }
 console.log('fragment scrub, Bearer RPC/attention/SSE, reload, independent-tab login, cross-port no-credential probe: PASS');
 console.log('PASS: real server, zero overflow 1440/390, visible buttons >=44px, no baseline console errors, no automatic agent.prompt');
} catch(error) {console.error(redact(error));console.error('process logs',logs.join('').replace(/([?&#](?:token|t)=)[A-Za-z0-9_-]+/g, '$1REDACTED').slice(-2000));process.exitCode=1;}
finally {ws?.close();for(const c of children.reverse())c.kill('SIGTERM');await new Promise(r=>setTimeout(r,500));for(const c of children)c.kill('SIGKILL');await rm(base,{recursive:true,force:true});await rm(sock,{force:true});await rm(sock+'.agent',{force:true});await rm(sock.replace('.sock','-client.sock'),{force:true});await rm(env.MERCURY_CLIENT_SOCKET_PATH,{force:true});}
