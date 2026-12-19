import assert from 'node:assert/strict';
import {mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {spawnSync} from 'node:child_process';
import test from 'node:test';
import {formatComparison, readBaseline} from '../tools/compare-size.mjs';

const report = (bytes, component = {raw: 20, packed: 20}) => ({
  'JS + shaders': component,
  'HTML + boot script': {raw: 20, packed: 20},
  'index.html': {raw: bytes, packed: bytes},
});

test('reports growth, shrinkage, and no change from final HTML bytes', () => {
  const current = {htmlBytes: 120, components: report(120)};
  assert.match(formatComparison({htmlBytes: 100, components: report(100)}, current), /index\.html  100 -> 120 \(\+20 B\)/);
  assert.match(formatComparison({htmlBytes: 140, components: report(140)}, current), /index\.html  140 -> 120 \(-20 B\)/);
  assert.match(formatComparison(current, current), /index\.html  120 -> 120 \(0 B\)/);
  assert.match(formatComparison({htmlBytes: 100, components: report(100)}, current), /HTML \+ boot script packed  20 -> 20 \(0 B\)/);
  const componentDelta = formatComparison(
      {htmlBytes: 100, components: report(100, {raw: 50, packed: 30})},
      {htmlBytes: 120, components: report(120, {raw: 55, packed: 33})});
  assert.match(componentDelta, /JS \+ shaders raw      50 -> 55 \(\+5 B\)/);
  assert.match(componentDelta, /JS \+ shaders packed  30 -> 33 \(\+3 B\)/);
});

test('reads an old packed HTML page as a final-byte baseline', () => {
  const dir = mkdtempSync(join(tmpdir(), '96k-size-'));
  try {
    const path = join(dir, 'base.html');
    const html = '<!doctype html><plaintext>packed game';
    writeFileSync(path, html);
    assert.deepEqual(readBaseline(path), {htmlBytes: Buffer.byteLength(html), components: null});
  } finally {
    rmSync(dir, {recursive: true, force: true});
  }
});

test('missing and invalid requested reports fail with a diagnostic', () => {
  const dir = mkdtempSync(join(tmpdir(), '96k-size-'));
  try {
    const invalid = join(dir, 'invalid.json');
    writeFileSync(invalid, '{not json');
    for (const path of [join(dir, 'missing.json'), invalid]) {
      const result = spawnSync(process.execPath, [new URL('../tools/compare-size.mjs', import.meta.url).pathname, path], {encoding: 'utf8'});
      assert.notEqual(result.status, 0);
      assert.match(result.stderr, /Cannot compare sizes:/);
      if (path === invalid) assert.match(result.stderr, /not valid JSON/);
    }
    assert.throws(() => readBaseline(invalid), /not valid JSON/);
    assert.throws(() => readBaseline(join(dir, 'missing.json')), /ENOENT/);
  } finally {
    rmSync(dir, {recursive: true, force: true});
  }
});

test('only architecture comparisons above +100 B warn and still succeed', t => {
  const dir = mkdtempSync(join(tmpdir(), '96k-review-'));
  t.after(() => rmSync(dir, {recursive: true, force: true}));
  const baseline = join(dir, 'base.json');
  const bytes = readFileSync(new URL('../dist/index.html', import.meta.url)).length;
  const cli = new URL('../tools/compare-size.mjs', import.meta.url).pathname;
  for (const [delta, architecture, warns] of [
    [-101, true, false], [100, true, false], [101, true, true], [101, false, false],
  ]) {
    writeFileSync(baseline, JSON.stringify(report(bytes - delta)));
    const args = [cli, baseline];
    if (architecture) args.push('--architecture');
    const result = spawnSync(process.execPath, args, {encoding: 'utf8'});
    assert.equal(result.status, 0, result.stderr);
    assert.equal(result.stderr.includes('Architecture review'), warns);
  }
});
