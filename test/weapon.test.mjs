import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';

const wasm = WebAssembly.instantiate(readFileSync(new URL('../dist/game.wasm', import.meta.url)));

// Transcribed from the pre-port createInput/game-loop state transitions.
class PreviousWeapon {
  firing = false; start = null; pending = null; next = 0; power = 0;
  event(kind, at) {
    if (kind & 8) {
      this.firing = false; this.start = this.pending = null; this.next = this.power = 0;
    } else if (kind & 1) {
      if (kind & 2) this.start = at;
      else {
        this.firing = true;
        if (this.start == null && this.pending == null) this.pending = 0;
      }
    } else if (kind & 2) {
      if (this.start != null) {
        if (!(kind & 4)) this.pending = Math.min(1, Math.max(0, (at - this.start) / 1000));
        this.start = null;
      }
    } else this.firing = false;
  }
  frame(now) {
    const shot = this.pending != null || (this.firing && this.start == null && now >= this.next);
    if (shot) {
      this.power = this.pending || 0;
      this.pending = null;
      this.next = now + 160;
    }
    return {shot, power: this.power, charge: this.start == null ? 0 :
      Math.min(1, Math.max(0, (now - this.start) / 1000))};
  }
}

function state(exports, now) {
  const bits = exports.weapon_update(now);
  return {shot: !!(bits >>> 21), power: (bits >>> 11 & 1023) / 1000, charge: (bits & 2047) / 1000};
}

async function replay(timeline) {
  const {instance} = await wasm;
  const w = instance.exports, old = new PreviousWeapon(), actual = [];
  w.weapon_event(8, 0);
  old.event(8, 0);
  let power = 0;
  for (const step of timeline) {
    if (step.type === 'event') {
      old.event(step.kind, step.at);
      w.weapon_event(step.kind, step.at);
      if (step.kind & 8) power = 0;
    } else {
      const expected = old.frame(step.at), got = state(w, step.at);
      if (got.shot) power = got.power;
      else got.power = power;
      if (got.shot) assert.equal(w.shoot(got.power), 0, 'a shot can occur without changing the mesh');
      assert.equal(got.shot, expected.shot, `shot at ${step.at} ms`);
      assert.ok(Math.abs(got.power - expected.power) <= .001, `power at ${step.at} ms`);
      assert.ok(Math.abs(got.charge - expected.charge) <= .001, `charge at ${step.at} ms`);
      actual.push(got);
    }
  }
  return actual;
}

const ev = (kind, at) => ({type: 'event', kind, at});
const frame = at => ({type: 'frame', at});

test('Rust replay preserves a press and release between animation frames', async () => {
  const frames = await replay([ev(1, 10), ev(0, 24), frame(30), frame(31)]);
  assert.deepEqual(frames.map(x => x.shot), [true, false]);
});

test('Rust replay preserves 160 ms held repeats and slow-frame cadence', async () => {
  const frames = await replay([ev(1, 0), frame(0), frame(159), frame(160), frame(1000), frame(1159), frame(1160), ev(0, 1161)]);
  assert.deepEqual(frames.map(x => x.shot), [true, false, true, true, false, true]);
});

test('Rust replay preserves charge alongside primary fire and release thresholds', async () => {
  const frames = await replay([
    ev(3, 0), frame(999), ev(6, 999), frame(1000),
    ev(3, 2000), ev(2, 2999), frame(2999),
    ev(3, 4000), ev(2, 5000), frame(5000),
  ]);
  assert.equal(frames[0].charge, .999);
  assert.equal(frames[1].shot, false); // A cancelled touch charge queues no shot.
  assert.equal(frames[2].power, .999);
  assert.equal(frames[3].power, 1);
});

test('blur and pause reset discard pending shots and held state', async () => {
  const frames = await replay([
    ev(3, 100), ev(2, 999), ev(8, 999), frame(1000),
    ev(1, 1100), ev(8, 1101), frame(2000),
  ]);
  assert.deepEqual(frames.map(x => x.shot), [false, false]);
});

test('touch cancellation releases only its trigger and does not lose primary held state', async () => {
  const frames = await replay([
    ev(1, 0), frame(0), ev(3, 20), ev(6, 40), frame(159), frame(160), ev(4, 161),
  ]);
  assert.deepEqual(frames.map(x => x.shot), [true, false, true]);
});
