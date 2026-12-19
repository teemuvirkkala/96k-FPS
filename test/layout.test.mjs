import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import test from 'node:test';
import {readLayout} from '../tools/layout.mjs';

const source = readFileSync(new URL('../src/layout.rs', import.meta.url), 'utf8');

test('shared layout declarations cover the frame, pointers, and vertex stride', () => {
  const layout = readLayout(source);
  assert.equal(layout.FRAME_LEN, 65);
  assert.equal(layout.FRAME_VIEW_START + layout.FRAME_VIEW_LEN, layout.FRAME_EYE_START);
  assert.equal(layout.FRAME_EYE_START + layout.FRAME_EYE_LEN, layout.FRAME_LIGHTS_START);
  assert.equal(layout.FRAME_LIGHTS_START + layout.FRAME_LIGHTS_LEN, layout.DOOR_HEIGHT);
  assert.equal(layout.FRAME_ROW_STRIDE * 4, layout.FRAME_VIEW_LEN);
  assert.equal(layout.HIT_Z, layout.FRAME_LEN - 1);
  assert.equal(layout.HIT_X + 2, layout.HIT_Z);
  assert.equal(layout.DOOR_HEIGHT, 60);
  assert.equal(layout.DOOR_ACTION, 61);
  assert.equal(layout.PTR_HEIGHT, 7);
  assert.equal(layout.VERTEX_STRIDE, 9);
  assert.equal(new Set(Object.values(layout).filter((value) => value < 8)).size, 8);
});

test('layout parser rejects duplicate, malformed, missing, and unknown definitions', () => {
  const valid = source.trimEnd();
  assert.throws(() => readLayout(valid + '\npub const FRAME_LEN: usize = 65;'), /Duplicate/);
  assert.throws(() => readLayout(valid.replace('pub const FRAME_LEN: usize = 65;', 'pub const FRAME_LEN = 65;')), /Malformed/);
  assert.throws(() => readLayout(valid.replace('pub const FRAME_LEN: usize = 65;\n', '')), /Missing/);
  assert.throws(() => readLayout(valid + '\npub const EXTRA: usize = 1;'), /Unknown/);
});
