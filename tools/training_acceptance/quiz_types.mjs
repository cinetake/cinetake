// Generated quiz-type acceptance in an owned headless profile; no desktop input or user profile.
// Usage: node tools/training_acceptance/quiz_types.mjs <printed QUIZ_TYPE_BROWSER_FIXTURES directory>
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

// A minimal in-page SCORM 1.2 API; the seed is the previous launch's committed data.
const fakeLms = seed => `(() => {
  const seed = ${JSON.stringify(seed)};
  const values = { 'cmi.core.lesson_mode': 'normal', 'cmi.core.credit': 'credit',
    'cmi.core.entry': seed ? 'resume' : 'ab-initio', 'cmi.core.lesson_status': 'not attempted',
    'cmi.suspend_data': '', 'cmi.core.lesson_location': '', 'cmi.core.score._children': 'raw,min,max',
    ...(seed || {}) };
  let code = '0';
  const lms = window.fakeLms = { committed: null };
  window.API = {
    LMSInitialize: () => 'true',
    LMSFinish: () => 'true',
    LMSGetValue: key => { if (key in values) { code = '0'; return values[key]; } code = '401'; return ''; },
    LMSSetValue: (key, value) => { values[key] = value; code = '0'; return 'true'; },
    LMSCommit: () => { lms.committed = { ...values }; code = '0'; return 'true'; },
    LMSGetLastError: () => code,
    LMSGetErrorString: () => '',
    LMSGetDiagnostic: () => ''
  };
})();`;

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

  async function page(directory, injected) {
    const { targetId } = await command('Target.createTarget', { url: 'about:blank' });
    const { sessionId } = await command('Target.attachToTarget', { targetId, flatten: true });
    const cdp = (method, params) => command(method, params, sessionId);
    const evaluate = async (expression, userGesture = false) => {
      const value = await cdp('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true, userGesture });
      assert(!value.exceptionDetails, JSON.stringify(value.exceptionDetails));
      return value.result.value;
    };
    async function key(selector, space = false) {
      assert(await evaluate(`(() => { const e=document.querySelector(${JSON.stringify(selector)}); if(!e || e.disabled || e.closest('[hidden]'))return false; e.focus();return document.activeElement===e; })()`), selector);
      const key = space ? ' ' : 'Enter', code = space ? 'Space' : 'Enter', vk = space ? 32 : 13;
      await cdp('Input.dispatchKeyEvent', {type:'keyDown',key,code,windowsVirtualKeyCode:vk,text:space?' ':'\r'});
      await cdp('Input.dispatchKeyEvent', {type:'keyUp',key,code,windowsVirtualKeyCode:vk});
    }
    await cdp('Page.enable'); await cdp('Runtime.enable'); await cdp('Network.enable');
    await cdp('Network.setBlockedURLs', {urls:['http://*','https://*']});
    await cdp('Emulation.setDeviceMetricsOverride', {width:1100,height:1000,deviceScaleFactor:1,mobile:false});
    if (injected) await cdp('Page.addScriptToEvaluateOnNewDocument', {source: injected});
    await cdp('Page.navigate', {url:pathToFileURL(path.join(directory,'index.html')).href});
    await until('local quiz media ready', () => evaluate('document.querySelector("video")?.readyState>=2 && !!window.CtTraining'));
    const open = id => key(`#question-list button[data-open-question="${id}"]`);
    const toggle = index => key(`#question-form input[name="training-choice"][value="${index}"]`, true);
    const state = () => evaluate(`(() => { const d=document.querySelector('#training-status').dataset;
      return {answered:Number(d.answered),correct:Number(d.correct),points:Number(d.points),complete:d.complete,passed:d.passed}; })()`);
    const panel = () => evaluate(`(() => {
      const inputs = Array.from(document.querySelectorAll('#question-choices input'));
      const fieldset = document.querySelector('#question-form fieldset');
      const hint = document.querySelector('#question-hint');
      return { types: inputs.map(input => input.type), names: inputs.map(input => input.name),
        labels: inputs.map(input => input.parentElement.textContent), checked: inputs.map(input => input.checked),
        disabled: inputs.map(input => input.disabled), describedBy: fieldset.getAttribute('aria-describedby'),
        hint: hint ? hint.textContent : null, hintInFieldset: !!hint && fieldset.contains(hint),
        feedback: document.querySelector('#question-feedback').textContent };
    })()`);
    const finish = async () => {
      const failures = events.filter(e => e.sessionId === sessionId &&
        (e.method === 'Runtime.exceptionThrown' || e.method === 'Page.javascriptDialogOpening'));
      assert.deepEqual(failures, []);
      const local = pathToFileURL(directory + path.sep).href;
      const urls = events.filter(e => e.sessionId === sessionId && e.method === 'Network.requestWillBeSent')
        .map(e => e.params.request.url);
      assert(urls.every(u => u.startsWith(local) || u.startsWith('data:image/')), JSON.stringify(urls));
      await command('Target.closeTarget', {targetId});
    };
    return { cdp, evaluate, key, open, toggle, state, panel, finish };
  }

  for (const language of ['en', 'de', 'ru']) {
    const directory = await fs.realpath(path.join(fixtures, language));
    assert(directory.startsWith(fixtures + path.sep));
    const expected = JSON.parse(await fs.readFile(path.join(directory, '.quiz-fixture.json'), 'utf8'));
    assert.equal(expected.fixture, 'generated-quiz-types-v1');
    const labels = expected.labels;
    const p = await page(directory);
    assert.equal(await p.evaluate('document.documentElement.lang'), language);
    assert.equal(await p.evaluate('video.duration'), expected.duration);
    assert.deepEqual(await p.evaluate(`Array.from(document.querySelector('#training-data').content
      .querySelectorAll('[data-question-id]'), e => [e.dataset.questionId, e.dataset.kind ?? null, e.dataset.weight ?? null, e.dataset.correct])`),
      [['1', null, null, '1'], ['2', 'multiple', '3', '0 2'], ['3', 'true-false', '2', '1']]);
    assert.deepEqual(await p.state(), {answered:0,correct:0,points:0,complete:'false',passed:'false'});
    assert.equal(await p.evaluate('document.querySelector("#training-score").textContent'), '0 / 6 (0%)');

    // Multiple answers: checkboxes with an associated hint; empty submissions are refused.
    await p.open(2);
    let shown = await p.panel();
    assert.deepEqual(shown.types, ['checkbox', 'checkbox', 'checkbox']);
    assert.deepEqual(shown.names, ['training-choice', 'training-choice', 'training-choice']);
    assert.deepEqual(shown.labels, ['Red <b>', 'Green & co', 'Blue']);
    assert.equal(shown.hint, labels.selectAll);
    assert.equal(shown.describedBy, 'question-hint');
    assert(shown.hintInFieldset);
    await p.key('#training-submit');
    assert.equal((await p.panel()).feedback, labels.select);
    assert.equal(await p.evaluate('document.activeElement.matches(\'#question-choices input[value="0"]\')'), true);
    assert.equal((await p.state()).answered, 0);
    // All or nothing: a subset of the correct answers scores nothing and is final.
    await p.toggle(0);
    await p.key('#training-submit');
    assert.deepEqual(await p.state(), {answered:1,correct:0,points:0,complete:'false',passed:'false'});
    shown = await p.panel();
    assert.deepEqual(shown.checked, [true, false, false]);
    assert.deepEqual(shown.disabled, [true, true, true]);
    assert(shown.feedback.startsWith(labels.incorrect));
    assert.equal(await p.evaluate('document.querySelector("#training-submit").disabled'), true);
    await p.key('#training-restart');
    await until('restart', () => p.evaluate('!video.seeking && video.currentTime===0'));
    assert.deepEqual(await p.state(), {answered:0,correct:0,points:0,complete:'false',passed:'false'});
    await p.open(2);
    await p.toggle(0); await p.toggle(2);
    // Space toggles a checkbox off again; the final selection is what counts.
    await p.toggle(1); await p.toggle(1);
    await p.key('#training-submit');
    assert.deepEqual(await p.state(), {answered:1,correct:1,points:3,complete:'false',passed:'false'});
    assert((await p.panel()).feedback.startsWith(labels.correct));

    // True/false: two radios with the export language's fixed labels and no hint.
    await p.open(3);
    shown = await p.panel();
    assert.deepEqual(shown.types, ['radio', 'radio']);
    assert.deepEqual(shown.labels, [labels.true, labels.false]);
    assert.equal(shown.hint, null);
    assert.equal(shown.describedBy, null);
    await p.toggle(1);
    await p.key('#training-submit');
    assert.deepEqual(await p.state(), {answered:2,correct:2,points:5,complete:'false',passed:'false'});

    // Single choice keeps its radios; the weighted total decides the result.
    await p.open(1);
    shown = await p.panel();
    assert.deepEqual(shown.types, ['radio', 'radio']);
    assert.deepEqual(shown.labels, ['Wrong <one>', 'Right & one']);
    await p.toggle(0);
    await p.key('#training-submit');
    assert.deepEqual(await p.state(), {answered:3,correct:2,points:5,complete:'false',passed:'true'});
    const number = new Intl.NumberFormat(language);
    assert.equal(await p.evaluate('document.querySelector("#training-score").textContent'),
      `${number.format(5)} / ${number.format(6)} (${number.format(83)}%)`);

    // The delivery interface uses ascending choice arrays for multiple answers.
    const snapshot = await p.evaluate('CtTraining.snapshot()');
    assert.deepEqual(snapshot.answers, [0, [0, 2], 1]);
    assert.deepEqual(await p.evaluate('CtTraining.summarize(CtTraining.snapshot())'),
      {questions:3,answered:3,correct:2,points:5,maxPoints:6,complete:false,passed:true,score:83});
    for (const answers of [[0, 2, 1], [0, [2, 0], 1], [0, [], 1], [0, [0, 0], 1], [0, [0, 3], 1], [[0], [0, 2], 1], [0, [0, 2], [1]], [0, [0.5], 1]]) {
      assert.equal(await p.evaluate(`CtTraining.validate(${JSON.stringify({...snapshot, answers})})`), false, JSON.stringify(answers));
    }
    // Weighted pass where an unweighted count would fail: only the 3-point question is right.
    const weighted = {...snapshot, answers: [0, [0, 2], 0]};
    assert.deepEqual(await p.evaluate(`CtTraining.summarize(${JSON.stringify(weighted)})`),
      {questions:3,answered:3,correct:1,points:3,maxPoints:6,complete:false,passed:true,score:50});
    assert.equal(await p.evaluate(`CtTraining.restore(${JSON.stringify(weighted)})`), true);
    assert.deepEqual(await p.state(), {answered:3,correct:1,points:3,complete:'false',passed:'true'});
    // A superset of the correct answers is wrong too.
    const superset = {...snapshot, answers: [1, [0, 1, 2], 0]};
    assert.deepEqual(await p.evaluate(`CtTraining.summarize(${JSON.stringify(superset)})`),
      {questions:3,answered:3,correct:1,points:1,maxPoints:6,complete:false,passed:false,score:16});
    assert.equal(await p.evaluate(`CtTraining.restore(${JSON.stringify(superset)})`), true);
    await p.open(2);
    assert.deepEqual((await p.panel()).checked, [true, true, true]);
    assert.equal(await p.evaluate('document.querySelectorAll("img, b").length'), 0, 'authored markup is literal text');
    if (language === 'en') {
      const image = await p.cdp('Page.captureScreenshot', {format:'png',captureBeyondViewport:false});
      await fs.writeFile(path.join(directory, 'quiz-types-page.png'), Buffer.from(image.data, 'base64'));
    }
    await p.finish();
    reports.push({language, browser: version.product, passed: true, checks: ['checkbox/hint rendering',
      'empty and partial multiple answers', 'localized true/false radios', 'weighted score/pass',
      'snapshot/validate/summarize/restore arrays', 'literal text/local requests']});
  }

  // SCORM resume: multiple answers survive an LMS round trip in the canonical token form.
  const scorm = await fs.realpath(path.join(fixtures, 'scorm-en'));
  assert.equal(path.dirname(scorm), fixtures);
  let p = await page(scorm, fakeLms(null));
  const reason = () => p.evaluate('document.querySelector("#scorm-panel").dataset.reason');
  const committed = () => p.evaluate('window.fakeLms.committed');
  await until('initial SCORM save', async () => (await reason()) === 'saved');
  await p.open(2); await p.toggle(0); await p.toggle(2); await p.key('#training-submit');
  assert.equal(JSON.parse((await committed())['cmi.suspend_data']).a, '-x05-');
  await p.open(3); await p.toggle(1); await p.key('#training-submit');
  await p.open(1); await p.toggle(0); await p.key('#training-submit');
  assert.equal(JSON.parse((await committed())['cmi.suspend_data']).a, '0x051');
  await p.key('#training-continue');
  await p.evaluate('video.currentTime=5.8');
  await until('seek near end', () => p.evaluate('!video.seeking'));
  await p.evaluate('video.play()', true);
  await until('quiz end', () => p.evaluate('video.ended'));
  await until('final checkpoint', async () => (await committed())['cmi.core.lesson_status'] === 'passed');
  const saved = await committed();
  assert.equal(saved['cmi.core.score.raw'], '83');
  await p.finish();
  const seed = {};
  for (const key of ['cmi.suspend_data', 'cmi.core.lesson_status', 'cmi.core.lesson_location']) seed[key] = saved[key];
  p = await page(scorm, fakeLms(seed));
  await until('resumed SCORM save', async () => (await reason()) === 'saved');
  assert.deepEqual((await p.evaluate('CtTraining.snapshot()')).answers, [0, [0, 2], 1]);
  assert.deepEqual(await p.state(), {answered:3,correct:2,points:5,complete:'true',passed:'true'});
  await p.open(2);
  assert.deepEqual((await p.panel()).checked, [true, false, true]);
  await p.finish();
  // A noncanonical or empty multiple-answer token is never silently accepted.
  for (const token of ['0x001', '0x0A1', '0x51', '0x1001']) {
    const state = JSON.parse(seed['cmi.suspend_data']);
    state.a = token;
    p = await page(scorm, fakeLms({...seed, 'cmi.suspend_data': JSON.stringify(state)}));
    await until('refused resume ' + token, async () => (await reason()) === 'resume-conflict');
    assert.deepEqual((await p.evaluate('CtTraining.snapshot()')).answers, [null, null, null]);
    await p.finish();
  }
  reports.push({language: 'en', profile: 'scorm12', browser: version.product, passed: true,
    checks: ['multiple-answer resume token', 'weighted raw score', 'noncanonical token refusal']});
  await fs.writeFile(path.join(fixtures, 'quiz-types-browser-report.json'), JSON.stringify(reports, null, 2));
  console.log('PASS: quiz types (multiple answers, true/false, weights) in EN/DE/RU HTML and SCORM resume.');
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
