// Opens dist/index.html in headless Chromium as a desktop and as a phone,
// walks a few steps, and saves screenshots to dist/shots/. Fails on page errors.
// Needs Playwright (preinstalled in Claude Code cloud sessions, or npm i -g playwright).
import {createRequire} from 'node:module';
import {mkdirSync, statSync} from 'node:fs';
import {server} from './serve.mjs';

const {chromium, devices} = createRequire(import.meta.url)('playwright');
const out = new URL('../dist/shots/', import.meta.url).pathname;
mkdirSync(out, {recursive: true});
await new Promise((r) => server.listen(0, r));
const url = `http://localhost:${server.address().port}/`;
const browser = await chromium.launch({args: ['--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']});
let failed = false;

for (const [name, options] of [
  ['desktop', {viewport: {width: 1280, height: 720}}],
  ['phone', {...devices['Pixel 7 landscape']}],
]) {
  const page = await browser.newPage(options);
  // A full-resolution Pixel 7 frame can take seconds on software WebGL.
  // Allow the HUD and screenshot to wait for several queued frames.
  page.setDefaultTimeout(60000);
  page.on('pageerror', (e) => { failed = true; console.error(name, 'page error:', e.message); });
  page.on('console', (m) => m.type() == 'error' && console.error(name, 'console:', m.text()));
  await page.goto(url);
  await page.waitForFunction(() => /fps/.test(document.getElementById('h').textContent))
      .catch(async () => { failed = true; console.error(name, 'HUD:', await page.textContent('#h')); });
  await page.screenshot({path: `${out}${name}-start.png`});
  // Synthetic touches: drag on the right half to turn around, then hold the
  // left-half stick forward. This exercises the phone controls on both pages.
  const touch = (type, id, x, y) => page.evaluate(([type, id, x, y]) =>
    document.querySelector('canvas').dispatchEvent(new PointerEvent(type,
        {pointerType: 'touch', pointerId: id, clientX: x * innerWidth, clientY: y * innerHeight})),
  [type, id, x, y]);
  await touch('pointerdown', 1, .9, .5);
  for (let i = 1; i <= 10; i++) await touch('pointermove', 1, .9 - i * .012, .5 - i * .004);
  await touch('pointerup', 1, .3, .44);
  await touch('pointerdown', 2, .2, .7);
  await touch('pointermove', 2, .2, .2);
  await page.waitForTimeout(4000);
  await touch('pointerup', 2, .2, .2);
  await page.screenshot({path: `${out}${name}-walked.png`});
  // getContext returns the page's own context: a non-zero error means a draw failed.
  const glError = await page.evaluate(() => document.querySelector('canvas').getContext('webgl2').getError());
  if (glError) { failed = true; console.error(name, 'WebGL error', glError); }
  // The download link shows the page's real size.
  const size = statSync(new URL('../dist/index.html', import.meta.url)).size.toLocaleString('en') + ' bytes \u2193';
  const shown = await page.textContent('#d');
  if (shown != size) { failed = true; console.error(name, `size shows "${shown}", expected "${size}"`); }
  console.log(name, await page.textContent('#h'), '|', shown);
}
await browser.close();
server.close();
if (failed) process.exit(1);
