// Generated-file acceptance in an owned headless profile; no desktop input or user profile.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import fs from 'node:fs/promises';
import http from 'node:http';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const target = await fs.realpath(path.join(root, 'target'));
const fixtures = await fs.realpath(process.argv[2]);
assert(fixtures.startsWith(target + path.sep), 'only explicitly generated target fixtures');
const assets = new Map();
const assetTypes = {'.html':'text/html;charset=utf-8','.js':'text/javascript;charset=utf-8','.css':'text/css;charset=utf-8','.mp4':'video/mp4','.xml':'application/xml'};
for (const language of ['en','de','ru','empty','many','pending']) {
  const directory=path.join(fixtures,language);
  const marker=JSON.parse(await fs.readFile(path.join(directory,'.scorm-fixture.json'),'utf8'));
  assert.equal(marker.fixture,'generated-scorm-v1');
  for (const name of ['index.html','player.js','player.css','training.js','training.css','scorm12.js','scorm-bootstrap.js','video.mp4','imsmanifest.xml']) {
    assets.set('/asset/'+language+'/'+name,{bytes:await fs.readFile(path.join(directory,name)),type:assetTypes[path.extname(name)]});
  }
}
const parentHtml = (language,mode) => `<!doctype html><html><meta charset="utf-8"><title>Owned fake LMS</title><body style="margin:0"><iframe id="sco" title="Training fixture" style="border:0;width:100vw;height:100vh"></iframe><script>
const mode=${JSON.stringify(mode)};
const h=window.harness={calls:[],invalid:[],committed:{},failNext:0,throwNext:0,finishFalse:false,refuseBlankRaw:['replace-score-refused','replace-score-practice','replace-score-restart'].includes(mode)?1:0,refuseOptionalMin:mode==='score-optional-refused'?1:0,active:false,entry:'ab-initio',launch:0,commits:0,finishes:0};
if(mode==='corrupt'||mode==='replace'){h.entry='resume';h.committed={'cmi.suspend_data':'{}','cmi.core.lesson_status':'passed','cmi.core.lesson_location':'0'};}
if(mode.startsWith('replace-score')){h.entry='resume';h.committed={'cmi.suspend_data':'{}','cmi.core.lesson_status':'passed','cmi.core.lesson_location':'0','cmi.core.score.raw':'100','cmi.core.score.min':'0','cmi.core.score.max':'100'};}
if(mode==='replace-score-commit-refused')h.failNext=1;
let pending={},code='0';
function record(name,args){h.calls.push({name,args:Array.from(args),active:h.active});}
function requireActive(name){if(!h.active){h.invalid.push(name);code='301';return false;}code='0';return true;}
const api={
LMSInitialize(arg){record('LMSInitialize',arguments);if(this!==api||arg!==''||h.active){h.invalid.push('initialize');return 'false';}if(mode==='init-boolean')return true;h.active=true;pending={'cmi.core.lesson_mode':mode==='readonly'?'review':mode==='browse'?'browse':'normal','cmi.core.credit':['mode-absent-no-credit','normal-no-credit','browse'].includes(mode)?'no-credit':'credit','cmi.core.entry':h.entry,'cmi.core.lesson_status':'not attempted','cmi.suspend_data':'','cmi.core.lesson_location':'','cmi.core.score._children':mode==='score-raw-only'?'raw':'raw,min,max',...h.committed};return 'true';},
LMSGetValue(key){record('LMSGetValue',arguments);if(this!==api||!requireActive('get'))return '';if(key==='cmi.core.lesson_mode'&&mode.startsWith('mode-')){code=mode==='mode-read-error'?'101':'401';return '';}if(!(key in pending)){code='401';return '';}return pending[key];},
LMSSetValue(key,value){record('LMSSetValue',arguments);if(this!==api||!requireActive('set')||typeof value!=='string'){h.invalid.push('set');return 'false';}if(!['cmi.core.score.min','cmi.core.score.max','cmi.core.score.raw','cmi.core.lesson_status','cmi.suspend_data','cmi.core.lesson_location','cmi.core.session_time','cmi.core.exit'].includes(key)){h.invalid.push('field '+key);return 'false';}if(mode==='score-raw-only'&&['cmi.core.score.min','cmi.core.score.max'].includes(key)){code='401';return 'false';}if(key==='cmi.core.score.min'&&h.refuseOptionalMin>0){h.refuseOptionalMin--;code='101';return 'false';}if(key==='cmi.core.score.raw'&&value===''&&h.refuseBlankRaw>0){h.refuseBlankRaw--;code='405';return 'false';}if(key==='cmi.suspend_data'&&value.length>4096)throw Error('resume bound');if(mode==='normal-no-credit'&&key==='cmi.core.lesson_status')return 'true';if(key==='cmi.core.lesson_location'&&value.length>255)throw Error('location bound');pending[key]=value;return 'true';},
LMSCommit(arg){record('LMSCommit',arguments);if(this!==api||arg!==''||!requireActive('commit'))return 'false';if(h.throwNext>0){h.throwNext--;code='101';throw Error('owned injected commit error');}if(h.failNext>0){h.failNext--;code='101';return 'false';}h.committed={...pending};delete h.committed['cmi.core.entry'];h.commits++;return 'true';},
LMSFinish(arg){record('LMSFinish',arguments);if(this!==api||arg!==''||!requireActive('finish'))return 'false';h.active=false;h.finishes++;return h.finishFalse?'false':'true';},
LMSGetLastError(){record('LMSGetLastError',arguments);return code;},
LMSGetErrorString(value){record('LMSGetErrorString',arguments);return value==='0'?'':'Failure <img src=x onerror=alert(1)>';},
LMSGetDiagnostic(value){record('LMSGetDiagnostic',arguments);return value==='0'?'':'Owned fixture diagnostic';}
};
if(mode!=='absent')window.API=api;
h.relaunch=()=>{h.entry='resume';h.launch++;document.querySelector('#sco').src='/asset/${language}/index.html?launch='+h.launch;};
document.querySelector('#sco').src='/asset/${language}/index.html';
</script></body></html>`;
const server=http.createServer((request,response)=>{
  const url=new URL(request.url,'http://127.0.0.1');
  if(url.pathname==='/launch'){
    const language=url.searchParams.get('language'),mode=url.searchParams.get('mode');
    if(!['en','de','ru','empty','many','pending'].includes(language)||!['normal','wrong','absent','readonly','init-boolean','corrupt','replace','failed-commit','failed-finish','replace-score','replace-score-refused','replace-score-commit-refused','replace-score-complete','score-raw-only','score-optional-refused','replace-score-practice','replace-score-restart','pending-live','pending-resume','pending-seek','mode-absent','mode-absent-no-credit','mode-read-error','normal-no-credit','browse'].includes(mode)){response.writeHead(400);response.end();return;}
    response.writeHead(200,{'Content-Type':'text/html;charset=utf-8','Cache-Control':'no-store'});response.end(parentHtml(language,mode));return;
  }
  const asset=assets.get(url.pathname);
  if(!asset){response.writeHead(url.pathname==='/favicon.ico'?204:404);response.end();return;}
  const range=/^bytes=(\d+)-(\d*)$/.exec(request.headers.range||'');
  if(range){const first=Number(range[1]),last=range[2]?Math.min(Number(range[2]),asset.bytes.length-1):asset.bytes.length-1;
    if(first>last||first>=asset.bytes.length){response.writeHead(416);response.end();return;}
    response.writeHead(206,{'Content-Type':asset.type,'Content-Length':last-first+1,'Content-Range':`bytes ${first}-${last}/${asset.bytes.length}`,'Accept-Ranges':'bytes'});response.end(asset.bytes.subarray(first,last+1));return;}
  response.writeHead(200,{'Content-Type':asset.type,'Content-Length':asset.bytes.length,'Accept-Ranges':'bytes','Cache-Control':'no-store'});response.end(asset.bytes);
});
await new Promise((resolve,reject)=>{server.once('error',reject);server.listen(0,'127.0.0.1',resolve);});
const origin='http://127.0.0.1:'+server.address().port;

