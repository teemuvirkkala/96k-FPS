// Runs inside the packed page. The loader passes the wasm bytes as `W`;
// the build replaces VS and FS with the minified shaders.
/* global W, Z, VS, FS, SV, SF, PV, PF, DIAGNOSTICS */
const c = document.querySelector('canvas');
const hud = document.getElementById('h');
// The page's size as fetched, linked to the unchanged file. Saving the page
// from the browser re-encodes the payload as text, so a saved copy is bigger.
const bytes = Z.toLocaleString('en');
document.getElementById('d').textContent = bytes + ' bytes \u2193';
onerror = onunhandledrejection = (ev) => hud.textContent = ev.reason || ev.message || ev;
// Laptops with two GPUs may otherwise give the page the slower one. The scene
// is drawn into its own multisampled target, so the canvas needs neither.
const gl = c.getContext('webgl2', {powerPreference: 'high-performance', antialias: false, depth: false});
if (!gl) throw 'WebGL2 is not available';

WebAssembly.instantiate(W).then(({instance: {exports: e}}) => {
  let n = e.init();
  const side = DIAGNOSTICS ? capture.prepare(e) : 512;
  const M = e.memory.buffer;
  const F = new Float32Array(M, e.ptr(PTR_FRAME), FRAME_LEN);

  const program = (vs, fs) => {
    const p = gl.createProgram();
    [[gl.VERTEX_SHADER, vs], [gl.FRAGMENT_SHADER, fs]].forEach(([t, s]) => {
      const o = gl.createShader(t);
      gl.shaderSource(o, DIAGNOSTICS ? capture.shader(s) : s);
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
  const impact = u('J'), uV = u('V'), uE = u('E'), uL = u('L'), uH = u('H'), qH = gl.getUniformLocation(Q, 'H');
  const O = program(PV, PF), uT = gl.getUniformLocation(O, 'T'), uB = gl.getUniformLocation(O, 'B'),
      uK = gl.getUniformLocation(O, 'K');

  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(M, e.ptr(PTR_VERTICES), n * VERTEX_STRIDE), gl.STATIC_DRAW);
  [3, 3, 2, 1].reduce((o, s, i) => {
    gl.enableVertexAttribArray(i);
    gl.vertexAttribPointer(i, s, gl.FLOAT, false, VERTEX_STRIDE * 4, o);
    return o + s * 4;
  }, 0);

  // 8x anisotropic filtering on both arrays, or what the device allows. The
  // detail map gets trilinear filtering but no AF, and no mip bias anywhere:
  // neither helped on the oblique deck (issue #34).
  const af = gl.getExtension('EXT_texture_filter_anisotropic'),
      aniso = af && Math.min(8, gl.getParameter(af.MAX_TEXTURE_MAX_ANISOTROPY_EXT));
  for (let i = 0; i < 2; i++) {
    const T = gl.TEXTURE_2D_ARRAY;
    gl.activeTexture(gl.TEXTURE0 + i);
    gl.bindTexture(T, gl.createTexture());
    gl.texStorage3D(T, DIAGNOSTICS ? Math.log2(side) + 1 : 10, i ? gl.RGBA8 : gl.SRGB8_ALPHA8,
        DIAGNOSTICS ? side : 512, DIAGNOSTICS ? side : 512, 10);
    gl.texSubImage3D(T, 0, 0, 0, 0, DIAGNOSTICS ? side : 512, DIAGNOSTICS ? side : 512, 10,
        gl.RGBA, gl.UNSIGNED_BYTE,
        new Uint8Array(M, e.ptr(i ? PTR_NORMALS : PTR_ALBEDO), 10 * (DIAGNOSTICS ? side : 512) ** 2 * 4));
    gl.generateMipmap(T);
    gl.texParameteri(T, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
    if (DIAGNOSTICS) capture.filter(gl, af, T);
    else if (af) gl.texParameterf(T, af.TEXTURE_MAX_ANISOTROPY_EXT, aniso);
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
  image(4, 'D', PTR_DETAIL, 256, 256);
  gl.texParameteri(D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
  gl.generateMipmap(D);
  if (DIAGNOSTICS) capture.filter(gl, af, D);
  image(5, 'C', PTR_CONTACT, 256, 512);
  gl.texParameteri(D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);

  // Bounce light: a grid of probes (see lib.rs), blended by the hardware.
  const T3 = gl.TEXTURE_3D;
  gl.activeTexture(gl.TEXTURE3);
  gl.bindTexture(T3, gl.createTexture());
  gl.texImage3D(T3, 0, gl.RGBA16F, 27, 6, 13, 0, gl.RGBA, gl.FLOAT, new Float32Array(M, e.ptr(PTR_PROBES), 27 * 6 * 13 * 4));
  gl.texParameteri(T3, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
  gl.uniform1i(u('I'), 3);

  // Shadow maps: one depth layer per light, sampled with hardware comparison.
  // The light's projection mirrors the image, so back-face culling keeps the
  // faces turned away from the light: surfaces facing it never shadow themselves.
  const SM = 1024, T = gl.TEXTURE_2D_ARRAY, shadowTexture = gl.createTexture();
  gl.activeTexture(gl.TEXTURE2);
  gl.bindTexture(T, shadowTexture);
  gl.texStorage3D(T, 1, gl.DEPTH_COMPONENT24, SM, SM, 5);
  gl.texParameteri(T, gl.TEXTURE_COMPARE_MODE, gl.COMPARE_REF_TO_TEXTURE);
  gl.texParameteri(T, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
  gl.texParameteri(T, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
  gl.uniform1i(u('S'), 2);
  const FB = gl.FRAMEBUFFER, shadowBuffer = gl.createFramebuffer();
  // Refresh cached shadows during door motion (ADR-0007). #shadows in the address redraws
  // them every frame, to measure what that costs.
  const everyFrame = location.hash == '#shadows';
  let shadows = 1;
  gl.enable(gl.DEPTH_TEST);
  gl.enable(gl.CULL_FACE);

  // Bloom (ADR-0012). The scene is drawn with 4x multisampling into a linear
  // RGBA16F target, resolved into a texture (unit 6), reduced to a quarter
  // of the size keeping only bright light (unit 7), blurred across (unit 8)
  // and down (unit 7), and added back before tone mapping. Without float
  // targets (or with #ldr in the address) room.frag tone maps into RGBA8 and
  // the resolve goes straight to the canvas.
  const RB = gl.RENDERBUFFER, sceneBuffer = gl.createFramebuffer(), colour = gl.createRenderbuffer(),
      depth = gl.createRenderbuffer();
  let hdr = location.hash != '#ldr' &&
      (gl.getExtension('EXT_color_buffer_float') || gl.getExtension('EXT_color_buffer_half_float'));
  const targets = [6, 7, 8].map((unit) => {
    const f = gl.createFramebuffer(), t = gl.createTexture();
    gl.activeTexture(gl.TEXTURE0 + unit);
    gl.bindTexture(D, t);
    gl.texParameteri(D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.bindFramebuffer(FB, f);
    gl.framebufferTexture2D(FB, gl.COLOR_ATTACHMENT0, D, t, 0);
    return f;
  });
  let size = '';
  const resize = (w, h) => {
    const f = hdr ? gl.RGBA16F : gl.RGBA8, samples = Math.min(4, gl.getInternalformatParameter(RB, f, gl.SAMPLES)[0] | 0);
    gl.bindFramebuffer(FB, sceneBuffer);
    [[colour, f, gl.COLOR_ATTACHMENT0], [depth, gl.DEPTH_COMPONENT24, gl.DEPTH_ATTACHMENT]].forEach(([r, f, a]) => {
      gl.bindRenderbuffer(RB, r);
      gl.renderbufferStorageMultisample(RB, samples, f, w, h);
      gl.framebufferRenderbuffer(FB, a, RB, r);
    });
    for (let i = 0; hdr && i < 3; i++) {
      gl.activeTexture(gl.TEXTURE6 + i);
      gl.texImage2D(D, 0, gl.RGBA16F, i ? w + 3 >> 2 : w, i ? h + 3 >> 2 : h, 0, gl.RGBA, gl.HALF_FLOAT, null);
    }
    const complete = (f) => gl.bindFramebuffer(FB, f) || gl.checkFramebufferStatus(FB) == gl.FRAMEBUFFER_COMPLETE;
    if (hdr && !(complete(sceneBuffer) && complete(targets[0]) && complete(targets[1]))) return hdr = 0, resize(w, h);
    gl.uniform1f(u('X'), hdr ? 1 : 0);
  };
  // A post pass into target f (null: the canvas), reading units t and b.
  const pass = (f, w, h, t, b, x, y, mode) => {
    gl.bindFramebuffer(FB, f);
    gl.viewport(0, 0, w, h);
    gl.uniform1i(uT, t);
    gl.uniform1i(uB, b);
    gl.uniform3f(uK, x, y, mode);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  };

  // Input. Keyboard and mouse (pointer lock) on desktop. On touch screens the
  // left half of the screen is a movement stick, the right half turns the view.
  const keys = {};
  const action = document.createElement('button');
  action.style.cssText = 'position:fixed;right:7%;bottom:18%;min-width:96px;height:52px;border:1px solid #8ff;border-radius:8px;background:#10242ddd;color:white;font:bold 16px monospace;touch-action:none';
  action.hidden = true;
  document.body.append(action);
  // A second finger can operate the door while the first holds the stick.
  action.onpointerdown = (ev) => {
    if (ev.button == 0) e.interact();
  };
  action.onclick = (ev) => {
    if (!ev.detail) e.interact(); // Keyboard activation of the focused button.
  };
  // Keep the gun in view space, above the room even against a wall. Only
  // redraw the transparent layer during a shot, a charge or a resize.
  const overlay = document.createElement('canvas'), g = overlay.getContext('2d');
  overlay.style.cssText = 'inset:0;pointer-events:none';
  c.after(overlay);
  const cyan = '#52edff', hot = '#ffae36';
  const drawGun = (w, h, charge, flash, power) => {
    if (overlay.width != w || overlay.height != h) overlay.width = w, overlay.height = h;
    g.resetTransform();
    g.clearRect(0, 0, w, h);
    const scale = Math.min(w, h) / 600;
    g.setTransform(scale, 0, 0, scale, w / 2, h / 2);
    const colour = charge || power && flash ? hot : cyan;
    const ring = (x, y, radius, width, paint, fraction = 1) => {
      g.beginPath();
      g.arc(x, y, radius, -Math.PI / 2, (2 * fraction - .5) * Math.PI);
      g.strokeStyle = paint;
      g.lineWidth = width;
      g.stroke();
    };
    ring(0, 0, 10, 3, '#00151faa');
    ring(0, 0, 10, 1, '#fff');
    ring(0, 0, 1, 2, '#fff');
    if (charge) ring(0, 0, 13, 3, colour, charge);
    // Two tapered rails around an exposed plasma channel.
    const recoil = flash * (8 + 14 * power);
    const x = 119 + recoil, y = h / scale / 2 - 169 + recoil;
    if (flash) {
      g.globalAlpha = flash;
      g.strokeStyle = colour;
      g.lineWidth = 6 + 13 * power;
      g.beginPath();
      g.moveTo(x, y);
      g.lineTo(0, 0);
      g.stroke();
      g.strokeStyle = 'white';
      g.lineWidth /= 3;
      g.stroke();
      ring(0, 0, 6 + (1 - flash) * (18 + 34 * power), 3, colour);
      g.globalAlpha = 1;
    }
    g.translate(x, y);
    g.transform(1, -.14, .68, 1, 0, 0);
    const plate = (paint, ...points) => {
      g.beginPath();
      for (let i = 0; i < points.length; i += 2) g.lineTo(points[i], points[i+1]);
      g.fillStyle = paint;
      g.fill();
    };
    plate('#081017', -32, 3, 32, 3, 86, 230, -86, 230);
    plate(colour, -8, 0, 8, 0, 22, 104, -22, 104);
    plate('#efffff', -3, 0, 3, 0, 9, 104, -9, 104);
    for (let i = 0; i < 2; i++) {
      g.scale(-1, 1);
      plate('#17212b', 9, 11, 16, -12, 31, -12, 42, 0, 76, 158, 26, 111);
      plate('#637587', 16, -12, 31, -12, 51, 85, 25, 85);
      plate('#a8bbc6', 16, -12, 20, -12, 30, 85, 25, 85);
      plate('#293944', 31, -12, 42, 0, 64, 99, 51, 85);
      for (let j = 0; j < 5; j++) {
        const a = 12 + j * 13, b = 20 + j * 1.6;
        plate(j < charge * 5 ? hot : '#101923', b, a, b+14, a, b+16, a+6, b+1, a+6);
      }
    }
    plate('#394956', -72, 111, -51, 84, 51, 84, 72, 111, 95, 220, -95, 220);
    plate('#101820', -72, 111, -47, 94, 47, 94, 72, 111, 88, 220, -88, 220);
    ring(0, 146, 39, 8, '#45596b');
    ring(0, 146, 31, 3, cyan);
    ring(0, 146, 31, 6, hot, charge);
    g.shadowColor = colour;
    g.shadowBlur = 16 * scale;
    ring(0, 146, 12, 10, colour);
    if (charge || flash) ring(0, 0, 3 + 12 * charge, 6 + 14 * charge, colour);
    g.shadowBlur = 0;
  };

  let firing = false, next = 0, start = null, pending = null, power = 0, until = 0, dirty = true;
  const press = (alt) => {
    if (alt) start = performance.now();
    else {
      firing = true;
      if (start == null && pending == null) pending = 0;
    }
  };
  const energy = now => Math.min(1, Math.max(0, (now - start) / 1000));
  const release = (alt, cancel) => {
    if (!alt) firing = false;
    else if (start != null) {
      if (!cancel) pending = energy(performance.now());
      start = null;
      dirty = true;
    }
  };
  const reset = () => {
    firing = false;
    start = pending = null;
    dirty = true;
  };
  onblur = reset;
  const pause = document.createElement('button'), menu = document.createElement('dialog');
  const buttonStyle = 'background:#10242d;color:#8ff;border:1px solid;padding:12px 18px;font:bold 15px monospace';
  pause.style.cssText = buttonStyle + ';position:fixed;right:8px;top:34px';
  pause.textContent = 'Pause';
  menu.style.cssText = 'background:#081820;color:white;border:1px solid #8ff;box-shadow:0 0 0 100vmax #0009;max-width:min(42ch,80vw);font:15px/1.5 monospace';
  menu.innerHTML = `<b style="color:#8ff">96K-FPS / PAUSED</b>
    <h2 style="margin:6px 0">About</h2><strong style="color:#ffae36">${bytes} of 98,304 bytes</strong>
    <p>We count every byte in the final HTML file, up to 96 KiB. That includes the HTML, loader and compressed JavaScript, shaders and WebAssembly.</p>
    <button style="${buttonStyle}">Resume</button>`;
  document.body.append(pause, menu);
  let relock = false;
  const showMenu = () => {
    if (menu.open) return;
    reset();
    for (const key in keys) keys[key] = 0;
    for (const id in touches) delete touches[id];
    lookX = lookY = last = frames = worst = gpu = gpuFrames = 0;
    if (document.pointerLockElement) document.exitPointerLock();
    menu.showModal();
  };
  pause.onclick = showMenu;
  // Escape releases pointer lock before the page receives a key event.
  document.onpointerlockchange = () => {
    if (document.pointerLockElement == c) relock = true;
    else showMenu();
  };
  const resume = () => {
    menu.close();
    pause.blur();
    if (relock) {
      relock = false;
      c.requestPointerLock()?.catch(() => {}); // Click the view again if the browser blocks immediate relock.
    }
  };
  menu.querySelector('button').onclick = resume;
  menu.oncancel = resume;
  c.oncontextmenu = ev => ev.preventDefault();
  c.onmousedown = ev => {
    if (document.pointerLockElement == c && (ev.button == 0 || ev.button == 2)) press(ev.button == 2);
  };
  onmouseup = ev => {
    if (document.pointerLockElement == c && (ev.button == 0 || ev.button == 2)) release(ev.button == 2);
  };
  if (navigator.maxTouchPoints) {
    action.style.bottom = '144px';
    for (const alt of [false, true]) {
      const button = action.cloneNode();
      button.hidden = false;
      button.style.bottom = alt ? '82px' : '20px';
      button.style.color = alt ? hot : cyan;
      button.style.userSelect = 'none';
      button.textContent = alt ? 'Charge' : 'Fire';
      let finger = null;
      button.oncontextmenu = ev => ev.preventDefault();
      button.onpointerdown = ev => {
        if (finger != null || ev.button) return;
        ev.preventDefault();
        button.setPointerCapture(finger = ev.pointerId);
        press(alt);
      };
      button.onpointerup = button.onpointercancel = button.onlostpointercapture = ev => {
        if (finger != ev.pointerId) return;
        finger = null;
        release(alt, ev.type != 'pointerup');
      };
      document.body.append(button);
    }
  }
  let prompt = 0;
  onkeydown = (ev) => {
    if (ev.code == 'KeyP' || ev.code == 'Escape') {
      ev.preventDefault();
      if (!ev.repeat) menu.open ? resume() : showMenu();
      return;
    }
    if (menu.open) return;
    keys[ev.code] = 1;
    if (ev.code == 'KeyE' && !ev.repeat) e.interact();
  };
  onkeyup = (ev) => keys[ev.code] = 0;
  let lookX = 0, lookY = 0;
  onmousemove = (ev) => {
    if (document.pointerLockElement) lookX += ev.movementX * .0025, lookY += ev.movementY * .0025;
  };
  const touches = {};  // pointerId -> [x, y, start x, start y, is stick]
  c.onpointerdown = (ev) => {
    if (ev.pointerType == 'mouse') return document.pointerLockElement || c.requestPointerLock();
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
  // The idle frame loop reuses its buffers, so garbage collection cannot stall it:
  // queries are reused, uniforms are read from F at an offset.
  const tq = gl.getExtension('EXT_disjoint_timer_query_webgl2'), queries = [], spare = [];
  let last = 0, frames = 0, second = 0, worst = 0, gpu = 0, gpuFrames = 0;
  const ms = (x) => x.toFixed(1) + ' ms';
  const k = (a, b) => keys[a] || keys[b] ? 1 : 0;
  const loop = (now) => {
    if (!DIAGNOSTICS) requestAnimationFrame(loop);
    if (menu.open) return;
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
    const lift = F[DOOR_HEIGHT];
    if (DIAGNOSTICS) capture.camera(e, F, w / h);
    else e.frame(dt, sx, sz, lookX, lookY, w / h);
    if (pending != null || (firing && start == null && now >= next)) {
      power = pending || 0;
      pending = null;
      next = now + 160;
      until = now + 120;
      const count = e.shoot(power);
      if (count) {
        n = count;
        gl.bufferSubData(gl.ARRAY_BUFFER, 0, new Float32Array(M, e.ptr(PTR_VERTICES), n * VERTEX_STRIDE));
        gl.activeTexture(gl.TEXTURE5);
        gl.texSubImage2D(D, 0, 0, 0, 256, 512, gl.RGBA, gl.UNSIGNED_BYTE,
            new Uint8Array(M, e.ptr(PTR_CONTACT), 256 * 512 * 4));
        shadows = 1;
      }
    }
    const flash = Math.max(0, (until - now) / 120);
    if (dirty || flash || start != null || overlay.width != w || overlay.height != h) {
      drawGun(w, h, start == null ? 0 : energy(now), flash, power);
      dirty = flash || start != null;
    }
    if (lift != F[DOOR_HEIGHT]) shadows = 1;
    if (prompt != F[DOOR_ACTION]) {
      prompt = F[DOOR_ACTION];
      action.hidden = !prompt;
      action.textContent = (navigator.maxTouchPoints ? '' : '[E] ') + (prompt > 0 ? 'Open' : 'Close');
    }
    lookX = lookY = 0;

    if (tq) {
      queries.push(spare.pop() || gl.createQuery());
      gl.beginQuery(tq.TIME_ELAPSED_EXT, queries.at(-1));
    }
    if (shadows || everyFrame) {
      shadows = 0;
      gl.useProgram(Q);
      gl.uniform1f(qH, F[DOOR_HEIGHT]);
      gl.bindFramebuffer(FB, shadowBuffer);
      gl.viewport(0, 0, SM, SM);
      for (let i = 0; i < 5; i++) {
        gl.framebufferTextureLayer(FB, gl.DEPTH_ATTACHMENT, shadowTexture, 0, i);
        gl.clear(gl.DEPTH_BUFFER_BIT);
        gl.uniform3fv(uQ, F, 20 + i * 4, 3);
        gl.drawArrays(gl.TRIANGLES, 0, n);
      }
    }
    gl.useProgram(P);
    if (size != w + 'x' + h) size = w + 'x' + h, resize(w, h);
    gl.bindFramebuffer(FB, sceneBuffer);
    gl.viewport(0, 0, w, h);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    gl.uniformMatrix4fv(uV, false, F, FRAME_VIEW_START, FRAME_VIEW_LEN);
    gl.uniform4fv(uE, F, FRAME_EYE_START, FRAME_EYE_LEN);
    gl.uniform4fv(uL, F, FRAME_LIGHTS_START, FRAME_LIGHTS_LEN);
    gl.uniform4f(impact, F[HIT_X], F[HIT_Y], F[HIT_Z], flash * (1 + power * 5));
    gl.uniform1f(uH, F[DOOR_HEIGHT]);
    gl.drawArrays(gl.TRIANGLES, 0, n);
    gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, hdr ? targets[0] : null);
    gl.blitFramebuffer(0, 0, w, h, 0, 0, w, h, gl.COLOR_BUFFER_BIT, gl.NEAREST);
    if (hdr) {
      const qw = w + 3 >> 2, qh = h + 3 >> 2;
      gl.useProgram(O);
      pass(targets[1], qw, qh, 6, 6, 0, 0, 0);
      pass(targets[2], qw, qh, 7, 7, 1, 0, 1);
      pass(targets[1], qw, qh, 8, 8, 0, 1, 1);
      pass(null, w, h, 6, 7, 0, 0, 2);
    }
    if (tq) gl.endQuery(tq.TIME_ELAPSED_EXT);
  };
  if (DIAGNOSTICS) capture.ready(loop, gl, () => !!hdr);
  else requestAnimationFrame(loop);
});
