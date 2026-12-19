import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import {readFileSync} from 'node:fs';
import test from 'node:test';

const root = new URL('..', import.meta.url);
const target = new URL('../target/layout-diagnostics/', import.meta.url).pathname;

test('diagnostics keep height data available at pointer selector 7', () => {
  execFileSync('cargo', ['build', '--release', '--locked', '--features', 'diagnostics', '--target-dir', target], {
    cwd: root, stdio: 'inherit',
  });
  const wasm = readFileSync(new URL('../target/layout-diagnostics/wasm32-unknown-unknown/release/game.wasm', import.meta.url));
  const e = new WebAssembly.Instance(new WebAssembly.Module(wasm), {}).exports;
  assert.equal(e.texture_size(), 512);
  e.init();
  const height = new Float32Array(e.memory.buffer, e.ptr(7), 10 * e.texture_size() ** 2);
  assert.ok(height.some((value) => value !== 0), 'height data is populated in slot 7');
});
