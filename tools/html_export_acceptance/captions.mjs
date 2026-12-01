// Optional generated-caption acceptance inside the existing owned CDP session.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import { assertCaptionPixels } from './caption_pixels.mjs';
import { nativeCaptionBoundary } from './native_caption_reference.mjs';

export async function checkCaptions({ expected, language, target, cdp, evaluate, until }) {
  assert.equal(expected.fixture, 'generated-html-captions-v1');
  const track = 'video.textTracks[0]';
  const button = 'document.getElementById("captions-toggle")';
  const active = `[...(${track}.activeCues || [])].map(c => c.getCueAsHTML().textContent)`;
  await until('native caption track creation', () => evaluate('video.textTracks.length === 1'));
  const state = await evaluate(`({ mode: ${track}.mode, kind: ${track}.kind, language: ${track}.language, label: ${track}.label,
    button: ${button}.textContent.trim(), pressed: ${button}.getAttribute('aria-pressed'), disabled: ${button}.disabled,
    cues: [...${track}.cues].map(c => ({start:c.startTime,end:c.endTime,text:c.getCueAsHTML().textContent})),
    template: [...document.getElementById('caption-cues').content.querySelectorAll('span')].map(c => c.textContent) })`);
  assert.equal(state.mode, 'showing'); assert.equal(state.kind, 'captions');
  assert.equal(state.language, '', 'UI language does not invent caption-language metadata');
  assert.equal(state.label, expected.label); assert.equal(state.button, expected.label);
  assert.equal(state.pressed, 'true'); assert.equal(state.disabled, false);
  assert.deepEqual(state.cues, expected.cues, 'exact literal cue times and parsed literal text');
  assert.deepEqual(state.template, expected.cues.map(c => c.text));
  const ax = await cdp('Accessibility.getFullAXTree');
  assert(ax.nodes.some(n => !n.ignored && n.role?.value === 'button' && n.name?.value === expected.label), 'caption toggle has its localized accessible name');

  const nativeBoundary = await nativeCaptionBoundary({ evaluate, until });
  console.log("NATIVE_CAPTION_REFERENCE", language, JSON.stringify(nativeBoundary));
  const seek = async time => {
    await evaluate(`video.pause(); video.currentTime = ${time}`);
    await until('caption seek ' + time, () => evaluate(`!video.seeking && video.readyState >= 2 && video.currentTime === ${time}`));
    const wanted = expected.cues.filter(c => c.start <= time && (nativeBoundary.inclusiveEnd ? time <= c.end : time < c.end)).map(c => c.text);
    try {
      await until('active caption set ' + time, async () => JSON.stringify(await evaluate(active)) === JSON.stringify(wanted));
    } catch (error) {
      console.error('CAPTION_BOUNDARY', JSON.stringify({time, wanted, actual:await evaluate(active),
        player:await evaluate(`({time:video.currentTime,seeking:video.seeking,mode:${track}.mode,cues:[...${track}.cues].map(c=>({start:c.startTime,end:c.endTime,text:c.getCueAsHTML().textContent}))})`)}));
      throw error;
    }
    assert.deepEqual(await evaluate(active), wanted);
  };
  // Check exact stored bounds and both sides; native end inclusion is independently measured.
  // Chromium can retain a cue exactly at its end; export timestamps are not shifted.
  for (const time of [0, 0.499, 0.5, 0.501, 1, 1.25, 1.499, 1.5, 1.501, 1.749, 1.75, 1.751, 1.999, 2, 2.001, 2.499, 2.5, 2.501, 2.999, 0.5, 1.25]) await seek(time);

  const key = async (key, code, number, text) => {
    await cdp('Input.dispatchKeyEvent', { type:'keyDown',key,code,windowsVirtualKeyCode:number,...(text ? {text,unmodifiedText:text} : {}) });
    await cdp('Input.dispatchKeyEvent', { type:'keyUp',key,code,windowsVirtualKeyCode:number });
  };
  // Actual Tab navigation, not programmatic focus to satisfy the keyboard control.
  for (let tab = 0; tab < 40 && !await evaluate(`document.activeElement === ${button}`); tab += 1) await key('Tab', 'Tab', 9);
  assert.equal(await evaluate(`document.activeElement === ${button}`), true);
  const pausedTime = await evaluate('video.currentTime');
  await key('Enter', 'Enter', 13, '\r');
  await until('keyboard captions off', () => evaluate(`${track}.mode === 'disabled' && ${button}.getAttribute('aria-pressed') === 'false'`));
  assert.equal(await evaluate('video.paused'), true);
  assert.equal(await evaluate('video.currentTime'), pausedTime);
  await key(' ', 'Space', 32, ' ');
  await until('keyboard captions on', () => evaluate(`${track}.mode === 'showing' && ${button}.getAttribute('aria-pressed') === 'true'`));
  assert.equal(await evaluate('video.paused'), true);
  assert.equal(await evaluate('video.currentTime'), pausedTime);

  await evaluate(`window.captionChanges = 0; video.textTracks.addEventListener('change', () => { window.captionChanges += 1; }); ${track}.mode = 'disabled'`);
  await until('native text-track change event', () => evaluate('window.captionChanges > 0'));
  assert.equal(await evaluate(`${button}.getAttribute('aria-pressed')`), 'false', 'native text-track mode change updates the custom toggle');
  assert.equal(await evaluate('video.currentTime'), pausedTime);
  assert.equal(await evaluate('video.paused'), true);
  await evaluate(`${track}.mode = 'showing'`);
  await until('native track restored', () => evaluate(`${button}.getAttribute('aria-pressed') === 'true'`));
  await evaluate('video.play()', true);
  await until('playing before caption toggle', () => evaluate('!video.paused && video.currentTime > 1.25'));
  const playing = await evaluate(`(() => { const before = video.currentTime; ${button}.click(); return {before,after:video.currentTime,paused:video.paused,mode:${track}.mode}; })()`, true);
  assert.equal(playing.paused, false, 'caption toggle preserves playing state');
  assert(Math.abs(playing.after - playing.before) < 0.01, 'caption toggle does not seek');
  assert.equal(playing.mode, 'disabled');
  await evaluate(`video.pause(); ${track}.mode = 'showing'`);
  await until('captions showing again', () => evaluate(`${button}.getAttribute('aria-pressed') === 'true'`));
  const toc = await evaluate(`(() => { document.querySelectorAll('button[data-start]')[1].click(); return {time:video.currentTime,paused:video.paused}; })()`, true);
  assert.deepEqual(toc, {time:1.5,paused:true}, 'TOC remains independent of caption data attributes');
  await seek(1.25);

  // Same paused picture, same viewport and a crop entirely inside video. Native
  // controls and custom buttons are outside this lower-middle interior crop.
  await evaluate('video.scrollIntoView({block:"center"}); document.activeElement.blur()');
  await cdp('Input.dispatchMouseEvent', {type:'mouseMoved',x:1,y:1});
  const clip = await evaluate('(() => { const r=video.getBoundingClientRect(); return {x:r.x+8,y:r.y+r.height*.45,width:r.width-16,height:r.height*.55-40,scale:1}; })()');
  assert(clip.width > 200 && clip.height > 100 && clip.y >= 0 && clip.y + clip.height <= 900);
  const paint = () => evaluate('new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))');
  await paint();
  const shown = Buffer.from((await cdp('Page.captureScreenshot', {format:'png',clip,captureBeyondViewport:false})).data,'base64');
  await evaluate(`${track}.mode = 'disabled'`);
  await until('overlay hidden', () => evaluate(`${button}.getAttribute('aria-pressed') === 'false'`));
  await paint();
  const hidden = Buffer.from((await cdp('Page.captureScreenshot', {format:'png',clip,captureBeyondViewport:false})).data,'base64');
  const pixels = assertCaptionPixels(shown, hidden);
  await fs.writeFile(path.join(target,'ui-screens',`phase13-html-caption-overlay-${language}-on.png`),shown);
  await fs.writeFile(path.join(target,'ui-screens',`phase13-html-caption-overlay-${language}-off.png`),hidden);
  await evaluate(`${track}.mode = 'showing'`);
  await until('final captions restored', () => evaluate(`${button}.getAttribute('aria-pressed') === 'true'`));
  await paint();
  const image = await cdp('Page.captureScreenshot', {format:'png',captureBeyondViewport:false});
  await fs.writeFile(path.join(target,'ui-screens',`phase13-html-captions-${language}.png`),Buffer.from(image.data,'base64'));
  return { state, pixels, nativeBoundary, passed:true };
}