const browser = process.env.CT_TEST_BROWSER ?? 'C:/Program Files/Google/Chrome/Application/chrome.exe';
const profile = await fs.mkdtemp(path.join(target, 'html-browser-profile-'));
const token = randomUUID();
await fs.writeFile(path.join(profile, '.owner'), token, { flag: 'wx' });
const child = spawn(browser, [
  '--headless=new', '--disable-gpu', '--disable-background-networking',
  '--disable-component-update', '--disable-sync', '--no-first-run',
  '--no-default-browser-check', '--disable-breakpad', '--mute-audio',
  '--remote-debugging-address=127.0.0.1', '--remote-debugging-port=0',
  '--user-data-dir=' + profile, 'about:blank',
], { windowsHide: true, stdio: ['ignore', 'ignore', 'pipe'] });
let stderr = '';
child.stderr.on('data', chunk => { stderr = (stderr + chunk).slice(-16384); });
let exited = false;
let launchError;
child.on('error', error => { launchError = error; });
const exit = new Promise(resolve => child.on('close', (code, signal) => {
  exited = true;
  resolve({ code, signal });
}));
const delay = ms => new Promise(resolve => setTimeout(resolve, ms));
async function bounded(promise, ms, fallback) {
  let timer;
  try {
    return await Promise.race([promise, new Promise(resolve => {
      timer = setTimeout(() => resolve(fallback), ms);
    })]);
  } finally { clearTimeout(timer); }
}
async function until(description, probe, ms = 10000) {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    if (launchError) throw launchError;
    if (exited) throw new Error('Owned browser exited during ' + description + '\n' + stderr);
    const value = await probe();
    if (value) return value;
    await delay(40);
  }
  throw new Error('Timed out: ' + description + '\n' + stderr);
}

