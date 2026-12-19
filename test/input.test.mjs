import test from 'node:test';
import assert from 'node:assert/strict';
import {createInput} from '../src/input.js';

// Drive the real handlers without a renderer. Blur can arrive without any
// keyup, pointerup, pointercancel or lostpointercapture event.
function setup(t) {
  const elements = [];
  const element = () => ({
    style: {}, cloneNode: element, querySelector: element, setPointerCapture() {},
    showModal() { this.open = true; }, close() { this.open = false; }, blur() {},
  });
  const canvas = element();
  const env = {
    window: {}, navigator: {maxTouchPoints: 2}, innerWidth: 800,
    document: {createElement: element, body: {append: (...nodes) => elements.push(...nodes)},
      fullscreenElement: canvas, pointerLockElement: null},
  };
  for (const [key, value] of Object.entries(env)) {
    const old = Object.getOwnPropertyDescriptor(globalThis, key);
    Object.defineProperty(globalThis, key, {configurable: true, value});
    t.after(() => old ? Object.defineProperty(globalThis, key, old) : delete globalThis[key]);
  }
  const events = [];
  const input = createInput(canvas, {weapon_event: (...event) => events.push(event)}, '0', '', '');
  const button = name => elements.find(el => el.textContent === name);
  return {canvas, input, button, fire: button('Fire'), charge: button('Charge'), events};
}

const pointer = (pointerId, clientX = 0, clientY = 0) =>
  ({pointerId, pointerType: 'touch', button: 0, clientX, clientY, preventDefault() {}});

test('blur clears held keys, stick, look deltas and mouse fire without release events', t => {
  const {canvas, input, events} = setup(t);
  window.onkeydown({code: 'KeyW'});
  canvas.onpointerdown(pointer(1, 100, 100));
  canvas.onpointermove(pointer(1, 100, 40));
  canvas.onpointerdown(pointer(2, 600, 100));
  canvas.onpointermove(pointer(2, 640, 130));
  document.pointerLockElement = canvas;
  window.onmousemove({movementX: 10, movementY: 10});
  canvas.onmousedown({button: 0});
  assert.ok(input.movement & 4 && input.touches[1] && input.lookX && input.lookY);
  assert.equal(events.at(-1)[0], 1);
  window.onblur();
  assert.equal(input.movement, 0);
  assert.deepEqual(Object.keys(input.touches), []);
  canvas.onpointermove(pointer(2, 680, 150));
  assert.deepEqual([input.lookX, input.lookY], [0, 0]);
  assert.equal(events.at(-1)[0], 8);
  window.onkeydown({code: 'KeyW'});
  assert.ok(input.movement & 4);
});

test('movement aliases share an action until the last held key is released', t => {
  const {input} = setup(t);
  window.onkeydown({code: 'KeyD'});
  window.onkeydown({code: 'ArrowRight'});
  assert.equal(input.movement, 1);
  window.onkeyup({code: 'KeyD'});
  assert.equal(input.movement, 1);
  window.onkeyup({code: 'ArrowRight'});
  assert.equal(input.movement, 0);
  window.onkeydown({code: 'ArrowUp'});
  window.onkeydown({code: 'KeyW'});
  assert.equal(input.movement, 4);
  window.onblur();
  assert.equal(input.movement, 0);
  window.onkeyup({code: 'KeyW'});
  assert.equal(input.movement, 0);
});

test('pointer cancellation clears a movement stick touch', t => {
  const {canvas, input} = setup(t);
  canvas.onpointerdown(pointer(3, 100, 100));
  canvas.onpointermove(pointer(3, 100, 40));
  assert.ok(input.touches[3]);
  canvas.onpointercancel(pointer(3, 100, 40));
  assert.deepEqual(Object.keys(input.touches), []);
});

test('blur cancels both triggers and lets new fingers take over despite late releases', t => {
  const {input, fire, charge, events} = setup(t);
  fire.onpointerdown(pointer(1));
  charge.onpointerdown(pointer(2));
  assert.deepEqual(events.map(x => x[0]), [1, 3]);
  input.until = 500;
  input.power = 1;
  input.dirty = false;
  window.onblur();
  window.onblur();
  assert.deepEqual([input.until, input.power, input.dirty], [0, 0, true]);
  fire.onpointerdown(pointer(3));
  charge.onpointerdown(pointer(4));
  fire.onlostpointercapture(pointer(1));
  charge.onpointerup({...pointer(2), type: 'pointerup'});
  assert.equal(events.at(-1)[0], 3);
  fire.onpointerup({...pointer(3), type: 'pointerup'});
  charge.onpointercancel(pointer(4));
  assert.equal(events.at(-1)[0], 6);
});

test('pause and resume discard a queued charged shot and movement', t => {
  const {input, charge, events} = setup(t);
  window.onkeydown({code: 'KeyA'});
  charge.onpointerdown(pointer(1));
  charge.onpointerup({...pointer(1), type: 'pointerup'});
  assert.deepEqual(events.map(x => x[0]), [3, 2]);
  const pause = {code: 'KeyP', preventDefault() {}};
  window.onkeydown(pause);
  assert.ok(input.paused);
  window.onkeydown(pause);
  assert.ok(!input.paused && !(input.movement & 2));
  assert.equal(events.at(-1)[0], 8);
});

test('keyboard and touch toggle light and inspection, firing returns to aim', t => {
  const {input, button, fire} = setup(t);
  window.onkeydown({code: 'KeyF'});
  assert.equal(input.light, true);
  button('Light').onclick();
  assert.equal(input.light, false);
  window.onkeydown({code: 'KeyI'});
  assert.equal(input.inspect, true);
  button('Inspect').onclick();
  assert.equal(input.inspect, false);
  button('Inspect').onclick();
  fire.onpointerdown(pointer(9));
  assert.equal(input.inspect, false);
});