export async function checkUnsupportedCaptions({ expected, cdp, evaluate, until }) {
  await until('unsupported caption fallback', () => evaluate('document.getElementById("captions-unsupported")?.hidden === false'));
  const state = await evaluate(`({text:document.getElementById('captions-unsupported').textContent.trim(),
    role:document.getElementById('captions-unsupported').getAttribute('role'),
    disabled:document.getElementById('captions-toggle').disabled,
    pressed:document.getElementById('captions-toggle').getAttribute('aria-pressed'),
    tracks:video.textTracks.length})`);
  assert.equal(state.text, expected.unsupported);
  assert.equal(state.role,'status'); assert.equal(state.disabled,true);
  assert.equal(state.pressed,'false'); assert.equal(state.tracks,0);
  const seek = await evaluate('(() => { document.querySelectorAll("button[data-start]")[1].click(); return {time:video.currentTime,paused:video.paused}; })()',true);
  assert.deepEqual(seek,{time:1.5,paused:true},'unsupported captions do not break local TOC/video');
  await until('unsupported-page video seek',() => evaluate('!video.seeking && video.readyState >= 2'));
  const ax = await cdp('Accessibility.getFullAXTree');
  assert(ax.nodes.some(n => !n.ignored && n.role?.value === 'button' && n.name?.value === expected.label));
  return {state,passed:true};
}
