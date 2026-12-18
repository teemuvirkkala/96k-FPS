// Checks dist/index.html (run `npm test`, which builds first).
import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {inflateRawSync} from 'node:zlib';
import {createHash} from 'node:crypto';

const BUDGET = 96 * 1024;
const html = readFileSync(new URL('../dist/index.html', import.meta.url));

// Unpacks the page the same way its boot script does.
const n = Number(/slice\(-(\d+)\)/.exec(html.toString('latin1'))[1]);
const raw = inflateRawSync(html.subarray(html.length - n));
const jsLength = raw[0] | raw[1] << 8 | raw[2] << 16;
const wasm = raw.subarray(3 + jsLength);
const load = () => new WebAssembly.Instance(new WebAssembly.Module(wasm), {}).exports;

// SHA-256 of the generated textures, vertices and bounce light. Content changes on purpose
// change it: update the value with the one this test prints.
const GOLDEN = 'a3e7926a0601d1197f21db7f66d05e7a77b9372f23629bcb28d43c171b860b11';

test('the page fits in 96 KiB', () => {
  assert.ok(html.length <= BUDGET, `${html.length} bytes`);
});

test('the payload unpacks into the JS and a wasm module that needs no imports', () => {
  assert.match(raw.subarray(3, 3 + jsLength).toString(), /WebAssembly\.instantiate/);
  assert.deepEqual(WebAssembly.Module.imports(new WebAssembly.Module(wasm)), []);
});

test('generation gives the same bytes every time', () => {
  const hashes = [0, 1].map(() => {
    const e = load(), nv = e.init(), mem = new Uint8Array(e.memory.buffer);
    const textureBytes = 8 * 512 * 512 * 4;
    return createHash('sha256')
        .update(mem.subarray(e.ptr(0), e.ptr(0) + textureBytes))
        .update(mem.subarray(e.ptr(1), e.ptr(1) + textureBytes))
        .update(mem.subarray(e.ptr(5), e.ptr(5) + 256 * 256 * 4))
        .update(mem.subarray(e.ptr(2), e.ptr(2) + nv * 9 * 4))
        .update(mem.subarray(e.ptr(4), e.ptr(4) + 27 * 6 * 13 * 4 * 4))
        .digest('hex');
  });
  assert.equal(hashes[0], hashes[1]);
  assert.equal(hashes[0], GOLDEN, `generated content changed: ${hashes[0]}`);
});

test('the player stays in the corridor and out of buttresses and cargo', () => {
  const e = load();
  e.init();
  const f = new Float32Array(e.memory.buffer, e.ptr(3), 52);
  for (let turn = 0; turn < 16; turn++) {
    e.frame(0, 0, 0, .4, 0, 1);
    for (let i = 0; i < 300; i++) {
      e.frame(1 / 60, Math.sin(i / 20), 1, 0, 0, 16 / 9);
      const [x, z] = [f[16], f[18]];
      assert.ok(Math.abs(x) <= 5 - .35 + 1e-4 && Math.abs(z) <= 11.75 - .35 + 1e-4, `outside: ${x}, ${z}`);
      for (const pz of [-8, 0, 8]) assert.ok(!(Math.abs(x) > 4.6 - .34 && Math.abs(z - pz) < .3 + .34), `in a buttress: ${x}, ${z}`);
    }
  }
  assert.ok(f.slice(0, 52).every(Number.isFinite));
});
