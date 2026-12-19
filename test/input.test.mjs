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
  const input = createInput(canvas, {}, '0', '', '');
  const button = name => elements.find(el => el.textContent === name);
  return {canvas, input, fire: button('Fire'), charge: button('Charge')};
}

const pointer = (pointerId, clientX = 0, clientY = 0) =>
  ({pointerId, pointerType: 'touch', button: 0, clientX, clientY, preventDefault() {}});

test('blur clears held keys, stick, look deltas and mouse fire without release events', t => {
  const {canvas, input} = setup(t);
  window.onkeydown({code: 'KeyW'});
  canvas.onpointerdown(pointer(1, 100, 100));
  canvas.onpointermove(pointer(1, 100, 40));
  canvas.onpointerdown(pointer(2, 600, 100));
  canvas.onpointermove(pointer(2, 640, 130));
  document.pointerLockElement = canvas;
  window.onmousemove({movementX: 10, movementY: 10});
  canvas.onmousedown({button: 0});
  assert.ok(input.keys.KeyW && input.touches[1] && input.lookX && input.lookY && input.firing);
  assert.equal(input.pending, 0);
  window.onblur();
  assert.ok(!input.keys.KeyW);
  assert.deepEqual(Object.keys(input.touches), []);
  canvas.onpointermove(pointer(2, 680, 150));
  assert.deepEqual([input.lookX, input.lookY, input.firing, input.pending], [0, 0, false, null]);
  window.onkeydown({code: 'KeyW'});
  assert.ok(input.keys.KeyW);
});

test('blur cancels both triggers and lets new fingers take over despite late releases', t => {
  const {input, fire, charge} = setup(t);
  fire.onpointerdown(pointer(1));
  charge.onpointerdown(pointer(2));
  assert.ok(input.firing && input.start != null);
  input.next = input.until = 500;
  input.power = 1;
  input.dirty = false;
  window.onblur();
  window.onblur();
  assert.deepEqual([input.firing, input.start, input.pending], [false, null, null]);
  assert.deepEqual([input.next, input.until, input.power, input.dirty], [0, 0, 0, true]);
  fire.onpointerdown(pointer(3));
  charge.onpointerdown(pointer(4));
  fire.onlostpointercapture(pointer(1));
  charge.onpointerup({...pointer(2), type: 'pointerup'});
  assert.ok(input.firing && input.start != null);
  fire.onpointerup({...pointer(3), type: 'pointerup'});
  charge.onpointercancel(pointer(4));
  assert.ok(!input.firing && input.start == null);
});

test('pause and resume discard a queued charged shot and movement', t => {
  const {input, charge} = setup(t);
  window.onkeydown({code: 'KeyA'});
  charge.onpointerdown(pointer(1));
  charge.onpointerup({...pointer(1), type: 'pointerup'});
  assert.notEqual(input.pending, null);
  const pause = {code: 'KeyP', preventDefault() {}};
  window.onkeydown(pause);
  assert.ok(input.paused);
  window.onkeydown(pause);
  assert.ok(!input.paused && !input.keys.KeyA);
  assert.equal(input.pending, null);
});
