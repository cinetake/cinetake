// Generated-file acceptance in an owned headless profile; no desktop input or user profile.
import assert from 'node:assert/strict';
import { assertCaptionPixels, decode } from '../html_export_acceptance/caption_pixels.mjs';
import { spawn } from 'node:child_process';
import { randomUUID, createHash } from 'node:crypto';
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
const reportDirectory = await fs.mkdtemp(path.join(fixtures, 'motion-browser-report-'));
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
  const directory = await fs.realpath(path.join(fixtures, 'player'));
  assert(directory.startsWith(fixtures + path.sep));
  const expected = JSON.parse(await fs.readFile(path.join(fixtures, 'acceptance.json'), 'utf8'));
  assert.equal(expected.fixture, 'generated-motion-html-v1');
  assert.deepEqual(expected.size, [144, 72]);
  assert.deepEqual(expected.output_frame_times_ms, [0, 100]);
  assert.equal(expected.fps,10);
  assert.deepEqual(expected.range_ms,[1000,1200]);
  assert.deepEqual(expected.rgb_before_codec,[28,0,0]);
  assert.equal(expected.caption_text, 'Motion <center> & captions', 'fresh Soft generator is required');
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
  await until('real video metadata and native Soft track', () => evaluate('document.querySelector("video")?.readyState >= 2 && video.textTracks.length === 1'));
  const state = await evaluate(`({ title:document.title, language:document.documentElement.lang,
    duration:video.duration, paused:video.paused, time:video.currentTime,
    size:[video.videoWidth,video.videoHeight],controls:video.controls,autoplay:video.autoplay,
    chapters:[...document.querySelectorAll('button[data-start]')].map(b=>({text:b.textContent,start:Number(b.dataset.start),end:Number(b.dataset.end),active:b.getAttribute('aria-current')})),
    track:{kind:video.textTracks[0].kind,language:video.textTracks[0].language,mode:video.textTracks[0].mode,
      cues:[...video.textTracks[0].cues].map(c=>({start:c.startTime,end:c.endTime,text:c.getCueAsHTML().textContent}))},
    toggle:{text:document.getElementById('captions-toggle').textContent.trim(),pressed:document.getElementById('captions-toggle').getAttribute('aria-pressed')}})`);
  assert.equal(state.title, 'Transform motion blur');
  assert.equal(state.language, 'en');
  assert.equal(state.duration, 0.2);
  assert.deepEqual(state.size, [144,72]);
  assert(state.paused && state.controls && !state.autoplay && state.time === 0);
  assert.deepEqual(state.chapters, [{text:'Motion <center>',start:0,end:0.2,active:'true'}]);
  assert.deepEqual(state.track, {kind:'captions',language:'',mode:'showing',cues:[{start:0,end:0.2,text:expected.caption_text}]});
  assert.equal(state.toggle.pressed, 'true');
  const ax = await cdp('Accessibility.getFullAXTree');
  assert(ax.nodes.some(n=>!n.ignored && n.role?.value==='button' && n.name?.value===state.toggle.text));
  assert(ax.nodes.some(n=>!n.ignored && n.role?.value==='button' && n.name?.value==='Motion <center>'));

  const paint = () => evaluate('new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)))');
  async function seek(time) {
    await evaluate(`video.pause(); video.currentTime=${time}`);
    await until('actual video seek '+time,()=>evaluate(`!video.seeking && video.readyState>=2 && video.currentTime===${time}`));
    await paint();
  }
  const key = async (key, code, number, text) => {
    await cdp('Input.dispatchKeyEvent',{type:'keyDown',key,code,windowsVirtualKeyCode:number,...(text?{text,unmodifiedText:text}:{})});
    await cdp('Input.dispatchKeyEvent',{type:'keyUp',key,code,windowsVirtualKeyCode:number});
  };
  const tabTo = async selector => {
    for(let n=0;n<40 && !await evaluate(`document.activeElement===document.querySelector(${JSON.stringify(selector)})`);n++) await key('Tab','Tab',9);
    assert.equal(await evaluate(`document.activeElement===document.querySelector(${JSON.stringify(selector)})`),true);
  };
  const captionButton = "document.getElementById('captions-toggle')";
  const track = 'video.textTracks[0]';
  await seek(0.15);
  const pausedClick = await evaluate("(() => { document.querySelector('button[data-start]').click(); return {time:video.currentTime,paused:video.paused}; })()",true);
  assert.deepEqual(pausedClick,{time:0,paused:true});
  await seek(0.15);
  await tabTo('button[data-start]');
  await key('Enter','Enter',13,'\r');
  await until('actual Enter chapter seek',()=>evaluate('!video.seeking && video.currentTime===0'));
  assert.equal(await evaluate('video.paused'),true);
  await checkStableChapter(evaluate);

  await seek(0.05);
  await tabTo('#captions-toggle');
  await key('Enter','Enter',13,'\r');
  await until('Enter captions off',()=>evaluate(`${track}.mode==='disabled' && ${captionButton}.getAttribute('aria-pressed')==='false'`));
  assert.deepEqual(await evaluate('({time:video.currentTime,paused:video.paused})'),{time:0.05,paused:true});
  await key(' ','Space',32,' ');
  await until('Space captions on',()=>evaluate(`${track}.mode==='showing' && ${captionButton}.getAttribute('aria-pressed')==='true'`));
  assert.deepEqual(await evaluate('({time:video.currentTime,paused:video.paused})'),{time:0.05,paused:true});
  await evaluate(`${track}.mode='disabled'`);
  await until('native mode synchronizes custom control',()=>evaluate(`${captionButton}.getAttribute('aria-pressed')==='false'`));
  assert.deepEqual(await evaluate('({time:video.currentTime,paused:video.paused})'),{time:0.05,paused:true});
  await evaluate(`${track}.mode='showing'`);
  await until('native mode restored',()=>evaluate(`${captionButton}.getAttribute('aria-pressed')==='true'`));

  // This0.2s fixture cannot support a slow host-side playing poll. Both controls
  // are sampled synchronously in the same browser task after play resolves.
  await seek(0.05);
  const playing = await evaluate(`(async()=>{
    await video.play();
    const before=video.currentTime;
    ${captionButton}.click();
    const caption={before,after:video.currentTime,paused:video.paused,mode:${track}.mode};
    document.querySelector('button[data-start]').click();
    const chapter={time:video.currentTime,paused:video.paused};
    video.pause();
    return {caption,chapter};
  })()`,true);
  assert.equal(playing.caption.paused,false);
  assert.equal(playing.caption.mode,'disabled');
  assert(Math.abs(playing.caption.after-playing.caption.before)<0.01,'caption toggle does not seek');
  assert.deepEqual(playing.chapter,{time:0,paused:false});
  await evaluate(`${track}.mode='showing'`);
  await until('captions restored after immediate playing checks',()=>evaluate(`${captionButton}.getAttribute('aria-pressed')==='true'`));
  await seek(0.15);
  assert.deepEqual(await evaluate(`[...${track}.activeCues].map(c=>c.getCueAsHTML().textContent)`),[expected.caption_text]);

  // Real native overlay pixels, with the rendered motion video beneath them.
  await evaluate('video.scrollIntoView({block:"center"}); document.activeElement.blur()');
  await cdp('Input.dispatchMouseEvent',{type:'mouseMoved',x:1,y:1});
  const clip=await evaluate('(()=>{const r=video.getBoundingClientRect();return{x:r.x+8,y:r.y+r.height*.45,width:r.width-16,height:r.height*.55-40,scale:1};})()');
  assert(clip.width>200 && clip.height>100 && clip.y>=0 && clip.y+clip.height<=900);
  await paint();
  const shown=Buffer.from((await cdp('Page.captureScreenshot',{format:'png',clip,captureBeyondViewport:false})).data,'base64');
  await evaluate(`${track}.mode='disabled'`);
  await until('native overlay hidden',()=>evaluate(`${captionButton}.getAttribute('aria-pressed')==='false'`));
  await paint();
  const hidden=Buffer.from((await cdp('Page.captureScreenshot',{format:'png',clip,captureBeyondViewport:false})).data,'base64');
  const overlay=assertCaptionPixels(shown,hidden);
  await fs.writeFile(path.join(reportDirectory,'motion-captions-on.png'),shown);
  await fs.writeFile(path.join(reportDirectory,'motion-captions-off.png'),hidden);

  const packagePrefix=pathToFileURL(directory+path.sep).href;
  const packageRequests=events.filter(e=>e.sessionId===sessionId && e.method==='Network.requestWillBeSent').map(e=>e.params.request.url);
  assert(packageRequests.every(u=>u.startsWith(packagePrefix)||u.startsWith('data:image/')),'product page stays package-local: '+JSON.stringify(packageRequests));

  // Separate, explicitly generated literal raster reference. This is harness
  // instrumentation, never a product asset or altered page/package on disk.
  const referencePath=await fs.realpath(path.join(fixtures,'literal.mp4'));
  assert(referencePath.startsWith(fixtures+path.sep));
  const referenceUrl=pathToFileURL(referencePath).href;
  await evaluate(`window.motionReference=document.createElement('video'); motionReference.preload='auto'; motionReference.muted=true; motionReference.src=${JSON.stringify(referenceUrl)}; motionReference.load();`);
  await until('independently encoded literal video metadata',()=>evaluate('motionReference.readyState>=2'));
  // Same original file-origin policy as an ordinary extracted package. Reading
  // local video through canvas is forbidden by Chrome; CDP screenshots observe
  // the actual rendered media element without relaxing that policy.
  const restore = await evaluate(`(()=>{
    const saved={style:video.getAttribute('style'),controls:video.controls};
    const style='position:fixed;left:32px;top:32px;width:144px;height:72px;max-height:none;max-width:none;margin:0;padding:0;border:0;outline:0;transform:none;object-fit:fill;opacity:1;visibility:visible;z-index:2147483647;background:#000';
    video.style.cssText=style;video.controls=false;
    motionReference.style.cssText=style;motionReference.style.display='none';motionReference.controls=false;
    document.body.appendChild(motionReference);
    return saved;
  })()`);
  const pixelClip={x:32,y:32,width:144,height:72,scale:1};
  assert.equal(await evaluate("typeof video.requestVideoFrameCallback==='function' && typeof motionReference.requestVideoFrameCallback==='function'"),true,
    'this browser acceptance requires actual video presentation callbacks');
  await evaluate(`window.motionPresented={actual:[],literal:[]};
    for(const [key,element] of [['actual',video],['literal',motionReference]]) {
      if(typeof element.requestVideoFrameCallback==='function') {
        const watch=(now,metadata)=>{motionPresented[key].push({now,mediaTime:metadata.mediaTime,presentedFrames:metadata.presentedFrames,expectedDisplayTime:metadata.expectedDisplayTime,presentationTime:metadata.presentationTime});if(motionPresented[key].length>8)motionPresented[key].shift();element.requestVideoFrameCallback(watch);};
        element.requestVideoFrameCallback(watch);
      }
    }`);
  const pixels=[];
  for(const [time,shift] of [[0.05,0],[0.15,12],[0.05,0]]) {
    await seek(time);
    await evaluate(`motionReference.pause();motionReference.currentTime=${time}`);
    await until('literal video seek '+time,()=>evaluate(`!motionReference.seeking && motionReference.readyState>=2 && motionReference.currentTime===${time}`));
    const captureStates=[];
    const capture=async reference=>{
      await evaluate(`video.style.display=${reference?'"none"':'"block"'};motionReference.style.display=${reference?'"block"':'"none"'}`);
      // Media readiness/currentTime alone do not identify the displayed frame.
      // Require the recorded compositor presentation for this paused interval;
      // never retry a screenshot or use its pixels as a readiness condition.
      const wantedMediaTime=time<0.1?0:0.1;
      await until((reference?'literal':'actual')+' presented frame '+wantedMediaTime,()=>evaluate(`(()=>{
        const element=${reference?'motionReference':'video'},frame=motionPresented[${reference?'"literal"':'"actual"'}].at(-1);
        return !element.seeking && element.paused && element.readyState>=2 && element.currentTime===${time} && frame?.mediaTime===${wantedMediaTime};
      })()`));
      await paint();
      const bounds=await evaluate(`(()=>{const r=${reference?'motionReference':'video'}.getBoundingClientRect();return{x:r.x,y:r.y,width:r.width,height:r.height};})()`);
      assert.deepEqual(bounds,{x:32,y:32,width:144,height:72},'actual native media pixels map1:1 to screenshot');
      const state=await evaluate(`(()=>{const element=${reference?'motionReference':'video'},style=getComputedStyle(element),quality=element.getVideoPlaybackQuality?.();return {time:element.currentTime,paused:element.paused,seeking:element.seeking,ready:element.readyState,controls:element.controls,currentSrc:element.currentSrc,size:[element.videoWidth,element.videoHeight],quality:quality?{total:quality.totalVideoFrames,dropped:quality.droppedVideoFrames}:null,presented:motionPresented[${reference?'"literal"':'"actual"'}],style:{filter:style.filter,opacity:style.opacity,mixBlendMode:style.mixBlendMode,boxShadow:style.boxShadow,objectFit:style.objectFit,objectPosition:style.objectPosition,backgroundColor:style.backgroundColor,width:style.width,height:style.height}};})()`);
      captureStates.push({reference,state});
      return Buffer.from((await cdp('Page.captureScreenshot',{format:'png',clip:pixelClip,captureBeyondViewport:false})).data,'base64');
    };
    const actualPng=await capture(false),literalPng=await capture(true);
    // Preserve evidence before any pixel assertion. A second actual screenshot
    // observes late presentation only; it cannot turn an earlier failure green.
    const recheckPng=await capture(false);
    await fs.writeFile(path.join(reportDirectory,`motion-frame-${pixels.length}-actual.png`),actualPng);
    await fs.writeFile(path.join(reportDirectory,`motion-frame-${pixels.length}-literal.png`),literalPng);
    await fs.writeFile(path.join(reportDirectory,`motion-frame-${pixels.length}-recheck.png`),recheckPng);
    const actual=decode(actualPng),literal=decode(literalPng);
    const recheck=decode(recheckPng);
    const differences=(a,b)=>{let count=0,max=0;const first=[];for(let i=0;i<a.length;i++){const delta=Math.abs(a[i]-b[i]);if(delta){count++;max=Math.max(max,delta);if(first.length<24)first.push({byte:i,pixel:Math.floor(i/actual.channels),x:Math.floor(i/actual.channels)%144,y:Math.floor(Math.floor(i/actual.channels)/144),actual:a[i],reference:b[i]});}}return {count,max,first};};
    const diagnostic={time,shift,actualShape:[actual.width,actual.height,actual.channels],literalShape:[literal.width,literal.height,literal.channels],captureStates,
      actualVersusLiteral:differences(actual.pixels,literal.pixels),recheckVersusLiteral:differences(recheck.pixels,literal.pixels),actualVersusRecheck:differences(actual.pixels,recheck.pixels)};
    await fs.writeFile(path.join(reportDirectory,`motion-frame-${pixels.length}-diagnostics.json`),JSON.stringify(diagnostic,null,2));
    console.log('MOTION_FRAME_DIAGNOSTICS',JSON.stringify({directory:reportDirectory,time,actual:diagnostic.actualVersusLiteral,recheck:diagnostic.recheckVersusLiteral}));
    assert.deepEqual([actual.width,actual.height,actual.channels],[literal.width,literal.height,literal.channels]);
    assert.deepEqual([actual.width,actual.height],[144,72]);
    assert.equal(actual.pixels.length,literal.pixels.length);
    const different=actual.pixels.findIndex((value,index)=>value!==literal.pixels[index]);
    assert.equal(different,-1,'actual exported HTML video differs from independent literal frame at '+time+' byte '+different+' actual/literal='+actual.pixels[different]+'/'+literal.pixels[different]);
    assert.deepEqual(await evaluate('({time:video.currentTime,paused:video.paused})'),{time,paused:true});
    let occupied=0;
    for(let y=0;y<72;y++) for(let x=0;x<144;x++) {
      const at=(y*144+x)*actual.channels,[r,g,b]=actual.pixels.subarray(at,at+3);
      if(actual.channels===4) assert.equal(actual.pixels[at+3],255);
      // Exact geometry; this threshold distinguishes codec-converted dim red
      // from its black background. All screenshot channels already match the
      // separately encoded literal picture exactly, with no image tolerance.
      const ink=r>12 && r>g+8 && r>b+8;
      const wanted=y>=34 && y<38 && [24,36,48,60,72,84,96,108,120].some(c=>x>=c+shift-4&&x<c+shift+4);
      assert.equal(ink,wanted,`literal motion occupancy at${time}:(${x},${y}) pixel=${r},${g},${b}`);
      if(ink) occupied++;
    }
    assert.equal(occupied,288);
    await fs.writeFile(path.join(reportDirectory,`motion-frame-${pixels.length}-actual.png`),actualPng);
    await fs.writeFile(path.join(reportDirectory,`motion-frame-${pixels.length}-literal.png`),literalPng);
    pixels.push({time,shift,occupied,sha256:createHash('sha256').update(actual.pixels).digest('hex')});
  }
  await evaluate(`motionReference.remove(); if(${JSON.stringify(restore.style)}===null)video.removeAttribute('style');else video.setAttribute('style',${JSON.stringify(restore.style)});video.controls=${JSON.stringify(restore.controls)};`);
  await evaluate(`${track}.mode='showing'`);
  await seek(0.15);
  await evaluate('document.querySelector("button[data-start]").focus()');
  await paint();
  const screenshot=await cdp('Page.captureScreenshot',{format:'png',captureBeyondViewport:false});
  await fs.writeFile(path.join(reportDirectory,'motion-player.png'),Buffer.from(screenshot.data,'base64'));
  await evaluate('video.play()',true);
  await until('native media ended',()=>evaluate('video.ended'));
  assert.equal(await evaluate('document.querySelector("button[data-start]").getAttribute("aria-current")'),'true');
  const failures=events.filter(e=>e.sessionId===sessionId && (e.method==='Runtime.exceptionThrown'||e.method==='Page.javascriptDialogOpening'));
  assert.deepEqual(failures,[]);
  const requests=events.filter(e=>e.sessionId===sessionId && e.method==='Network.requestWillBeSent').map(e=>e.params.request.url);
  assert(requests.every(u=>u.startsWith(packagePrefix)||u===referenceUrl||u.startsWith('data:image/')),'unexpected harness/page traffic: '+JSON.stringify(requests));
  reports.push({browser:version.product,state,playing,pixels,overlay,
    productRequests:packageRequests.filter(u=>!u.startsWith('data:')),
    instrumentedRequests:requests.filter(u=>!u.startsWith('data:')),passed:true});
  await command('Target.closeTarget',{targetId});
  await fs.writeFile(path.join(reportDirectory,'report.json'),JSON.stringify(reports,null,2));
  console.log('PASS: actual file:// motion video screenshot pixels, canonical TOC, native Soft overlay, keyboard/native/custom controls and local-only requests.');
  console.log('MOTION_BROWSER_REPORT='+reportDirectory);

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
