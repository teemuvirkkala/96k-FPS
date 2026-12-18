// Installed by Playwright in each fresh page. All reads of the drawing
// buffer happen synchronously in the same task as the draw.
export function install({mode, side, scale, exportMaps}) {
  const anisotropy = [];
  let changes = 0;
  let pose, maps, lights;
  function check(condition, message) {
    if (!condition) throw Error(message);
  }
  function canvas(w, h) {
    const c = document.createElement('canvas');
    c.width = w;
    c.height = h;
    return c.getContext('2d', {willReadFrequently: true});
  }
  function png(ctx) {
    return ctx.canvas.toDataURL().split(',')[1];
  }
  window.capture = {
    prepare(e) {
      check(e.texture_size() == side, 'Wrong generator build');
      if (exportMaps) {
        const bytes = 8 * side * side * 4;
        const copy = (i, length) => new Uint8Array(e.memory.buffer, e.ptr(i), length).slice();
        maps = [copy(0, bytes), copy(1, bytes), new Float32Array(copy(7, bytes).buffer), copy(5, 256 ** 2 * 4)];
      }
      return side;
    },
    map({layer, channel}) {
      const [a, b, height, detail] = maps;
      const n = channel == 'detail' ? 256 : side;
      const ctx = canvas(n, n), image = ctx.createImageData(n, n), out = image.data;
      const first = layer * n * n;
      if (channel == 'height-f32')
        return new Uint8Array(height.buffer, first * 4, n * n * 4).toBase64();
      for (let i = 0; i < n * n; i++) {
        const p = i * 4, j = (first + i) * 4;
        const source = channel == 'detail' ? detail : channel == 'albedo' ? a : b;
        out[p] = source[j];
        out[p + 1] = source[j + 1];
        out[p + 2] = source[j + 2];
        out[p + 3] = 255;
        if (channel == 'normal') {
          const x = b[j] / 127.5 - 1, y = b[j + 1] / 127.5 - 1;
          out[p + 2] = 127.5 * (1 + Math.sqrt(Math.max(0, 1 - x * x - y * y)));
        } else if (channel != 'albedo' && channel != 'detail') {
          const v = channel == 'gloss' ? a[j + 3] :
              channel == 'roughness' ? 255 - .92 * a[j + 3] :
              channel == 'metalness' ? b[j + 2] :
              channel == 'emission' ? b[j + 3] : 170 * height[first + i];
          out[p] = out[p + 1] = out[p + 2] = v;
        }
      }
      ctx.putImageData(image, 0, 0);
      return png(ctx);
    },
    shader(s) {
      function change(from, to) {
        check(s.includes(from), 'Missing shader hook ' + from);
        changes++;
        s = s.replaceAll(from, to);
      }
      if (s.includes('uniform sampler2DArray A')) {
        if (mode == 'unlit') change('o=vec4(c,1);', 'o=vec4(a.rgb,1);');
        if (mode == 'roughness') change('o=vec4(c,1);', 'o=vec4(vec3(1.-a.a*.92),1);');
        if (mode == 'no-detail') change('if(M==4.||M==7.)micro=vec3(0);', 'micro=vec3(0);');
        if (mode == 'bias') {
          for (const t of ['A', 'B']) change('texture(' + t + ',Q)', 'texture(' + t + ',Q,-.5)');
          change('t1*w,t2*w', 't1*w*exp2(-.5),t2*w*exp2(-.5)');
        }
      }
      if (s.includes('uniform sampler2D T,B')) {
        if (mode == 'no-bloom') change('.08*texture(B,U)', '0.*texture(B,U)');
        if (mode == 'unlit') change('o=vec4(c,1);',
            'o=vec4(pow(texelFetch(T,p,0).rgb,vec3(1./2.2)),1);');
        if (mode == 'roughness') change('o=vec4(c,1);', 'o=vec4(texelFetch(T,p,0).rgb,1);');
      }
      return s;
    },
    filter(gl, af, target) {
      check(af && gl.getParameter(af.MAX_TEXTURE_MAX_ANISOTROPY_EXT) >= 16, '16x AF required');
      const levelZero = mode == 'nearest' || mode == 'linear';
      const detail = target == gl.TEXTURE_2D;
      if (levelZero) {
        const filter = mode == 'nearest' ? gl.NEAREST : gl.LINEAR;
        gl.texParameteri(target, gl.TEXTURE_MIN_FILTER, filter);
        gl.texParameteri(target, gl.TEXTURE_MAG_FILTER, filter);
        gl.texParameteri(target, gl.TEXTURE_MAX_LEVEL, 0);
      } else if (mode == 'af16' && detail) {
        gl.texParameteri(target, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
      }
      const value = levelZero ? 1 : mode == 'af16' ? 16 : detail ? 1 : 8;
      gl.texParameterf(target, af.TEXTURE_MAX_ANISOTROPY_EXT, value);
      const actual = gl.getTexParameter(target, af.TEXTURE_MAX_ANISOTROPY_EXT);
      check(actual == value, 'AF mismatch');
      anisotropy.push(actual);
    },
    camera(e, F, aspect) {
      e.frame(0, ...pose, aspect);
      check(F[16] == Math.fround(pose[0]) && F[17] == Math.fround(1.65) &&
          F[18] == Math.fround(pose[1]) && F[19] == 0, 'Camera mismatch');
      lights = Array.from(F.slice(20));
    },
    ready(loop, gl, hdr) {
      const expected = {unlit: 2, roughness: 2, 'no-detail': 1, bias: 3, 'no-bloom': 1};
      check(changes == (expected[mode] ?? 0), 'Missing shader variant for ' + mode);
      const info = gl.getExtension('WEBGL_debug_renderer_info');
      const renderer = gl.getParameter(info ? info.UNMASKED_RENDERER_WEBGL : gl.RENDERER);
      this.draw = ({view, crop}) => {
        pose = view;
        loop(0);
        const w = 1280, h = 720;
        check(hdr(), 'RGBA16F HDR required');
        check(gl.drawingBufferWidth == w * scale && gl.drawingBufferHeight == h * scale, 'Resolution mismatch');
        const full = canvas(w, h);
        full.drawImage(gl.canvas, 0, 0, w, h);
        const images = {full: png(full)};
        if (scale == 2) images.original = gl.canvas.toDataURL().split(',')[1];
        const [x, y, cw, ch] = crop;
        const pixels = full.getImageData(x, y, cw, ch).data;
        check(pixels.some((v, i) => v != pixels[i % 4]), 'Blank crop');
        for (const zoom of [1, 3]) {
          const ctx = canvas(cw * zoom, ch * zoom);
          ctx.imageSmoothingEnabled = false;
          ctx.drawImage(full.canvas, x, y, cw, ch, 0, 0, cw * zoom, ch * zoom);
          images['crop-' + zoom] = png(ctx);
        }
        const error = gl.getError();
        check(!error && !gl.isContextLost(), 'WebGL error ' + error);
        return {images, renderer, anisotropy, hdr: hdr(), lights, resolution: [gl.drawingBufferWidth, gl.drawingBufferHeight]};
      };
    },
  };
}
