// Builds the texture slice from C and from Rust, and from the full src/main.c
// for reference, then compares size, output bytes and time.
//
//   node experiments/rust-slice/compare.mjs
//
// Needs what `npm run build` needs, plus Rust with the wasm32-unknown-unknown
// target (`rustup target add wasm32-unknown-unknown`).

import {execFileSync} from 'node:child_process';
import {mkdirSync, readFileSync} from 'node:fs';
import {deflateRawSync} from 'node:zlib';
import {createHash} from 'node:crypto';

const here = new URL('.', import.meta.url).pathname;
const root = new URL('../..', import.meta.url).pathname;
const out = here + 'out/';
mkdirSync(out, {recursive: true});
const env = {...process.env, PATH: root + 'node_modules/.bin:' + process.env.PATH};
const run = (cmd, args, opts = {}) => execFileSync(cmd, args, {stdio: 'inherit', env, ...opts});

// The same flags as tools/build.mjs.
const clang = (src, dst) => run(process.env.CLANG || 'clang', [
  '--target=wasm32', '-Oz', '-flto', '-nostdlib', '-mbulk-memory',
  '-Wall', '-Wextra', '-Wno-unused-parameter', '-Werror',
  '-Wl,--no-entry', '-Wl,--gc-sections', '-Wl,-z,stack-size=65536',
  '-o', dst, src,
]);
const opt = (src, dst, extra = []) => run(root + 'node_modules/.bin/wasm-opt', [
  '-Oz', '--strip-debug', '--strip-producers', '--strip-target-features', ...extra, src, '-o', dst,
]);

clang(root + 'src/main.c', out + 'main.wasm');
opt(out + 'main.wasm', out + 'main.wasm');
clang(here + 'slice.c', out + 'c.wasm');
opt(out + 'c.wasm', out + 'c.wasm');
run('cargo', ['build', '--release', '--quiet'], {cwd: here + 'rust'});
const cargoOut = here + 'rust/target/wasm32-unknown-unknown/release/slice.wasm';
opt(cargoOut, out + 'rust.wasm');

// Textures, detail tile and material means. The full build has no export for
// the means, so they are compared between the two slices only.
const TEX = 8 * 512 * 512 * 4, DETAIL = 256 * 256 * 4;
const generate = (file, ptrs) => {
  const wasm = readFileSync(file);
  let e, ms = Infinity;
  for (let run = 0; run < 3; run++) {  // the fastest of three fresh instances
    e = new WebAssembly.Instance(new WebAssembly.Module(wasm), {}).exports;
    const t0 = performance.now();
    e.init();
    ms = Math.min(ms, performance.now() - t0);
  }
  const mem = new Uint8Array(e.memory.buffer);
  const part = (i, n) => mem.slice(e.ptr(ptrs[i]), e.ptr(ptrs[i]) + n);
  const tex = createHash('sha256').update(part(0, TEX)).update(part(1, TEX)).update(part(2, DETAIL)).digest('hex');
  const means = ptrs[3] == null ? null : createHash('sha256').update(part(3, 8 * 6 * 4)).digest('hex');
  return {wasm, ms, tex, means, imports: WebAssembly.Module.imports(new WebAssembly.Module(wasm)).length,
    exports: WebAssembly.Module.exports(new WebAssembly.Module(wasm)).map((x) => x.name)};
};
const main = generate(out + 'main.wasm', [0, 1, 5]);
const c = generate(out + 'c.wasm', [0, 1, 2, 3]);
const rust = generate(out + 'rust.wasm', [0, 1, 2, 3]);

const z = (b) => deflateRawSync(b, {level: 9}).length;
const row = (name, r) => console.log(name.padEnd(16) + String(r.wasm.length).padStart(7) +
  String(z(r.wasm)).padStart(8) + `${r.ms.toFixed(0)} ms`.padStart(10) + `  ${r.tex.slice(0, 12)}  ` +
  `${r.imports} imports, exports ${r.exports.join(' ')}`);
console.log('\n' + 'module'.padEnd(16) + 'raw'.padStart(7) + 'packed'.padStart(8) + 'init'.padStart(10) + '  textures');
row('main.c (full)', main);
row('C slice', c);
row('Rust slice', rust);
const d = rust.wasm.length - c.wasm.length, dz = z(rust.wasm) - z(c.wasm);
console.log(`\nRust - C: ${d >= 0 ? '+' : ''}${d} raw, ${dz >= 0 ? '+' : ''}${dz} packed`);
console.log('C slice textures match main.c:', c.tex == main.tex);
console.log('Rust textures match C:', rust.tex == c.tex, '| means match:', rust.means == c.means);
if (c.tex != main.tex || rust.tex != c.tex || rust.means != c.means) process.exit(1);
