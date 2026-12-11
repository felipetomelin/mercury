// macOS Chrome real + mercury server/ide reais. Hooks de pi são sintéticos,
// sem executar provedores. Rodar explicitamente, fora de node --test.
import { spawn } from 'node:child_process';
import { mkdtemp, mkdir, writeFile, readFile, rm } from 'node:fs/promises';
import { createConnection } from 'node:net';
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';
import { join } from 'node:path';
const root = fileURLToPath(new URL('../../../../', import.meta.url));
const scratch = process.env.MERCURY_SMOKE_TMP || join(root, '.cache', 'ide-smoke');
await mkdir(scratch, { recursive: true });
const base = await mkdtemp(join(scratch, 'isolated-'));
const sock = '/tmp/mui-' + process.pid + '.sock';
const binary = process.env.MERCURY_BIN || join(root, 'target/debug/mercury');
const env = { PATH: '/usr/bin:/bin:/usr/sbin:/sbin', TERM: 'xterm-256color', HOME: base, XDG_CONFIG_HOME: base+'/config', XDG_DATA_HOME: base+'/data', XDG_CACHE_HOME: base+'/cache', XDG_RUNTIME_DIR: base+'/run', MERCURY_SOCKET_PATH: sock, MERCURY_CLIENT_SOCKET_PATH: '/tmp/muic-'+process.pid+'.sock', SHELL: '/bin/sh', CLAUDE_CONFIG_DIR: base+'/claude', CODEX_HOME: base+'/codex', TMPDIR: base+'/tmp' };
for (const key of ['HERMES_HOME','MERCURY_SESSION','MERCURY_ENV']) delete env[key];
await mkdir(base+'/config/mercury-dev', { recursive:true });
await mkdir(base+'/tmp', { recursive:true });
for (const name of ['mercury-dev', 'mercury']) {
 await mkdir(base+'/config/'+name, { recursive:true });
 await writeFile(base+'/config/'+name+'/config.toml', 'onboarding = false\n[learn]\nenabled = false\n[knowledge]\nenabled = false\n[session]\nauto_install_agent_integrations = false\n');
}
const children = [];
const logs = [];
function start(command,args,options={}) {
 const child=spawn(command,args,{env,stdio:['ignore','pipe','pipe'],...options}); children.push(child);
 child.stdout.on('data', d=>logs.push(String(d))); child.stderr.on('data',d=>logs.push(String(d))); return child;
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
 for (const state of ['blocked','idle','working']) {
  const created=await socketCall('workspace.create',{cwd:base,label:'smoke-'+state});
  const pane=created.result.root_pane.pane_id;
  const params={pane_id:pane,source:'test',agent:'pi',state:'working',seq:1};
  console.log('synthetic hook working',JSON.stringify(await socketCall('pane.report_agent',params)));
  if(state!=='working') console.log('synthetic hook '+state,JSON.stringify(await socketCall('pane.report_agent',{...params,state,seq:2})));
 }
 const ide=start(binary,['ide']);
 const url=await new Promise((resolve,reject)=>{let text='';ide.stdout.on('data',d=>{text+=d;const match=text.match(/http:\/\/127\.0\.0\.1:\d+\/[^\s]*/);if(match)resolve(match[0]);});setTimeout(()=>reject(Error('no IDE URL '+logs.join('').replace(/([?#]token=)[A-Za-z0-9_-]+/g, '$1REDACTED').slice(-1000))),10000);});
 start(process.env.CHROME_BIN || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',['--headless=new','--no-first-run','--no-default-browser-check','--disable-background-networking','--disable-component-update','--remote-debugging-port=0','--user-data-dir='+base+'/chrome','about:blank']);
 const port=await until(async()=>Number((await readFile(base+'/chrome/DevToolsActivePort','utf8')).split('\n')[0]));
 const targets=await (await fetch('http://127.0.0.1:'+port+'/json')).json();
 ws=new WebSocket(targets.find(t=>t.type==='page').webSocketDebuggerUrl);await new Promise((r,j)=>{ws.onopen=r;ws.onerror=j;});
 let id=0; const pending=new Map();const errors=[];const failures=[];const prompts=[];
 ws.onmessage=(event)=>{const m=JSON.parse(event.data);if(m.id){const p=pending.get(m.id);pending.delete(m.id);m.error?p?.reject(Error(JSON.stringify(m.error))):p?.resolve(m.result);} else if(m.method==='Runtime.exceptionThrown')errors.push(m.params.exceptionDetails);else if(m.method==='Log.entryAdded'&&m.params.entry.level==='error')errors.push(m.params.entry);else if(m.method==='Network.responseReceived'&&m.params.response.status>=400)failures.push({url:m.params.response.url,status:m.params.response.status});else if(m.method==='Network.requestWillBeSent'&&m.params.request.postData?.includes('agent.prompt')) prompts.push(m.params.request.postData);};
 const cmd=(method,params={})=>new Promise((resolve,reject)=>{const n=++id;pending.set(n,{resolve,reject});ws.send(JSON.stringify({id:n,method,params}));});
 const evaluate=async(expression)=>{const r=await cmd('Runtime.evaluate',{expression,returnByValue:true,awaitPromise:true});if(r.exceptionDetails)throw Error(JSON.stringify(r.exceptionDetails));return r.result.value;};
 await cmd('Runtime.enable');await cmd('Log.enable');await cmd('Network.enable');await cmd('Page.enable');
 await cmd('Page.navigate',{url});
 await new Promise(r=>setTimeout(r,1500));
 assert.deepEqual(await evaluate(`[...document.querySelectorAll('.grp span:first-child')].map(e=>e.textContent)`), ['Precisa de você','Terminou e não visto','Trabalhando']);
 await until(()=>evaluate(`!!document.querySelector('#rows .row') || document.querySelector('#rows .empty')?.textContent.includes('Nenhum')`));
 await new Promise(r=>setTimeout(r,1000));
 console.log('initial state',await evaluate(`({rows:document.querySelectorAll('.row').length, banner:document.querySelector('#conn').hidden, ch:document.querySelector('#ch').innerText})`));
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
 console.log('composer limits and path',composer);assert.equal(composer.files,20);assert.match(composer.limit,/Limite de 20/);assert.equal(composer.path, '@src/plano\\ de\\ revisão.md');assert.equal(composer.blocked,'true');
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
 await until(()=>evaluate(`document.querySelector('#why').textContent.includes('Rascunho copiado')`));
 const copied=await evaluate(`navigator.clipboard.readText()`);assert.equal(copied,'revise antes de enviar @src/plano\\ de\\ revisão.md');
 await evaluate(`navigator.clipboard.writeText(${JSON.stringify(originalClipboard)})`);
 await evaluate(`(() => {const m=document.querySelector('#msg');m.focus();m.setSelectionRange(m.value.length,m.value.length);})()`);
 await cmd('Input.dispatchKeyEvent',{type:'keyDown',key:'Enter',code:'Enter',windowsVirtualKeyCode:13,text:'\r'});
 await cmd('Input.dispatchKeyEvent',{type:'keyUp',key:'Enter',code:'Enter',windowsVirtualKeyCode:13});
 assert.equal(prompts.length,0);assert.ok((await evaluate(`document.querySelector('#msg').value`)).includes('\n'));
 await evaluate(`document.querySelector('#send').click()`);
 await until(()=>evaluate(`document.querySelector('#alerts').textContent.includes('Falha ao enviar')`));
 assert.equal(prompts.length,1);assert.match(await evaluate(`document.querySelector('#msg').value`),/revise antes/);
 await evaluate(`document.querySelector('#msg').focus()`);
 await cmd('Input.dispatchKeyEvent',{type:'keyDown',key:'Enter',code:'Enter',windowsVirtualKeyCode:13,modifiers:2});
 await cmd('Input.dispatchKeyEvent',{type:'keyUp',key:'Enter',code:'Enter',windowsVirtualKeyCode:13,modifiers:2});
 await until(()=>prompts.length===2);
 console.log('clipboard real, Enter newline, explicit button/Ctrl+Enter rejected by blocked synthetic agent, draft retained: PASS');
 await cmd('Page.navigate',{url:'about:blank'});
 await cmd('Page.navigate',{url:new URL(url).origin+'/#token=invalid'});
 await until(()=>evaluate(`!!document.querySelector('#tok')`));
 console.log('401 token gate: PASS');
 await cmd('Page.navigate',{url:'about:blank'});
 await cmd('Page.navigate',{url});
 await until(()=>evaluate(`document.querySelectorAll('.row').length===3`));
 await cmd('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
 await until(()=>evaluate(`!document.querySelector('#conn').hidden`));
 await cmd('Network.emulateNetworkConditions',{offline:false,latency:0,downloadThroughput:-1,uploadThroughput:-1});
 await evaluate(`document.querySelector('#retry').click()`);
 await until(()=>evaluate(`document.querySelector('#conn').hidden`));
 console.log('connection error and real retry: PASS');
 console.log('PASS: real server, zero overflow 1440/390, visible buttons >=44px, no baseline console errors, no automatic agent.prompt');
} catch(error) {console.error(error);console.error('process logs',logs.join('').replace(/([?#]token=)[A-Za-z0-9_-]+/g, '$1REDACTED').slice(-2000));process.exitCode=1;}
finally {ws?.close();for(const c of children.reverse())c.kill('SIGTERM');await new Promise(r=>setTimeout(r,500));for(const c of children)c.kill('SIGKILL');await rm(base,{recursive:true,force:true});await rm(sock,{force:true});await rm(sock+'.agent',{force:true});await rm(sock.replace('.sock','-client.sock'),{force:true});await rm(env.MERCURY_CLIENT_SOCKET_PATH,{force:true});}
