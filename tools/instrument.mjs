// Adapt only the development copy, before esbuild. Fail loudly if the
// renderer changes so an experiment can't silently turn into baseline.
export function instrument(game) {
  function replace(from, to) {
    if (game.split(from).length != 2) throw Error('Expected one renderer hook: ' + from);
    game = game.replace(from, to);
  }
  replace('const n = e.init();', 'const n = e.init(), side = capture.prepare(e);');
  replace('gl.shaderSource(o, s)', 'gl.shaderSource(o, capture.shader(s))');
  replace('T, 10, i ?', 'T, Math.log2(side) + 1, i ?');
  replace('gl.SRGB8_ALPHA8, 512, 512', 'gl.SRGB8_ALPHA8, side, side');
  replace('0, 0, 0, 0, 512, 512', '0, 0, 0, 0, side, side');
  replace('10 * 512 * 512', '10 * side * side');
  replace('if (af) gl.texParameterf(T, af.TEXTURE_MAX_ANISOTROPY_EXT, aniso);', 'capture.filter(gl, af, T);');
  replace('gl.generateMipmap(D);', 'gl.generateMipmap(D); capture.filter(gl, af, D);');
  replace('e.frame(dt, sx, sz, lookX, lookY, w / h);', 'capture.camera(e, F, w / h);');
  replace('    requestAnimationFrame(loop);', '');
  replace('\n  requestAnimationFrame(loop);', '\n  capture.ready(loop, gl, () => !!hdr);');
  return game;
}
