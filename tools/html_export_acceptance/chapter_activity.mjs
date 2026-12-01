// Exercise the exported player at the publisher's chapter limit without a browser timing threshold.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { runInNewContext } from 'node:vm';

const script = await readFile(new URL('../../crates/ct-app/src/html_export/player.js', import.meta.url), 'utf8');

function loadChapters(intervals) {
  const active = new Set();
  const events = new Map();
  const calls = { reads: 0, sets: 0, removes: 0 };
  const buttons = intervals.map(([start, end], index) => ({
    dataset: {
      get start() { calls.reads++; return String(start); },
      get end() { calls.reads++; return String(end); },
    },
    setAttribute(name, value) {
      assert.equal(name, 'aria-current');
      assert.equal(value, 'true');
      calls.sets++;
      active.add(index);
    },
    removeAttribute(name) {
      assert.equal(name, 'aria-current');
      calls.removes++;
      active.delete(index);
    },
    addEventListener(type) { assert.equal(type, 'click'); },
  }));
  const video = {
    currentTime: 0, ended: false,
    addEventListener(type, handler) { events.set(type, handler); },
  };
  const document = {
    getElementById(id) { return id === 'video' ? video : null; },
    querySelectorAll(selector) {
      assert.equal(selector, 'button[data-start][data-end]');
      return buttons;
    },
  };
  runInNewContext(script, { document });
  return {
    calls,
    check(time, ended, expected, event = 'seeked') {
      video.currentTime = time;
      video.ended = ended;
      events.get(event)();
      assert.deepEqual([...active], expected, JSON.stringify({ time, ended, expected }));
    },
  };
}

const empty = loadChapters([]);
empty.check(0, true, [], 'ended');
// Include an internal gap as well as the lead-in produced by a delayed first chapter.
const small = loadChapters([[0.5, 1], [2, 3], [3, 4]]);
small.check(0, false, [], 'loadedmetadata');
small.check(0.5, false, [0]);
small.check(1, false, []);
small.check(2, false, [1]);
small.check(3, false, [2]);
small.check(4, false, []);
small.check(4, true, [2], 'ended');
small.check(2.5, false, [1]);
small.check(0, false, []);

const count = 10_000;
const large = loadChapters(Array.from({ length: count }, (_, index) => [index, index + 1]));
large.check(32.25, false, [32]);
const before = { ...large.calls };
for (let repeat = 0; repeat < 30; repeat++) large.check(32.25, false, [32], 'timeupdate');
assert.equal(large.calls.sets, before.sets, 'unchanged chapter must not be set again');
assert.equal(large.calls.removes, before.removes, 'unchanged chapter must not remove attributes');
assert.ok(large.calls.reads - before.reads <= 60, 'stationary notifications reread the chapter list');

const beforeSeeks = { ...large.calls };
for (let seek = 1; seek <= 64; seek++) {
  const index = (seek * 6143) % count;
  large.check(index + 0.25, false, [index]);
}
assert.ok(large.calls.reads - beforeSeeks.reads <= 64 * 64, 'seeks reread the chapter list');
assert.equal(large.calls.sets - beforeSeeks.sets, 64);
assert.equal(large.calls.removes - beforeSeeks.removes, 64);
console.log('Chapter boundaries, reverse seeks, terminal state and bounded DOM operations passed.');
