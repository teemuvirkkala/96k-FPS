// Runs inside the packed page. The loader passes the wasm bytes as `W`;
// the build replaces VS and FS with the minified shaders.
/* global W, Z, VS, FS, SV, SF */
const c = document.querySelector('canvas');
const hud = document.getElementById('h');
// The page's size as fetched, linked to the unchanged file. Saving the page
// from the browser re-encodes the payload as text, so a saved copy is bigger.
document.getElementById('d').textContent = Z.toLocaleString('en') + ' bytes \u2193';
onerror = onunhandledrejection = (ev) => hud.textContent = ev.reason || ev.message || ev;
// Laptops with two GPUs may otherwise give the page the slower one.
const gl = c.getContext('webgl2', {powerPreference: 'high-performance'});
if (!gl) throw 'WebGL2 is not available';

WebAssembly.instantiate(W).then(({instance: {exports: e}}) => {
  const n = e.init();
  const M = e.memory.buffer;
  const F = new Float32Array(M, e.ptr(3), 52);

  const program = (vs, fs) => {
    const p = gl.createProgram();
    [[gl.VERTEX_SHADER, vs], [gl.FRAGMENT_SHADER, fs]].forEach(([t, s]) => {
      const o = gl.createShader(t);
      gl.shaderSource(o, s);
      gl.compileShader(o);
      gl.attachShader(p, o);
    });
    gl.linkProgram(p);
    if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw gl.getProgramInfoLog(p);
    return p;
  };
  const Q = program(SV, SF), uQ = gl.getUniformLocation(Q, 'Q');
  const P = program(VS, FS);
  gl.useProgram(P);
  const u = (s) => gl.getUniformLocation(P, s);
  const uV = u('V'), uE = u('E'), uL = u('L');

  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(M, e.ptr(2), n * 9), gl.STATIC_DRAW);
  [3, 3, 2, 1].reduce((o, s, i) => {
    gl.enableVertexAttribArray(i);
    gl.vertexAttribPointer(i, s, gl.FLOAT, false, 36, o);
    return o + s * 4;
  }, 0);

  const af = gl.getExtension('EXT_texture_filter_anisotropic');
  for (let i = 0; i < 2; i++) {
    const T = gl.TEXTURE_2D_ARRAY;
    gl.activeTexture(gl.TEXTURE0 + i);
    gl.bindTexture(T, gl.createTexture());
    gl.texStorage3D(T, 10, i ? gl.RGBA8 : gl.SRGB8_ALPHA8, 512, 512, 8);
    gl.texSubImage3D(T, 0, 0, 0, 0, 512, 512, 8, gl.RGBA, gl.UNSIGNED_BYTE,
        new Uint8Array(M, e.ptr(i), 8 * 512 * 512 * 4));
    gl.generateMipmap(T);
    gl.texParameteri(T, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
    if (af) gl.texParameterf(T, af.TEXTURE_MAX_ANISOTROPY_EXT, 8);
    gl.uniform1i(u('AB'[i]), i);
  }

  // Linear RGBA8 images from wasm: the repeating detail map for all
  // non-luminous surfaces, and the contact map (no mipmaps).
  const D = gl.TEXTURE_2D, image = (unit, name, i, w, h) => {
    gl.activeTexture(gl.TEXTURE0 + unit);
    gl.bindTexture(D, gl.createTexture());
    gl.texImage2D(D, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(M, e.ptr(i), w * h * 4));
    gl.uniform1i(u(name), unit);
  };
  image(4, 'D', 5, 256, 256);
  gl.generateMipmap(D);
  image(5, 'C', 6, 256, 512);
  gl.texParameteri(D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);

  // Bounce light: a grid of probes (see lib.rs), blended by the hardware.
  const T3 = gl.TEXTURE_3D;
  gl.activeTexture(gl.TEXTURE3);
  gl.bindTexture(T3, gl.createTexture());
  gl.texImage3D(T3, 0, gl.RGBA16F, 27, 6, 13, 0, gl.RGBA, gl.FLOAT, new Float32Array(M, e.ptr(4), 27 * 6 * 13 * 4));
  gl.texParameteri(T3, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
  gl.uniform1i(u('I'), 3);

  // Shadow maps: one depth layer per light, sampled with hardware comparison.
  // The light's projection mirrors the image, so back-face culling keeps the
  // faces turned away from the light: surfaces facing it never shadow themselves.
  const SM = 1024, T = gl.TEXTURE_2D_ARRAY, shadowTexture = gl.createTexture();
  gl.activeTexture(gl.TEXTURE2);
  gl.bindTexture(T, shadowTexture);
  gl.texStorage3D(T, 1, gl.DEPTH_COMPONENT24, SM, SM, 4);
  gl.texParameteri(T, gl.TEXTURE_COMPARE_MODE, gl.COMPARE_REF_TO_TEXTURE);
  gl.texParameteri(T, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
  gl.texParameteri(T, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
  gl.uniform1i(u('S'), 2);
  const FB = gl.FRAMEBUFFER, shadowBuffer = gl.createFramebuffer();
  // Nothing moves yet, so the shadow maps are drawn once (ADR-0007). Set
  // `shadows` again when something moves. #shadows in the address redraws
  // them every frame, to measure what that costs.
  const everyFrame = location.hash == '#shadows';
  let shadows = 1;
  gl.enable(gl.DEPTH_TEST);
  gl.enable(gl.CULL_FACE);

  // Input. Keyboard and mouse (pointer lock) on desktop. On touch screens the
  // left half of the screen is a movement stick, the right half turns the view.
  const keys = {};
  onkeydown = (ev) => keys[ev.code] = 1;
  onkeyup = (ev) => keys[ev.code] = 0;
  let lookX = 0, lookY = 0;
  onmousemove = (ev) => {
    if (document.pointerLockElement) lookX += ev.movementX * .0025, lookY += ev.movementY * .0025;
  };
  const touches = {};  // pointerId -> [x, y, start x, start y, is stick]
  c.onpointerdown = (ev) => {
    if (ev.pointerType == 'mouse') return c.requestPointerLock();
    if (!document.fullscreenElement) document.documentElement.requestFullscreen?.().catch(() => 0);
    touches[ev.pointerId] = [ev.clientX, ev.clientY, ev.clientX, ev.clientY, ev.clientX < innerWidth / 2];
  };
  c.onpointermove = (ev) => {
    const t = touches[ev.pointerId];
    if (!t) return;
    if (!t[4]) lookX += (ev.clientX - t[0]) * .006, lookY += (ev.clientY - t[1]) * .006;
    t[0] = ev.clientX;
    t[1] = ev.clientY;
  };
  c.onpointerup = c.onpointercancel = (ev) => delete touches[ev.pointerId];

  // HUD, once a second: frames, average and worst frame time, and the GPU's
  // time per frame where the browser offers a timer query (most desktops).
  // The frame loop allocates nothing, so garbage collection cannot stall it:
  // queries are reused, uniforms are read from F at an offset.
  const tq = gl.getExtension('EXT_disjoint_timer_query_webgl2'), queries = [], spare = [];
  let last = 0, frames = 0, second = 0, worst = 0, gpu = 0, gpuFrames = 0;
  const ms = (x) => x.toFixed(1) + ' ms';
  const k = (a, b) => keys[a] || keys[b] ? 1 : 0;
  const loop = (now) => {
    requestAnimationFrame(loop);
    const dt = last ? (now - last) / 1000 : 0;
    if (!last) second = now;
    last = now;
    worst = Math.max(worst, dt);
    while (queries[0] && gl.getQueryParameter(queries[0], gl.QUERY_RESULT_AVAILABLE)) {
      const q = queries.shift();
      if (!gl.getParameter(tq.GPU_DISJOINT_EXT)) gpu += gl.getQueryParameter(q, gl.QUERY_RESULT), gpuFrames++;
      spare.push(q);
    }
    if (++frames && now - second > 1000) {
      hud.textContent = frames + ' fps, ' + ms((now - second) / frames) + ', worst ' + ms(worst * 1e3) +
          (gpuFrames ? ', GPU ' + ms(gpu / gpuFrames / 1e6) : '');
      frames = worst = gpu = gpuFrames = 0;
      second = now;
    }
    let sx = k('KeyD', 'ArrowRight') - k('KeyA', 'ArrowLeft');
    let sz = k('KeyW', 'ArrowUp') - k('KeyS', 'ArrowDown');
    for (const id in touches) {
      const t = touches[id];
      if (t[4]) sx += (t[0] - t[2]) / 50, sz -= (t[1] - t[3]) / 50;
    }
    const r = Math.min(devicePixelRatio, 2);
    const w = c.clientWidth * r | 0, h = c.clientHeight * r | 0;
    if (c.width != w || c.height != h) c.width = w, c.height = h;
    e.frame(dt, sx, sz, lookX, lookY, w / h);
    lookX = lookY = 0;

    if (tq) {
      queries.push(spare.pop() || gl.createQuery());
      gl.beginQuery(tq.TIME_ELAPSED_EXT, queries.at(-1));
    }
    if (shadows || everyFrame) {
      shadows = 0;
      gl.useProgram(Q);
      gl.bindFramebuffer(FB, shadowBuffer);
      gl.viewport(0, 0, SM, SM);
      for (let i = 0; i < 4; i++) {
        gl.framebufferTextureLayer(FB, gl.DEPTH_ATTACHMENT, shadowTexture, 0, i);
        gl.clear(gl.DEPTH_BUFFER_BIT);
        gl.uniform3fv(uQ, F, 20 + i * 4, 3);
        gl.drawArrays(gl.TRIANGLES, 0, n);
      }
      gl.bindFramebuffer(FB, null);
      gl.useProgram(P);
    }
    gl.viewport(0, 0, w, h);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    gl.uniformMatrix4fv(uV, false, F, 0, 16);
    gl.uniform4fv(uE, F, 16, 4);
    gl.uniform4fv(uL, F, 20, 32);
    gl.drawArrays(gl.TRIANGLES, 0, n);
    if (tq) gl.endQuery(tq.TIME_ELAPSED_EXT);
  };
  requestAnimationFrame(loop);
});
