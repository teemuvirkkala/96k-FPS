export function createInput(c, e, bytes, cyan, hot, resetStats = () => {}) {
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
  // A blur can swallow both key releases and pointer cancellation.
  const fingers = {};
  const reset = () => {
    for (const key in keys) keys[key] = 0;
    for (const id in touches) delete touches[id];
    lookX = lookY = 0;
    fingers[false] = fingers[true] = null;
    next = power = until = 0;
    firing = false;
    start = pending = null;
    dirty = true;
  };
  window.onblur = reset;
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
    resetStats();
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
  window.onmouseup = ev => {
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
      button.oncontextmenu = ev => ev.preventDefault();
      button.onpointerdown = ev => {
        if (fingers[alt] != null || ev.button) return;
        ev.preventDefault();
        button.setPointerCapture(fingers[alt] = ev.pointerId);
        press(alt);
      };
      button.onpointerup = button.onpointercancel = button.onlostpointercapture = ev => {
        if (fingers[alt] != ev.pointerId) return;
        fingers[alt] = null;
        release(alt, ev.type != 'pointerup');
      };
      document.body.append(button);
    }
  }
  let prompt = 0;
  window.onkeydown = (ev) => {
    if (ev.code == 'KeyP' || ev.code == 'Escape') {
      ev.preventDefault();
      if (!ev.repeat) menu.open ? resume() : showMenu();
      return;
    }
    if (menu.open) return;
    keys[ev.code] = 1;
    if (ev.code == 'KeyE' && !ev.repeat) e.interact();
  };
  window.onkeyup = (ev) => keys[ev.code] = 0;
  // Pointer and touch movement accumulates until the next game frame.
  let lookX = 0, lookY = 0;
  window.onmousemove = (ev) => {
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


  return {
    keys, touches, action, menu,
    get paused() { return menu.open; },
    get lookX() { return lookX; },
    get lookY() { return lookY; },
    get firing() { return firing; }, set firing(value) { firing = value; },
    get start() { return start; }, set start(value) { start = value; },
    get pending() { return pending; }, set pending(value) { pending = value; },
    get next() { return next; }, set next(value) { next = value; },
    get power() { return power; }, set power(value) { power = value; },
    get until() { return until; }, set until(value) { until = value; },
    get dirty() { return dirty; }, set dirty(value) { dirty = value; },
    energy, consumeLook() { lookX = lookY = 0; },
    setDoorPrompt(value) {
      if (prompt == value) return;
      prompt = value;
      action.hidden = !prompt;
      action.textContent = (navigator.maxTouchPoints ? '' : '[E] ') + (prompt > 0 ? 'Open' : 'Close');
    },
  };
}
