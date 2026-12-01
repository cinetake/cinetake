// Generated-file acceptance in an owned headless profile; no desktop input or user profile.
import assert from 'node:assert/strict';
import { checkCaptions, checkUnsupportedCaptions } from './captions.mjs';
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

// A redundant media notification should not republish the current accessible chapter.
async function checkStableChapter(evaluate) {
  const observation = await evaluate(`(() => {
    const observer = new MutationObserver(() => {});
    observer.observe(document.body, { subtree: true, attributes: true, attributeFilter: ["aria-current"] });
    try {
      const current = () => document.querySelector("button[data-start][aria-current]");
      const active = current();
      const focus = document.activeElement;
      for (let n = 0; n < 30; n++) video.dispatchEvent(new Event("timeupdate"));
      return {
        mutations: observer.takeRecords().length,
        active: active === current(),
        focus: focus === document.activeElement
      };
    } finally {
      observer.disconnect();
    }
  })()`);
  assert.deepEqual(observation, { mutations: 0, active: true, focus: true });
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
    const expected = JSON.parse(await fs.readFile(path.join(directory, '.generated-acceptance.json'), 'utf8'));
    assert.equal(expected.fixture, 'generated-html-acceptance-v1');
    assert.equal(expected.language, language);
    const { targetId } = await command('Target.createTarget', { url: 'about:blank' });
    const { sessionId } = await command('Target.attachToTarget', { targetId, flatten: true });
    const cdp = (method, params) => command(method, params, sessionId);
    const evaluate = async (expression, userGesture = false) => {
      const result = await cdp('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true, userGesture });
      assert(!result.exceptionDetails, JSON.stringify(result.exceptionDetails));
      return result.result.value;
    };
    await cdp('Page.enable');
    await cdp('Runtime.enable');
    await cdp('Network.enable');
    await cdp('Network.setBlockedURLs', { urls: ['http://*', 'https://*'] });
    await cdp('Emulation.setDeviceMetricsOverride', { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
    const url = pathToFileURL(path.join(directory, 'index.html')).href;
    await cdp('Page.navigate', { url });
    await until('local video metadata', () => evaluate('document.querySelector("video")?.readyState >= 2'));
    const initial = await evaluate('({title: document.title, language: document.documentElement.lang, duration: video.duration, paused: video.paused, time: video.currentTime, controls: video.controls, autoplay: video.autoplay, images: document.images.length, buttons: [...document.querySelectorAll("button[data-start]")].map(b => ({text: b.textContent, start: Number(b.dataset.start), end: Number(b.dataset.end)})), active: document.querySelectorAll("[aria-current]").length})');
    assert.equal(initial.title, expected.title);
    assert.equal(initial.language, language);
    assert(Math.abs(initial.duration - expected.duration) < 0.01);
    assert(initial.paused && initial.controls && !initial.autoplay);
    assert.equal(initial.time, 0);
    assert.equal(initial.images, 0, 'labels must remain text');
    assert.equal(initial.active, 0, 'no synthetic chapter before the first marker');
    assert.deepEqual(initial.buttons.map(x => x.text), expected.labels);
    assert.deepEqual(initial.buttons.map(x => x.start), expected.starts);
    assert.deepEqual(initial.buttons.map(x => x.end), expected.ends);

    const pausedSeek = await evaluate('(() => { document.querySelectorAll("button[data-start]")[1].click(); return { after: video.currentTime, paused: video.paused }; })()', true);
    assert.equal(pausedSeek.paused, true, 'chapter navigation preserves paused state');
    assert.equal(pausedSeek.after, 1.5, 'the paused click itself seeks');
    await until('paused chapter seek', () => evaluate('!video.seeking && video.readyState >= 2'));
    assert.equal(await evaluate('video.currentTime'), 1.5);
    assert.equal(await evaluate('video.paused'), true);
    assert.deepEqual(await evaluate('[...document.querySelectorAll("button[data-start]")].map(b => b.getAttribute("aria-current"))'), [null, 'true', null]);
    // Natural Tab traversal includes the browser's native video controls.
    for (let tab = 0; tab < 24; tab += 1) {
      if (await evaluate('document.activeElement.dataset.start === "0.5"')) break;
      await cdp('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Tab', code: 'Tab', windowsVirtualKeyCode: 9 });
      await cdp('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Tab', code: 'Tab', windowsVirtualKeyCode: 9 });
    }
    assert.equal(await evaluate('document.activeElement.dataset.start'), '0.5');
    await cdp('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Tab', code: 'Tab', windowsVirtualKeyCode: 9 });
    await cdp('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Tab', code: 'Tab', windowsVirtualKeyCode: 9 });
    assert.equal(await evaluate('document.activeElement.dataset.start'), '1.5');
    await cdp('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Tab', code: 'Tab', modifiers: 8, windowsVirtualKeyCode: 9 });
    await cdp('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Tab', code: 'Tab', modifiers: 8, windowsVirtualKeyCode: 9 });
    assert.equal(await evaluate('document.activeElement.dataset.start'), '0.5');
    // Enter's text supplies the native keypress/default button activation.
    await cdp('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Enter', code: 'Enter', text: '\r', unmodifiedText: '\r', windowsVirtualKeyCode: 13 });
    await cdp('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13 });
    await until('keyboard chapter seek', () => evaluate('!video.seeking && video.currentTime === 0.5'));
    assert.equal(await evaluate('video.paused'), true);
    await evaluate('video.currentTime = 0.25');
    await until('before-first seek', () => evaluate('!video.seeking && document.querySelectorAll("[aria-current]").length === 0'));
    await evaluate('video.play()', true);
    await until('actual playing video', () => evaluate('!video.paused && video.currentTime > 0.25'));
    const playingSeek = await evaluate('(() => { const before = video.currentTime; document.querySelectorAll("button[data-start]")[1].click(); return { before, after: video.currentTime, paused: video.paused }; })()');
    assert(playingSeek.before < 1.4, 'test begins before the target chapter');
    assert.equal(playingSeek.after, 1.5, 'the click itself seeks, not natural playback');
    assert.equal(playingSeek.paused, false);
    await until('playing chapter seek', () => evaluate('!video.seeking && video.currentTime >= 1.5'));
    assert.equal(await evaluate('video.paused'), false, 'chapter navigation preserves playing state');
    await evaluate('video.pause(); video.currentTime = 2.5');
    await until('exact next boundary', () => evaluate('!video.seeking && document.querySelectorAll("button[data-start]")[2].getAttribute("aria-current") === "true"'));
    assert.deepEqual(await evaluate('[...document.querySelectorAll("button[data-start]")].map(b => b.getAttribute("aria-current"))'), [null, null, 'true']);
    await checkStableChapter(evaluate);
    const captionReport = expected.captions ? await checkCaptions({ expected: expected.captions, language, target, cdp, evaluate, until }) : null;
    await evaluate('document.querySelectorAll("button[data-start]")[0].focus()');
    const screenshot = await cdp('Page.captureScreenshot', { format: 'png', captureBeyondViewport: false });
    await fs.writeFile(path.join(target, 'ui-screens', (expected.captions ? 'phase13-html-caption-player-' : 'phase13-html-player-') + language + '.png'), Buffer.from(screenshot.data, 'base64'));
    const failures = events.filter(event => event.sessionId === sessionId &&
      (event.method === 'Runtime.exceptionThrown' || event.method === 'Page.javascriptDialogOpening'));
    assert.deepEqual(failures, []);
    const requests = events.filter(event => event.sessionId === sessionId && event.method === 'Network.requestWillBeSent');
    // Chromium's native video controls also request their built-in data images.
    const requestUrls = requests.map(event => event.params.request.url);
    const packagePrefix = pathToFileURL(directory + path.sep).href;
    assert(requestUrls.every(url => url.startsWith(packagePrefix) || url.startsWith('data:image/')),
      'no network or other-file requests: ' + JSON.stringify(requestUrls.filter(url => !url.startsWith('data:'))));
    reports.push({ language, browser: version.product, initial, captions: captionReport,
      requests: requestUrls.filter(url => !url.startsWith('data:')),
      inlineImageRequests: requestUrls.filter(url => url.startsWith('data:image/')).length, passed: true });
    if (expected.captions) {
      const { targetId: fallbackId } = await command('Target.createTarget', { url:'about:blank' });
      const { sessionId: fallbackSession } = await command('Target.attachToTarget', { targetId:fallbackId, flatten:true });
      const fallbackCdp = (method,params) => command(method,params,fallbackSession);
      const fallbackEvaluate = async (expression,userGesture=false) => {
        const result = await fallbackCdp('Runtime.evaluate',{expression,returnByValue:true,awaitPromise:true,userGesture});
        assert(!result.exceptionDetails,JSON.stringify(result.exceptionDetails));
        return result.result.value;
      };
      await fallbackCdp('Page.enable');
      await fallbackCdp('Runtime.enable');
      await fallbackCdp('Network.enable');
      await fallbackCdp('Network.setBlockedURLs',{urls:['http://*','https://*']});
      await fallbackCdp('Page.addScriptToEvaluateOnNewDocument',{
        source:'Object.defineProperty(globalThis, "VTTCue", {value:undefined,configurable:true});'
      });
      await fallbackCdp('Page.navigate',{url});
      await until('unsupported-page metadata',() => fallbackEvaluate('document.querySelector("video")?.readyState >= 2'));
      reports.at(-1).captionsUnsupported = await checkUnsupportedCaptions({
        expected:expected.captions,cdp:fallbackCdp,evaluate:fallbackEvaluate,until
      });
      assert.deepEqual(events.filter(e => e.sessionId === fallbackSession &&
        (e.method === 'Runtime.exceptionThrown' || e.method === 'Page.javascriptDialogOpening')),[]);
      const urls = events.filter(e => e.sessionId === fallbackSession && e.method === 'Network.requestWillBeSent').map(e => e.params.request.url);
      assert(urls.every(u => u.startsWith(packagePrefix) || u.startsWith('data:image/')),
        'unsupported fallback remains package-local: '+JSON.stringify(urls));
      reports.at(-1).captionsUnsupported.requests = urls.filter(u => !u.startsWith('data:'));
      await command('Target.closeTarget',{targetId:fallbackId});
    }
    await command('Target.closeTarget', { targetId });
  }
  await fs.writeFile(path.join(fixtures, 'browser-report.json'), JSON.stringify(reports, null, 2));
  console.log('PASS: generated file:// video, exact TOC clocks, escaped labels, paused/playing and keyboard navigation in EN/DE/RU.');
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
