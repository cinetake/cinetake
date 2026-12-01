// Independent native VTTCue reference: no exported cue data or player helpers.
import assert from 'node:assert/strict';

export async function nativeCaptionBoundary({ evaluate, until }) {
  await evaluate(`(() => {
    const reference = document.createElement('video');
    reference.id = 'native-caption-reference'; reference.hidden = true;
    reference.preload = 'auto'; reference.muted = true; reference.src = video.currentSrc;
    document.body.append(reference);
    const track = reference.addTextTrack('captions', 'Reference');
    track.addCue(new VTTCue(0.125, 0.25, 'A'));
    track.addCue(new VTTCue(0.25, 0.5, 'B'));
    track.mode = 'hidden';
  })()`);
  const ref = 'document.getElementById("native-caption-reference")';
  const samples = [];
  try {
    await until('independent native reference metadata', () => evaluate(`${ref}.readyState >= 2`));
    for (const time of [0.249, 0.25, 0.251, 0.5, 0.501, 0.25, 0.249, 0.251]) {
      await evaluate(`${ref}.currentTime = ${time}`);
      await until('independent reference seek ' + time, () => evaluate(`!${ref}.seeking && ${ref}.currentTime === ${time}`));
      // Seek completion is necessary; yield one task too for native cue events.
      await evaluate('new Promise(resolve => setTimeout(resolve, 0))');
      samples.push(await evaluate(`[...${ref}.textTracks[0].activeCues].map(c => c.text)`));
    }
    assert.deepEqual(samples[0], ['A']);
    assert.deepEqual(samples[2], ['B']);
    assert.deepEqual(samples[4], []);
    const inclusiveEnd = samples[1].length === 2;
    assert.deepEqual(samples[1], inclusiveEnd ? ['A','B'] : ['B']);
    assert.deepEqual(samples[3], inclusiveEnd ? ['B'] : []);
    assert.deepEqual(samples[5], samples[1], 'native reference backward equality');
    assert.deepEqual(samples[6], ['A']);
    assert.deepEqual(samples[7], ['B']);
    return { inclusiveEnd, samples };
  } finally {
    await evaluate(`(() => { const element=${ref}; element.removeAttribute('src'); element.load(); element.remove(); })()`);
  }
}