let socket;
let serial = 0;
const pending = new Map();
const events = [];
function command(method, params = {}, sessionId) {
  const id = ++serial;
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      pending.delete(id);
      reject(new Error('CDP timeout: ' + method));
    }, 10000);
    pending.set(id, { resolve, reject, timer });
    socket.send(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) }));
  });
}
const reports = [];
try {
  const lines = await until('owned debugging port', async () => {
    try { return (await fs.readFile(path.join(profile, 'DevToolsActivePort'), 'utf8')).trim().split('\n'); }
    catch (error) { if (error.code === 'ENOENT') return false; throw error; }
  });
  assert(/^\d+$/.test(lines[0]) && lines[1].startsWith('/devtools/browser/'));
  socket = new WebSocket('ws://127.0.0.1:' + lines[0] + lines[1]);
  socket.addEventListener('message', message => {
    const data = JSON.parse(message.data);
    if (data.id) {
      const job = pending.get(data.id);
      if (!job) return;
      pending.delete(data.id);
      clearTimeout(job.timer);
      if (data.error) job.reject(new Error(JSON.stringify(data.error)));
      else job.resolve(data.result);
    } else {
      events.push(data);
      if (data.method === 'Page.javascriptDialogOpening') {
        command('Page.handleJavaScriptDialog', { accept: false }, data.sessionId).catch(() => {});
      }
    }
  });
  const connected = new Promise((resolve, reject) => {
    socket.addEventListener('open', resolve, { once: true });
    socket.addEventListener('error', reject, { once: true });
  });
  const connection = await bounded(Promise.race([
    connected.then(() => true),
    exit.then(() => false),
  ]), 10000, false);
  assert(connection, 'owned browser debugging handshake');
  const version = await command('Browser.getVersion');
  const cases=[...['en','de','ru'].map(language=>({language,mode:'normal'})),
    ...['wrong','failed-commit','failed-finish','absent','init-boolean','readonly','corrupt','replace'].map(mode=>({language:'en',mode})),
    ...['replace-score','replace-score-refused','replace-score-commit-refused','replace-score-complete'].map(mode=>({language:'en',mode})),
    ...['score-raw-only','score-optional-refused'].map(mode=>({language:'en',mode})),
    ...['mode-absent','mode-absent-no-credit','mode-read-error','normal-no-credit','browse'].map(mode=>({language:'en',mode})),
    ...['replace-score-practice','replace-score-restart'].map(mode=>({language:'en',mode})),
    ...['pending-live','pending-resume','pending-seek'].map(mode=>({language:'pending',mode})),
    {language:'empty',mode:'replace-score'},
    {language:'empty',mode:'normal'},{language:'many',mode:'normal'}];
  for(const {language,mode} of cases){
    const {targetId}=await command('Target.createTarget',{url:'about:blank'});
    const {sessionId}=await command('Target.attachToTarget',{targetId,flatten:true});
    const cdp=(method,params)=>command(method,params,sessionId);
    const evaluate=async expression=>{const r=await cdp('Runtime.evaluate',{expression,returnByValue:true,awaitPromise:true,userGesture:true});assert(!r.exceptionDetails,JSON.stringify(r.exceptionDetails));return r.result.value;};
    const inner=expression=>evaluate(`(()=>{const w=document.querySelector('#sco').contentWindow,d=w.document,v=d.querySelector('video');return (${expression});})()`);
    const state=()=>inner(`(()=>{const x=d.querySelector('#training-status').dataset;return {answered:+x.answered,correct:+x.correct,complete:x.complete,passed:x.passed};})()`);
    const reason=()=>inner(`d.querySelector('#scorm-panel').dataset.reason`);
    const saved=()=>evaluate('harness.committed');
    const count=method=>evaluate(`harness.calls.filter(x=>x.name===${JSON.stringify(method)}).length`);
    async function key(selector,space=false){
      assert(await inner(`(()=>{const e=d.querySelector(${JSON.stringify(selector)});if(!e||e.disabled||e.closest('[hidden]'))return false;e.scrollIntoView({block:'nearest'});e.focus();return d.activeElement===e;})()`),selector);
      await cdp('Input.dispatchKeyEvent',{type:'keyDown',key:space?' ':'Enter',code:space?'Space':'Enter',windowsVirtualKeyCode:space?32:13,text:space?' ':'\r'});
      await cdp('Input.dispatchKeyEvent',{type:'keyUp',key:space?' ':'Enter',code:space?'Space':'Enter',windowsVirtualKeyCode:space?32:13});
    }
    const open=id=>key(`#question-list button[data-open-question="${id}"]`);
    const answer=async n=>{await key(`#question-form input[value="${n}"]`,true);await key('#training-submit');};
    const end=async()=>{await inner('v.currentTime=5.8');await inner('v.play()');await until('actual native ended',()=>inner('v.ended'));};
    await cdp('Page.enable');await cdp('Runtime.enable');await cdp('Network.enable');
    await cdp('Network.setBlockedURLs',{urls:['https://*']});
    await cdp('Emulation.setDeviceMetricsOverride',{width:1100,height:1000,deviceScaleFactor:1,mobile:false});
    if(language==='pending'){
      // Observe actual media events before the iframe's delivered scripts start.
      await cdp('Page.addScriptToEvaluateOnNewDocument',{source:`
        window.__pendingPlayEvents=0;
        document.addEventListener('play',event=>{
          if(event.target instanceof HTMLVideoElement){
            if(!event.isTrusted)throw Error('Expected a native media event');
            window.__pendingPlayEvents++;
          }
        },true);
      `});
    }
    await cdp('Page.navigate',{url:origin+'/launch?language='+language+'&mode='+mode});
    await until('SCORM media/bootstrap ready',async()=>{try{return await inner(`v?.readyState>=2 && !!d.querySelector('#scorm-panel')?.dataset.reason`);}catch{return false;}});
    assert.equal(await inner('v.duration'),6);
    assert.equal(await inner('d.querySelectorAll("img").length'),0);
    if(mode==='normal'&&['en','de','ru'].includes(language)){
      await until('initial saved',async()=>(await reason())==='saved');
      assert.equal((await saved())['cmi.core.lesson_status'],'incomplete');
      assert(!('cmi.core.score.raw' in await saved()));
      await open(1);await answer(1);
      assert.equal(JSON.parse((await saved())['cmi.suspend_data']).a,'1-');
      await inner('v.currentTime=2');await until('settled bookmark',()=>inner('!v.seeking&&v.currentTime===2'));
      await key('#scorm-exit');assert.equal((await saved())['cmi.core.exit'],'suspend');assert.equal(await evaluate('harness.finishes'),1);
      await evaluate('harness.relaunch()');
      await until('restored exact answer and bookmark',async()=>{try{return (await reason())==='saved'&&(await state()).answered===1&&await inner('v.paused&&!v.seeking&&v.currentTime===2');}catch{return false;}});
      await open(1);assert.equal(await inner('d.querySelector("#training-submit").disabled'),true);
      await open(2);await answer(0);assert.equal((await saved())['cmi.core.lesson_status'],'incomplete');
      assert(!('cmi.core.score.raw' in await saved()));
      await key('#training-continue');await end();
      assert.equal((await saved())['cmi.core.lesson_status'],'passed');assert.equal((await saved())['cmi.core.score.raw'],'100');
      assert.deepEqual(await state(),{answered:2,correct:2,complete:'true',passed:'true'});
      await key('#training-restart');assert.equal(await evaluate('harness.finishes'),2);
      const calls=await count('LMSSetValue');await open(1);await answer(0);assert.equal(await count('LMSSetValue'),calls);
      assert.equal((await saved())['cmi.core.score.raw'],'100');assert.equal(await reason(),'untracked-practice');
      assert.equal(await inner('v.paused'),true);
      const image=await cdp('Page.captureScreenshot',{format:'png',captureBeyondViewport:false});
      await fs.writeFile(path.join(fixtures,language,'scorm-practice.png'),Buffer.from(image.data,'base64'));
      await inner('d.querySelector("#scorm-panel").scrollIntoView({block:"end"})');
      const statusImage=await cdp('Page.captureScreenshot',{format:'png',captureBeyondViewport:false});
      await fs.writeFile(path.join(fixtures,language,'scorm-status.png'),Buffer.from(statusImage.data,'base64'));
    }else if(language==='pending'){
      await until('pending fixture initial checkpoint',async()=>(await reason())==='saved');
      const cueTimes=await inner(`Array.from(d.querySelector('#training-data').content.querySelectorAll('[data-question-id]'),e=>Number(e.dataset.questionTime))`);
      assert.deepEqual(cueTimes,[0.01,0.01],'use the separately exported same-cue authored project');
      const visibleQuestion=()=>inner(`(()=>{const p=d.querySelector('#question-panel');return p.hidden?null:p.dataset.questionId;})()`);
      const resumed=async()=>{
        await evaluate('harness.relaunch()');
        await until('pending fixture restored and seek settled',async()=>{
          try{return (await reason())==='saved'&&await inner('v.readyState>=2&&!v.seeking');}catch{return false;}
        });
        assert.equal(await inner('v.paused'),true);
        assert.equal(await inner('w.__pendingPlayEvents'),0,'resume never starts media playback');
      };
      if(mode==='pending-seek'){
        // Explicit navigation is not evidence that the learner crossed these questions.
        await inner('v.currentTime=2');
        await until('explicit skip settled',()=>inner('!v.seeking&&v.currentTime===2'));
        assert.equal(await visibleQuestion(),null);
        assert.deepEqual((await inner('w.CtTraining.snapshot()')).shown,[false,false]);
        await key('#scorm-exit');assert.equal(await evaluate('harness.finishes'),1);
        assert.equal(JSON.parse((await saved())['cmi.suspend_data']).v,1,'without an active interaction the checkpoint retains the legacy shape');
        await resumed();
        assert.equal(await inner('v.currentTime'),2);assert.equal(await visibleQuestion(),null);
        assert.deepEqual((await inner('w.CtTraining.snapshot()')).answers,[null,null]);
        assert.deepEqual((await inner('w.CtTraining.snapshot()')).shown,[false,false]);
        await inner('v.play()');
        await until('native playback beyond the skipped cues',()=>inner('v.currentTime>2.25'));
        await inner('v.pause()');
        assert.equal(await visibleQuestion(),null,'resume must not invent a retroactive queue for an explicit seek');
        assert.deepEqual((await inner('w.CtTraining.snapshot()')).shown,[false,false]);
        await open(2);assert.equal(await visibleQuestion(),'2');
        await answer(0);assert.equal((await state()).answered,1,'permanent question navigation remains usable');
      }else{
        // No seek, fabricated state or synthetic event establishes this pending sequence.
        await inner('v.play()');
        await until('native playback opens the first same-cue question',async()=>(await visibleQuestion())==='1'&&await inner('v.paused&&!v.seeking'));
        const bookmark=await inner('v.currentTime');
        assert(bookmark>cueTimes[0]&&bookmark<6,'the saved bookmark must be beyond the crossed cue');
        assert.equal(await inner('w.__pendingPlayEvents'),1);
        await answer(1);
        assert.deepEqual((await inner('w.CtTraining.snapshot()')).answers,[1,null]);
        assert.deepEqual((await inner('w.CtTraining.snapshot()')).shown,[true,false]);
        if(mode==='pending-resume'){
          await key('#scorm-exit');assert.equal(await evaluate('harness.finishes'),1);
          const checkpoint=JSON.parse((await saved())['cmi.suspend_data']);
          assert.equal(checkpoint.v,2);assert.equal(checkpoint.q,0);assert.deepEqual(checkpoint.p,[1]);
          assert.equal(checkpoint.a,'1-');assert.equal(checkpoint.s,'10');
          await resumed();
          assert.equal(await inner('v.currentTime'),bookmark);
          assert.equal(await visibleQuestion(),'1','resume restores the actual active question, not a question inferred from time');
          assert.deepEqual((await inner('w.CtTraining.snapshot()')).answers,[1,null]);
          assert.deepEqual((await inner('w.CtTraining.snapshot()')).shown,[true,false]);
          assert.equal(await inner('d.querySelector("#training-submit").disabled'),true);
          assert.equal(await inner('Array.from(d.querySelectorAll("#question-form input")).every(e=>e.disabled)'),true);
          assert.equal(await inner('d.querySelector("#question-form input:checked").value'),'1');
          const local=await inner('w.CtTraining.snapshot()'),writes=await count('LMSSetValue');
          for(const invalidPending of [[1,1],[2]]){
            assert.equal(await inner(`w.CtTraining.restore(${JSON.stringify({...local,pending:invalidPending})})`),false);
            assert.deepEqual(await inner('w.CtTraining.snapshot()'),local,'invalid queues cannot partially replace live progress');
            assert.equal(await visibleQuestion(),'1');assert.equal(await inner('v.paused'),true);
            assert.equal(await count('LMSSetValue'),writes,'a refused restore must not checkpoint invalid state');
          }
        }
        const plays=await inner('w.__pendingPlayEvents');
        await key('#training-continue');
        assert.equal(await visibleQuestion(),'2','Continue opens the real next pending question');
        assert.equal(await inner('v.paused'),true);assert.equal(await inner('v.currentTime'),bookmark);
        assert.equal(await inner('w.__pendingPlayEvents'),plays,'opening the pending question must not briefly autoplay');
        assert.deepEqual((await inner('w.CtTraining.snapshot()')).answers,[1,null]);
        assert.equal(await inner('d.querySelector("#training-submit").disabled'),false);
        await answer(0);assert.deepEqual((await inner('w.CtTraining.snapshot()')).answers,[1,0]);
        await open(1);
        assert.equal(await inner('d.querySelector("#training-submit").disabled'),true);
        assert.equal(await inner('d.querySelector("#question-form input:checked").value'),'1');
      }
      await key('#scorm-exit');
      assert.equal(await reason(),'finished');
      assert.equal(await evaluate('harness.finishes'),mode==='pending-live'?1:2);
      assert.equal((await saved())['cmi.core.lesson_status'],'incomplete');
      assert(!('cmi.core.score.raw' in await saved()),'answering without the native end does not invent a completed grade');
    }else if(mode==='score-raw-only'||mode==='score-optional-refused'){
      await until('optional-score initial checkpoint',async()=>(await reason())==='saved');
      await open(1);await answer(0);await open(2);await answer(0);
      assert.equal((await saved())['cmi.core.lesson_status'],'incomplete');
      assert(!('cmi.core.score.raw' in await saved()),'no grade before the actual video end');
      await key('#training-continue');await end();
      assert.deepEqual(await state(),{answered:2,correct:1,complete:'true',passed:'false'});
      if(mode==='score-optional-refused'){
        await until('advertised optional write refusal',async()=>(await reason())==='save-failed');
        assert.equal(await inner('d.querySelector("#scorm-panel").dataset.unsaved'),'true');
        assert((await inner('d.querySelector("#scorm-error").textContent')).includes('101'));
        assert.equal((await saved())['cmi.core.lesson_status'],'incomplete');
        assert(!('cmi.core.score.raw' in await saved()),'refusal cannot commit a misleading final grade');
        assert.equal(JSON.parse((await saved())['cmi.suspend_data']).e,0);
        assert.equal(await evaluate('harness.calls.filter(c=>c.name==="LMSSetValue"&&c.args[0]==="cmi.core.score.min").length'),1);
        const writes=await count('LMSSetValue'),commits=await count('LMSCommit');await open(1);
        assert.equal(await count('LMSSetValue'),writes,'local review cannot silently retry the refused advertised field');
        assert.equal(await count('LMSCommit'),commits);
        await key('#scorm-retry');
      }
      assert.equal(await reason(),'saved');
      assert.equal(await inner('d.querySelector("#scorm-panel").dataset.unsaved'),'false');
      const completed=await saved();
      assert.equal(completed['cmi.core.lesson_status'],'failed');
      assert.equal(completed['cmi.core.score.raw'],'50');
      assert.equal(JSON.parse(completed['cmi.suspend_data']).a,'00');
      assert.equal(JSON.parse(completed['cmi.suspend_data']).e,1);
      const optionalWrites=await evaluate('harness.calls.filter(c=>c.name==="LMSSetValue"&&["cmi.core.score.min","cmi.core.score.max"].includes(c.args[0])).map(c=>c.args)');
      if(mode==='score-raw-only'){
        assert.deepEqual(optionalWrites,[],'mandatory-only LMS must receive no unsupported optional score writes');
        assert(!('cmi.core.score.min' in completed)&&!('cmi.core.score.max' in completed));
      }else{
        assert.equal(completed['cmi.core.score.min'],'0');assert.equal(completed['cmi.core.score.max'],'100');
        assert.equal(optionalWrites.filter(args=>args[0]==='cmi.core.score.min').length,2,'explicit Retry repeats the refused advertised field');
        assert(optionalWrites.some(args=>args[0]==='cmi.core.score.max'&&args[1]==='100'));
      }
      assert((await evaluate('harness.calls.filter(c=>c.name==="LMSGetValue"&&c.args[0]==="cmi.core.score._children").length'))>0,
        'read the LMS advertised score children before selecting optional fields');
      await key('#scorm-exit');
      assert.equal(await reason(),'finished');assert.equal(await evaluate('harness.finishes'),1);
    }else if(mode==='wrong'){
      await until('new attempt',async()=>(await reason())==='saved');await open(1);await answer(0);await open(2);await answer(0);await key('#training-continue');await end();
      assert.equal((await saved())['cmi.core.lesson_status'],'failed');assert.equal((await saved())['cmi.core.score.raw'],'50');await key('#scorm-exit');
    }else if(mode==='failed-commit'){
      await until('new attempt',async()=>(await reason())==='saved');await open(1);await evaluate('harness.failNext=1');await answer(1);
      assert.equal(await reason(),'save-failed');assert.equal(await inner('d.querySelector("#scorm-panel").dataset.unsaved'),'true');
      const commits=await count('LMSCommit');await inner('v.currentTime=2');await until('failed seek settled',()=>inner('!v.seeking'));assert.equal(await count('LMSCommit'),commits);
      assert.equal(await inner('d.querySelectorAll("img").length'),0);await key('#scorm-retry');assert.equal(await reason(),'saved');
      assert.equal(JSON.parse((await saved())['cmi.suspend_data']).a,'1-');
      await evaluate('harness.throwNext=1');await key('#scorm-exit');assert.equal(await reason(),'finish-unsaved');assert.equal(await evaluate('harness.finishes'),1);
      const finish=await count('LMSFinish');await key('#training-restart');assert.equal(await count('LMSFinish'),finish);
    }else if(mode==='failed-finish'){
      await until('new attempt',async()=>(await reason())==='saved');await evaluate('harness.finishFalse=true');await key('#scorm-exit');assert.equal(await reason(),'finish-failed');
      assert.equal(await inner('d.querySelector("#scorm-panel").dataset.unsaved'),'true');const n=await count('LMSFinish');await key('#training-restart');assert.equal(await count('LMSFinish'),n);
    }else if(mode==='normal-no-credit'){
      // Like ILIAS without SCORM learning progress: normal mode, no credit, and the
      // LMS keeps no lesson status. Progress and resume still work.
      await until('uncredited attempt saved',async()=>(await reason())==='saved');
      await open(1);await answer(1);await key('#scorm-exit');
      assert.equal((await saved())['cmi.core.lesson_status'],'not attempted');
      assert.equal((await saved())['cmi.core.exit'],'suspend');
      assert.equal(JSON.parse((await saved())['cmi.suspend_data']).a,'1-');
      await evaluate('harness.relaunch()');
      await until('uncredited answer restored',async()=>{
        try{return (await reason())==='saved'&&(await state()).answered===1;}
        catch{return false;}
      });
      await open(2);await answer(0);await key('#training-continue');await end();await key('#scorm-exit');
      assert.equal(JSON.parse((await saved())['cmi.suspend_data']).e,1);
      assert.equal((await saved())['cmi.core.score.raw'],'100');
      assert.equal(await evaluate('harness.finishes'),2);
    }else if(['mode-absent','mode-absent-no-credit'].includes(mode)){
      // A normal session tracks with or without credit; crediting is the LMS's choice.
      await until('normal attempt saved',async()=>(await reason())==='saved');
      await open(1);await answer(1);await key('#scorm-exit');
      assert.equal((await saved())['cmi.core.lesson_status'],'incomplete');
      assert.equal((await saved())['cmi.core.exit'],'suspend');
      assert.equal(await evaluate('harness.finishes'),1);
      await evaluate('harness.relaunch()');
      await until('answer restored without optional lesson mode',async()=>{
        try{return (await reason())==='saved'&&(await state()).answered===1;}
        catch{return false;}
      });
      await open(2);await answer(0);await key('#training-continue');await end();await key('#scorm-exit');
      assert.equal((await saved())['cmi.core.lesson_status'],'passed');
      assert.equal((await saved())['cmi.core.score.raw'],'100');
      assert.equal(await evaluate('harness.finishes'),2);
    }else if(mode==='browse'){
      // Browse never records results but says it was browsed before Finish.
      assert.equal(await reason(),'read-only-mode');
      assert(await inner('d.querySelector("#scorm-replace").hidden'));
      await open(1);await answer(1);
      assert.equal(await count('LMSSetValue'),1);
      assert.equal((await saved())['cmi.core.lesson_status'],'browsed');
      assert.equal((await saved())['cmi.suspend_data'],'');
      assert.equal(await count('LMSCommit'),1);
      assert.equal(await count('LMSFinish'),1);
    }else if(mode==='mode-read-error'){
      assert.equal(await reason(),'read-failed');
      assert(await inner('d.querySelector("#scorm-replace").hidden'));
      await open(1);await answer(1);
      assert.equal(await count('LMSSetValue'),0);
      assert.equal(await count('LMSCommit'),0);
      assert.equal(await count('LMSFinish'),1);
    }else if(['absent','init-boolean','readonly'].includes(mode)){
      const expected={absent:'api-unavailable','init-boolean':'initialize-failed',readonly:'read-only-mode'}[mode];assert.equal(await reason(),expected);
      await open(1);await answer(1);assert.equal((await state()).answered,1);assert.equal(await count('LMSSetValue'),0);assert.equal(await count('LMSCommit'),0);
      assert.equal(await count('LMSFinish'),mode==='readonly'?1:0);
    }else if(mode==='corrupt'||mode==='replace'){
      assert.equal(await reason(),'resume-conflict');assert.equal(await count('LMSSetValue'),0);
      if(mode==='corrupt'){await key('#scorm-practice');assert.equal(await count('LMSSetValue'),0);assert.equal((await saved())['cmi.suspend_data'],'{}');}
      else{await key('#scorm-replace');assert.equal(await reason(),'saved');assert.equal(JSON.parse((await saved())['cmi.suspend_data']).a,'--');}
    }else if(mode==='replace-score-practice'||mode==='replace-score-restart'){
      assert.equal(await reason(),'resume-conflict');assert.equal(await count('LMSSetValue'),0);
      const previous=await saved();assert.equal(previous['cmi.core.score.raw'],'100');
      // Keep a real local answer through the failed replacement and subsequent choice.
      await open(1);await answer(1);
      const local=await inner('w.CtTraining.snapshot()');
      assert.deepEqual(local.answers,[1,null]);
      await key('#scorm-replace');
      assert.equal(await reason(),'save-failed');
      assert.equal(await inner('d.querySelector("#scorm-panel").dataset.unsaved'),'true');
      assert((await inner('d.querySelector("#scorm-error").textContent')).includes('405'));
      assert.deepEqual(await saved(),previous,'the first SetValue refusal left old committed data intact');
      assert.deepEqual(await evaluate('harness.calls.filter(c=>c.name==="LMSSetValue").map(c=>c.args)'),
        [['cmi.core.score.raw','']]);
      const writes=await count('LMSSetValue'),commits=await count('LMSCommit');
      assert.equal(commits,0);
      if(mode==='replace-score-practice'){
        await key('#scorm-practice');
        assert.equal(await count('LMSSetValue'),writes,'Continue untracked must not retry the refused replacement');
        assert.equal(await count('LMSCommit'),commits,'Continue untracked must not commit a replacement');
        assert.equal(await evaluate('harness.finishes'),1);
        assert.equal(await reason(),'practice-unsaved');
        assert.equal(await inner('d.querySelector("#scorm-panel").dataset.unsaved'),'true');
        assert.deepEqual(await saved(),previous);
        assert.deepEqual(await inner('w.CtTraining.snapshot()'),local,'Continue untracked preserves the local attempt');
        await open(2);await answer(0);
        assert.deepEqual((await inner('w.CtTraining.snapshot()')).answers,[1,0]);
        assert.equal((await state()).answered,2,'the local training remains usable after Finish');
        assert.equal(await count('LMSSetValue'),writes);assert.equal(await count('LMSCommit'),commits);
        assert.equal(await evaluate('harness.finishes'),1);assert.deepEqual(await saved(),previous);
      }else{
        // Restart practice explicitly retains its documented Save + Finish + Reset behavior.
        await key('#training-restart');
        assert.equal(await count('LMSCommit'),commits+1);
        assert((await count('LMSSetValue'))>writes);
        assert.equal(await evaluate('harness.calls.filter(c=>c.name==="LMSSetValue"&&c.args[0]==="cmi.core.score.raw"&&c.args[1]==="").length'),2);
        assert.equal(await evaluate('harness.finishes'),1);assert.equal(await reason(),'untracked-practice');
        const savedBeforeReset=await saved();
        assert.equal(savedBeforeReset['cmi.core.score.raw'],'');
        assert.equal(savedBeforeReset['cmi.core.lesson_status'],'incomplete');
        assert.equal(JSON.parse(savedBeforeReset['cmi.suspend_data']).a,'1-');
        assert.deepEqual((await inner('w.CtTraining.snapshot()')).answers,[null,null]);
        assert.equal(await inner('v.paused&&v.currentTime===0'),true);
      }
    }else if(mode.startsWith('replace-score')){
      assert.equal(await reason(),'resume-conflict');assert.equal(await count('LMSSetValue'),0);
      const previous=await saved();assert.equal(previous['cmi.core.score.raw'],'100');
      if(mode==='replace-score-complete'){
        // Complete real local practice before explicitly replacing the conflicting old attempt.
        await open(1);await answer(0);await open(2);await answer(0);await key('#training-continue');await end();
        assert.deepEqual(await state(),{answered:2,correct:1,complete:'true',passed:'false'});
        assert.equal(await count('LMSSetValue'),0);
      }
      await key('#scorm-replace');
      if(mode==='replace-score-refused'||mode==='replace-score-commit-refused'){
        assert.equal(await reason(),'save-failed');
        assert.equal(await inner('d.querySelector("#scorm-panel").dataset.unsaved'),'true');
        const clearRefused=mode==='replace-score-refused';
        assert((await inner('d.querySelector("#scorm-error").textContent')).includes(clearRefused?'405':'101'));
        assert.deepEqual(await saved(),previous,'a refused clear or Commit must not replace committed progress');
        assert.equal(await count('LMSCommit'),clearRefused?0:1);
        const attempted=await evaluate('harness.calls.filter(c=>c.name==="LMSSetValue").map(c=>c.args)');
        assert.deepEqual(attempted[0],['cmi.core.score.raw',''],'clear the old grade before writing replacement fields');
        if(clearRefused)assert.equal(attempted.length,1,'no replacement field follows a refused clear');
        const writes=await count('LMSSetValue'),commits=await count('LMSCommit');await open(1);
        assert.equal(await count('LMSSetValue'),writes,'local practice cannot silently retry a failed replacement');
        assert.equal(await count('LMSCommit'),commits);
        await key('#scorm-retry');
      }
      assert.equal(await reason(),'saved');
      assert.equal(await inner('d.querySelector("#scorm-panel").dataset.unsaved'),'false');
      const replacement=await saved();
      const writes=await evaluate('harness.calls.filter(c=>c.name==="LMSSetValue").map(c=>c.args)');
      const blankWrites=writes.filter(args=>args[0]==='cmi.core.score.raw'&&args[1]==='').length;
      if(mode==='replace-score-complete'){
        assert.equal(replacement['cmi.core.lesson_status'],'failed');
        assert.equal(replacement['cmi.core.score.raw'],'50');
        assert.equal(JSON.parse(replacement['cmi.suspend_data']).a,'00');
        assert.equal(blankWrites,0,'a complete replacement writes its actual grade without blanking it first');
      }else{
        assert.equal(replacement['cmi.core.lesson_status'],'incomplete');
        assert.equal(replacement['cmi.core.score.raw'],'','an incomplete or zero-quiz replacement has no grade');
        assert.equal(JSON.parse(replacement['cmi.suspend_data']).a,language==='empty'?'':'--');
        assert.deepEqual(writes[0],['cmi.core.score.raw','']);
        assert.equal(blankWrites,mode.endsWith('-refused')?2:1,'retain the pending clear until Commit succeeds');
        assert(!writes.some(args=>['cmi.core.score.min','cmi.core.score.max'].includes(args[0])),
          'replacement must not clear or require optional score bounds');
      }
      assert.equal(replacement['cmi.core.score.min'],'0');
      assert.equal(replacement['cmi.core.score.max'],'100');
      await key('#scorm-exit');
      const afterFinish=await evaluate('harness.calls.filter(c=>c.name==="LMSSetValue"&&c.args[0]==="cmi.core.score.raw"&&c.args[1]==="").length');
      assert.equal(afterFinish,blankWrites,'accepted replacement Commit clears the pending blank request');
    }else if(language==='empty'){
      await until('zero question tracking',async()=>(await reason())==='saved');assert.equal(await inner('w.CtTraining.questionCount'),0);await end();
      assert.equal((await saved())['cmi.core.lesson_status'],'completed');assert(!('cmi.core.score.raw' in await saved()));assert.equal((await state()).passed,'none');await key('#scorm-exit');
    }else if(language==='many'){
      await until('maximum question tracking',async()=>(await reason())==='saved');await open(256);await answer(7);
      const resume=(await saved())['cmi.suspend_data'];assert(resume.length<=4096);const parsed=JSON.parse(resume);assert.equal(parsed.a.length,256);assert.equal(parsed.s.length,256);assert.equal(parsed.a[255],'7');
      assert.equal((await saved())['cmi.core.lesson_status'],'incomplete');await key('#scorm-exit');
    }
    assert.deepEqual(await evaluate('harness.invalid'),[]);
    const calls=await evaluate('harness.calls');
    for(const call of calls.filter(c=>c.name==='LMSSetValue'&&c.args[0]==='cmi.core.session_time'))assert(/^\d{4}:\d{2}:\d{2}\.\d{2}$/.test(call.args[1]));
    const failures=events.filter(e=>e.sessionId===sessionId&&(e.method==='Runtime.exceptionThrown'||e.method==='Page.javascriptDialogOpening'));assert.deepEqual(failures,[]);
    const urls=events.filter(e=>e.sessionId===sessionId&&e.method==='Network.requestWillBeSent').map(e=>e.params.request.url);assert(urls.every(u=>u.startsWith(origin+'/')||u.startsWith('data:image/')),JSON.stringify(urls));
    reports.push({language,mode,browser:version.product,passed:true,calls,committed:await saved()});
    await command('Target.closeTarget',{targetId});
  }
  await fs.writeFile(path.join(fixtures,'scorm-browser-report.json'),JSON.stringify(reports,null,2));
  console.log('PASS: actual exported SCORM player with owned fake LMS, resume, grading, failure, practice and zero/256-question routes. No actual LMS interoperability claim.');

} catch(error) {
  await fs.writeFile(path.join(fixtures,'scorm-browser-failed-'+Date.now()+'.json'),JSON.stringify({error:String(error.stack||error),completed:reports},null,2),{flag:'wx'});
  throw error;
} finally {
  if (socket?.readyState === WebSocket.OPEN) {
    try { await command('Browser.close'); } catch (error) { console.error('Browser close:', error.message); }
  }
  let result = await bounded(exit, 10000, null);
  if (!result && !exited) {
    // This handle belongs only to the child spawned above, never a browser name.
    child.kill();
    result = await bounded(exit, 10000, null);
  }
  socket?.close();
  for (const job of pending.values()) { clearTimeout(job.timer); job.reject(new Error('Browser test ended')); }
  if (!result) throw new Error('Owned browser did not exit; profile retained: ' + profile);
  const resolved = await fs.realpath(profile);
  assert(resolved.startsWith(target + path.sep) && path.basename(resolved).startsWith('html-browser-profile-'));
  assert.equal(await fs.readFile(path.join(resolved, '.owner'), 'utf8'), token);
  await fs.rm(resolved, { recursive: true });
  await new Promise(resolve=>server.close(resolve));
}
