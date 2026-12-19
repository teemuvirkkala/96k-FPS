// Isolates texture filtering and mip bias (issue #34) on one fixed material
// build: still captures of the oblique deck and a perpendicular wall, the
// temporal instability of slow walks and pans, and frame time, for each
// setting. Then checks the production page with and without anisotropic
// filtering. Writes dist/shots/filtering/. Needs Playwright.
import {strict as assert} from 'node:assert';
import {execFileSync} from 'node:child_process';
import {mkdirSync, writeFileSync} from 'node:fs';
import {createRequire} from 'node:module';
import {server} from './serve.mjs';
import {install, layout} from './capture.mjs';

const {chromium} = createRequire(import.meta.url)('playwright');
const out = 'dist/shots/filtering';
mkdirSync(out, {recursive: true});
const settings = {
  // The detail map's default filter, as in 0.3.15-alpha: nearest texel,
  // linear between mip levels.
  baseline: {detail: 'nearest'},
  trilinear: {},
  'detail-af4': {detail: 'linear', detailAF: 4},
  'detail-af8': {detail: 'linear', detailAF: 8},
  af16: {detail: 'linear', detailAF: 16, arrayAF: 16},
  'bias-0.25': {bias: -.25},
  'bias-0.5': {bias: -.5},
};
// (x, z, yaw, pitch); the eye is at 1.65 m. Deck: down the corridor at
// (0, 10). Wall: the control, 0.5 m from the +X wall.
const views = {deck: [0, 10, 0, -.47], wall: [5.5, 2, Math.PI / 2, 0]};
// The deck crop is the plating from 1 m out to the far doors; the wall crop
// is the middle of the panel.
const crops = {deck: [0, 200, 1280, 520], wall: [332, 182, 616, 330]};
const steps = 31, path = (f) => Array.from({length: steps}, (_, i) => f(i));
const paths = {
  // 2 cm a frame, about 1.2 m/s at 60 fps.
  'deck-walk': ['deck', path(i => [0, 10 - .02 * i, 0, -.47])],
  // 0.002 rad a frame, about 1 pixel at 1280 x 720.
  'deck-pan': ['deck', path(i => [0, 10, .002 * i, -.47])],
  'wall-pan': ['wall', path(i => [5.5, 2, Math.PI / 2 + .002 * i, 0])],
};
const report = {views, crops, paths: Object.fromEntries(Object.entries(paths).map(([k, [v, p]]) =>
  [k, {crop: v, from: p[0], to: p.at(-1), frames: p.length}])), settings, results: {}};

execFileSync(process.execPath, ['tools/build.mjs', '--diagnostics'], {stdio: 'inherit'});
const browser = await chromium.launch({args: ['--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']});
await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
const base = 'http://127.0.0.1:' + server.address().port + '/';

// Mean absolute RGB difference (0..255) and share of pixels that differ by
// more than 2 levels in any channel, within a crop of two PNGs.
const compare = (page, a, b, [x, y, w, h]) => page.evaluate(async ({a, b, x, y, w, h}) => {
  const read = async (s) => {
    const bitmap = await createImageBitmap(await (await fetch('data:image/png;base64,' + s)).blob());
    const ctx = new OffscreenCanvas(w, h).getContext('2d');
    ctx.drawImage(bitmap, -x, -y);
    return ctx.getImageData(0, 0, w, h).data;
  };
  const [p, q] = [await read(a), await read(b)];
  let sum = 0, changed = 0;
  for (let i = 0; i < p.length; i += 4) {
    let m = 0;
    for (let c = 0; c < 3; c++) {
      const d = Math.abs(p[i + c] - q[i + c]);
      sum += d;
      m = Math.max(m, d);
    }
    if (m > 2) changed++;
  }
  return {mean: sum / (p.length * .75), changed: changed / (p.length / 4)};
}, {a, b, x, y, w, h});

const stills = {};
try {
  for (const [name, sampling] of Object.entries(settings)) {
    console.log(name);
    const page = await browser.newPage({viewport: {width: 1280, height: 720}});
    page.on('pageerror', error => console.error(name, error));
    await page.addInitScript(install, {layout, mode: name, side: 512, scale: 1, exportMaps: false, sampling});
    await page.goto(base + 'diagnostics/index.html');
    await page.waitForFunction(() => {
      const status = document.querySelector('#h').textContent;
      if (status != 'loading') throw Error(status);
      return !!capture.draw;
    });
    const result = {stills: {}, motion: {}};
    mkdirSync(out + '/' + name, {recursive: true});
    for (const [view, pose] of Object.entries(views)) {
      const {images, renderer, anisotropy, hdr} = await page.evaluate(args => capture.draw(args),
          {view: pose, crop: crops[view]});
      Object.assign(report, {renderer, browser: browser.version()});
      assert(hdr);
      result.anisotropy = anisotropy;
      writeFileSync(out + '/' + name + '/' + view + '.png', Buffer.from(images.full, 'base64'));
      (stills[view] ??= {})[name] = images.full;
      result.stills[view] = await compare(page, stills[view].baseline, images.full, crops[view]);
    }
    for (const [motion, [view, poses]] of Object.entries(paths)) {
      const {peak, ...metrics} = await page.evaluate(args => capture.motion(args), {poses, crop: crops[view]});
      writeFileSync(out + '/' + name + '/' + motion + '-peak.png', Buffer.from(peak, 'base64'));
      result.motion[motion] = metrics;
    }
    result.time = await page.evaluate(args => capture.time(args), {view: views.deck});
    report.results[name] = result;
    console.log(JSON.stringify(result));
    await page.close();
  }

  // The shipped page with and without EXT_texture_filter_anisotropic.
  execFileSync(process.execPath, ['tools/build.mjs'], {stdio: 'inherit'});
  report.production = {};
  for (const present of [true, false]) {
    const page = await browser.newPage({viewport: {width: 1280, height: 720}});
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    page.on('console', m => m.type() == 'error' && errors.push(m.text()));
    if (!present) await page.addInitScript(() => {
      const get = WebGL2RenderingContext.prototype.getExtension;
      WebGL2RenderingContext.prototype.getExtension = function (name) {
        return name == 'EXT_texture_filter_anisotropic' ? null : get.call(this, name);
      };
    });
    await page.goto(base);
    await page.waitForFunction(() => /fps/.test(document.getElementById('h').textContent), null, {timeout: 60000});
    const state = await page.evaluate(() => {
      const gl = document.querySelector('canvas').getContext('webgl2');
      const af = gl.getSupportedExtensions().includes('EXT_texture_filter_anisotropic') &&
          gl.getExtension('EXT_texture_filter_anisotropic');
      return {error: gl.getError(), hud: document.getElementById('h').textContent,
        max: af ? gl.getParameter(af.MAX_TEXTURE_MAX_ANISOTROPY_EXT) : null};
    });
    await page.screenshot({path: out + '/production-' + (present ? 'af' : 'no-af') + '.png'});
    report.production[present ? 'af' : 'no-af'] = {...state, errors};
    assert.equal(state.error, 0);
    assert.deepEqual(errors, []);
    await page.close();
  }
  writeFileSync(out + '/report.json', JSON.stringify(report, null, 2) + '\n');
  console.log(report.renderer, out + '/report.json');
} finally {
  server.close();
  await browser.close();
}
