// Generated-file acceptance in an owned headless profile; no desktop input or user profile.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import fs from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const target = await fs.realpath(path.join(root, 'target'));
const fixtures = await fs.realpath(process.argv[2]);
assert(fixtures.startsWith(target + path.sep), 'only explicitly generated target fixtures');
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
  for (const language of ['en', 'de', 'ru']) {
    const directory = await fs.realpath(path.join(fixtures, language));
    assert(directory.startsWith(fixtures + path.sep));
    const expected = JSON.parse(await fs.readFile(path.join(directory, '.training-fixture.json'), 'utf8'));
    assert(['generated-training-v1', 'generated-training-v2', 'generated-training-v3'].includes(expected.fixture));
    const multiline = expected.fixture !== 'generated-training-v1';
    const { targetId } = await command('Target.createTarget', { url: 'about:blank' });
    const { sessionId } = await command('Target.attachToTarget', { targetId, flatten: true });
    const cdp = (method, params) => command(method, params, sessionId);
    const evaluate = async (expression, userGesture = false) => {
      const value = await cdp('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true, userGesture });
      assert(!value.exceptionDetails, JSON.stringify(value.exceptionDetails));
      return value.result.value;
    };
    async function key(selector, space = false) {
      assert(await evaluate(`(() => { const e=document.querySelector(${JSON.stringify(selector)}); if(!e || e.disabled || e.closest('[hidden]'))return false; e.focus();return document.activeElement===e; })()`));
      const key = space ? ' ' : 'Enter', code = space ? 'Space' : 'Enter', vk = space ? 32 : 13;
      await cdp('Input.dispatchKeyEvent', {type:'keyDown',key,code,windowsVirtualKeyCode:vk,text:space?' ':'\r'});
      await cdp('Input.dispatchKeyEvent', {type:'keyUp',key,code,windowsVirtualKeyCode:vk});
    }
    async function multilinePrompt(selector) {
      const prompt = expected.questions[1].prompt;
      assert.equal(prompt.split('\n').length, 2, 'fixture contains one deliberate newline');
      const geometry = await evaluate(`(() => {
        const element = document.querySelector(${JSON.stringify(selector)});
        if (!element || element.childNodes.length !== 1 || element.firstChild.nodeType !== Node.TEXT_NODE) {
          throw new Error('Expected the exported plain-text question');
        }
        const text = element.firstChild;
        let offset = 0;
        const lines = text.data.split('\\n').map(line => {
          const range = document.createRange();
          range.setStart(text, offset);
          range.setEnd(text, offset + line.length);
          offset += line.length + 1;
          return Array.from(range.getClientRects(), rect => ({
            left: rect.left, top: rect.top, width: rect.width, height: rect.height
          })).filter(rect => rect.width > 0 && rect.height > 0);
        });
        return { text: text.data, availableWidth: element.parentElement.clientWidth, lines };
      })()`);
      assert.equal(geometry.text, prompt, 'newlines and authored markup remain literal text');
      assert.deepEqual(geometry.lines.map(line => line.length), [1, 1],
        selector + ': neither authored line wraps naturally');
      const [first, second] = geometry.lines.map(line => line[0]);
      assert(geometry.availableWidth > first.width + second.width + 32,
        selector + ': the container could fit both short lines without wrapping');
      assert(second.top >= first.top + Math.min(first.height, second.height) * 0.8,
        selector + ': the authored newline must visibly place the second line below the first');
    }
    const state = () => evaluate(`(() => { const d=document.querySelector('#training-status').dataset;
      return {answered:Number(d.answered),correct:Number(d.correct),complete:d.complete,passed:d.passed}; })()`);
    async function answer(index) {
      await key(`#question-form input[name="training-choice"][value="${index}"]`,true);
      await key('#training-submit');
    }
    await cdp('Page.enable'); await cdp('Runtime.enable'); await cdp('Network.enable');
    await cdp('Network.setBlockedURLs',{urls:['http://*','https://*']});
    await cdp('Emulation.setDeviceMetricsOverride',{width:1280,height:1000,deviceScaleFactor:1,mobile:false});
    await cdp('Page.navigate',{url:pathToFileURL(path.join(directory,'index.html')).href});
    await until('local training media ready',()=>evaluate('document.querySelector("video")?.readyState>=2 && !!document.querySelector("#training-status")?.dataset.complete'));
    assert.equal(await evaluate('video.duration'),expected.duration);
    assert.equal(await evaluate('video.paused'),true);
    assert.equal(await evaluate('document.documentElement.lang'),language);
    assert.equal(await evaluate('document.querySelectorAll("#question-list button[data-open-question]").length'),2);
    assert.deepEqual(await state(),{answered:0,correct:0,complete:'false',passed:'false'});
    assert.equal(await evaluate('document.querySelectorAll("img").length'),0,'authored image syntax is literal text');
    if (multiline) await multilinePrompt('#question-list button[data-open-question="2"]');
    // Real ended event after skipping questions does not complete the attempt.
    await evaluate('video.currentTime=5.8');
    await until('skip seek',()=>evaluate('!video.seeking'));
    await evaluate('video.play()',true); await until('skipped end',()=>evaluate('video.ended'));
    assert.deepEqual(await state(),{answered:0,correct:0,complete:'false',passed:'false'});
    await key('#training-restart');
    await until('restart seek',()=>evaluate('!video.seeking && video.currentTime===0'));
    assert.equal(await evaluate('video.paused'),true);
    // Natural forward playback pauses at each unanswered cue.
    await evaluate('video.play()',true);
    await until('first automatic question',()=>evaluate('video.paused && !document.querySelector("#question-panel").hidden'));
    assert((await evaluate('document.querySelector("#question-panel").textContent')).includes(expected.questions[0].prompt));
    await answer(0);
    assert.deepEqual(await state(),{answered:1,correct:0,complete:'false',passed:'false'});
    assert((await evaluate('document.querySelector("#question-panel").textContent')).includes('Incorrect & one'));
    await key('#question-list button[data-open-question="1"]');
    assert.equal(await evaluate('document.querySelector("#training-submit").disabled'),true,'submitted answer remains final');
    await key('#training-continue');
    await until('second automatic question',()=>evaluate('video.paused && !document.querySelector("#question-panel").hidden && document.querySelector("#question-panel").textContent.includes("Two </script> plain")'));
    if (multiline) await multilinePrompt('#question-prompt');
    await answer(0); await key('#training-continue');
    await until('first attempt end',()=>evaluate('video.ended'));
    assert.deepEqual(await state(),{answered:2,correct:1,complete:'true',passed:'false'});
    // Explicit restart, keyboard questions and a second successful attempt.
    await key('#training-restart'); await until('second restart',()=>evaluate('!video.seeking && video.currentTime===0'));
    await key('#question-list button[data-open-question="1"]'); await answer(1);
    await key('#question-list button[data-open-question="2"]'); await answer(0);
    assert.deepEqual(await state(),{answered:2,correct:2,complete:'false',passed:'true'});
    await key('#training-continue'); await evaluate('video.currentTime=5.8');
    await until('second attempt end',()=>evaluate('video.ended'));
    assert.deepEqual(await state(),{answered:2,correct:2,complete:'true',passed:'true'});
    // Navigation and captions remain keyboard controls; seeking preserves pause.
    await key('#training-restart'); await until('navigation reset',()=>evaluate('!video.seeking && video.currentTime===0'));
    await key('#hotspot-overlay button[data-hotspot-id="3"]');
    assert.equal(await evaluate('video.currentTime'),5); assert.equal(await evaluate('video.paused'),true);
    await key('button[data-start="0"]');
    await until('chapter return',()=>evaluate('!video.seeking && video.currentTime===0'));
    assert.equal(await evaluate('video.paused'),true);
    assert.equal(await evaluate('video.textTracks[0].mode'),'showing');
    await key('#captions-toggle'); assert.equal(await evaluate('video.textTracks[0].mode'),'disabled');
    await key('#captions-toggle'); assert.equal(await evaluate('video.textTracks[0].mode'),'showing');
    // Force a letterboxed video element; overlay geometry follows the contained image.
    await evaluate('video.style.width="640px";video.style.height="360px";video.style.maxWidth="none"');
    await until('letterboxed overlay',async()=>{
      const g=await evaluate(`(() => {const v=video.getBoundingClientRect(),h=document.querySelector('#hotspot-overlay button').getBoundingClientRect();return {vx:v.x,vy:v.y,vw:v.width,vh:v.height,x:h.x,y:h.y,w:h.width,h:h.height};})()`);
      return Math.abs(g.w-144)<1 && Math.abs(g.h-90)<1 && Math.abs(g.x-(g.vx+80+120))<1 && Math.abs(g.y-(g.vy+72))<1;
    });
    await cdp('Emulation.setDeviceMetricsOverride',{width:900,height:1000,deviceScaleFactor:1,mobile:false});
    await until('resize stable overlay',()=>evaluate('Math.abs(document.querySelector("#hotspot-overlay button").getBoundingClientRect().width-144)<1'));
    const screenshot=await cdp('Page.captureScreenshot',{format:'png',captureBeyondViewport:false});
    await fs.writeFile(path.join(directory,'training-page.png'),Buffer.from(screenshot.data,'base64'));
    const failures=events.filter(e=>e.sessionId===sessionId&&(e.method==='Runtime.exceptionThrown'||e.method==='Page.javascriptDialogOpening'));
    assert.deepEqual(failures,[]);
    const urls=events.filter(e=>e.sessionId===sessionId&&e.method==='Network.requestWillBeSent').map(e=>e.params.request.url);
    const local=pathToFileURL(directory+path.sep).href;
    assert(urls.every(u=>u.startsWith(local)||u.startsWith('data:image/')),JSON.stringify(urls));
    reports.push({language,browser:version.product,passed:true,requests:urls.filter(u=>!u.startsWith('data:')),checks:['native ended and incomplete skip','automatic question pauses','keyboard answer/feedback','immutable first answer','75 percent threshold','restart/completion','hotspot/TOC/captions','letterbox/resize','literal text/local requests',...(multiline ? ['multiline prompt/list geometry'] : [])]});
    if (language === 'en' && expected.fixture === 'generated-training-v3') {
      const terminal = await fs.realpath(path.join(fixtures, 'en-terminal'));
      assert.equal(path.dirname(terminal), fixtures);
      const eventStart = events.length;
      await cdp('Page.navigate', {url:pathToFileURL(path.join(terminal, 'index.html')).href});
      await until('terminal fixture ready', () => evaluate(
        'document.querySelector("#video")?.readyState >= 2 && !!window.CtTraining'));
      assert.equal(await evaluate('video.duration'), 6);
      const finalTime = await evaluate('Number(document.querySelector("#training-data").content.querySelector(\'[data-question-id="2"]\').dataset.questionTime)');
      assert(finalTime > 5.999999 && finalTime < 6, 'question is authored just inside the terminal interval');
      await evaluate(`(() => {
        window.trustedTrainingEnd = false;
        video.addEventListener('ended', event => { window.trustedTrainingEnd = event.isTrusted; });
      })()`);
      await key('#question-list button[data-open-question="1"]');
      await answer(1);
      await evaluate('video.currentTime=5');
      await until('seek before final question', () => evaluate('!video.seeking && video.currentTime===5'));
      await key('#training-continue');
      await until('native end opens last question', () => evaluate(
        'window.trustedTrainingEnd && video.ended && !document.querySelector("#question-panel").hidden && document.querySelector("#question-panel").dataset.questionId === "2"'));
      assert.deepEqual(await state(),{answered:1,correct:1,complete:'false',passed:'false'});
      await answer(0);
      assert.deepEqual(await state(),{answered:2,correct:2,complete:'true',passed:'true'});
      await key('#training-continue');
      await delay(150);
      assert(await evaluate('video.ended && video.paused && video.currentTime===6 && document.querySelector("#question-panel").hidden'),
        'Continue after the terminal question leaves the finished video at its end');
      await key('#training-restart');
      await until('explicit restart after terminal question', () => evaluate('!video.seeking && video.paused && video.currentTime===0'));
      assert.deepEqual(await state(),{answered:0,correct:0,complete:'false',passed:'false'});
      const terminalEvents = events.slice(eventStart).filter(e=>e.sessionId===sessionId);
      assert(!terminalEvents.some(e=>e.method==='Runtime.exceptionThrown'||e.method==='Page.javascriptDialogOpening'));
      const terminalLocal = pathToFileURL(terminal + path.sep).href;
      assert(terminalEvents.filter(e=>e.method==='Network.requestWillBeSent').every(e=>
        e.params.request.url.startsWith(terminalLocal)||e.params.request.url.startsWith('data:image/')));
      reports.at(-1).checks.push('native end opens terminal question; Continue stays ended');
    }
    await command('Target.closeTarget',{targetId});
  }
  await fs.writeFile(path.join(fixtures,'training-browser-report.json'),JSON.stringify(reports,null,2));
  console.log('PASS: actual offline training exports, keyboard attempts, scoring/completion, hotspots, captions and geometry in EN/DE/RU.');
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
}
