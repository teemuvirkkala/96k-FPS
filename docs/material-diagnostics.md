# Fixed-camera material comparisons

Use the normal build dependencies (Node 22+, npm, rustup and the pinned Rust target)
in a Git checkout. Install Playwright locally with `npm install --no-save playwright`
and its browser with `npx playwright install chromium`. Use a recent Chromium with
WebGL2, 16× anisotropic filtering (AF), float colour targets and
`Uint8Array.toBase64`. Headless Chromium may use software rendering.

Run **`npm run diagnostics`** from the repository root. This builds its own pages in
`dist/diagnostics/`, serves them on loopback and writes `dist/shots/materials/`.
It leaves the production page and the desktop and Pixel 7 walks (`npm run shot`)
alone. A full pass can take several minutes on a software renderer.

The build injects a compile-time `DIAGNOSTICS` flag into the shared renderer. The
diagnostic build keeps the capture hooks and lets `capture.draw` request fixed-camera
frames; the production build removes those hooks and schedules its animation loop itself.

## Reading the results

Use only a completed run with a fresh `manifest.json`. It records the Git revision
and dirty flag, Chromium version, renderer, lights, views, crop rectangles, render
resolution, map size, HDR status, AF read back from WebGL (albedo, normals, detail)
and SHA-256 of each full comparison PNG. Use a clean checkout to identify the
exact sources. The command checks dimensions, nonblank crops, distinct views,
identical light uniforms, GL errors and the HDR and AF paths. A fresh page repeats
the baseline and must produce byte-identical PNGs. Each experiment must change
at least one view. Compare results on the same renderer and browser version.

Each folder has corridor, floor, cargo and wall canvas PNGs at 1280 × 720, with
no overlays. The diagnostic camera bypasses collision, sets the eye to 1.65 m
and freezes time at zero. Positive pitch looks up. Each view has a 616 × 330 crop
and a 3× nearest-neighbour enlargement. Coordinates in the manifest start at the
top left. The wall crop starts at (332, 182). Compare the cargo face in particular
between baseline and unlit to see what the shadows hide.

| Folder | Change from baseline |
|---|---|
| baseline, repeat | 512² generator, 8× AF on the two arrays, trilinear detail without AF, RGBA16F and bloom |
| unlit | Sampled albedo with panel tint and detail, gamma encoded for viewing without lighting, haze, bloom, exposure or tone mapping |
| roughness | Perceptual roughness `1 - 0.92 * gloss` from the sampled gloss and detail, before specular anti-aliasing, shown linearly without lighting or tone mapping |
| fine-only | Keep fine detail while disabling the intermediate slopes (0.3.16-alpha shading) |
| no-detail | Zero both detail layers, including height |
| linear, nearest | Base arrays and detail locked to mip zero, AF off, matching minification and magnification filters |
| af16 | 16× AF on both arrays and detail |
| bias | −0.5 mip bias on both arrays, including seam gradients scaled by 2⁻⁰·⁵ |
| no-bloom | Zero bloom weight in the HDR composite |
| 2x | 2560 × 1440 originals retained, Canvas 2D smoothed reduction to 1280 × 720 before cropping |
| large | Separate 1024² generator build with eleven mip levels and unchanged recipe scale |
| large-fine-only | Same 1024² build with only fine detail. Compare with fine-only to isolate base resolution, and baseline to compare the two approaches in [ADR-0014](adr/0014-material-detail.md). |

## Texture filtering and mip bias

**`npm run filtering`** writes `dist/shots/filtering/`: for each setting in
`tools/filtering.mjs` (0.3.15 nearest-texel detail as `baseline`, trilinear detail as shipped,
detail AF 4× and 8×, 16× on all, bias −0.25 and −0.5), the deck view from (0, 10) at pitch
−0.47 and the wall control at (5.5, 2) facing +X, the share of pixels changed against
`baseline`, and the temporal instability of a 2 cm-a-frame walk and 0.002 rad-a-frame pans:
the mean second difference of luma between frames, the share of pixels above 0.1 (flashes) and
a map of each pixel's largest second difference (`*-peak.png`, white at 0.25). It also times
the deck view after warm-up, and loads the production page with and without
`EXT_texture_filter_anisotropic`, failing on page or GL errors. `report.json` holds the
results, the renderer and the extension limit. Software frame times only compare settings on
one machine. Results and the decision are in [ADR-0013](adr/0013-texture-filtering.md).

## Source maps

`maps-512/` and `maps-1024/` contain snapshots taken after generation and before
texture upload. Rows follow wasm memory order. Layers 0–7 are deck, wall, riveted
metal, pipe, panel light, cargo, hazard and light strip. Each PNG uses opaque
8-bit channels. Divide bytes by 255 for normalized values.

- Albedo keeps the original sRGB bytes. Gloss is the linear alpha of array 0.
  Roughness is `1 - 0.92 * gloss`, before detail and specular anti-aliasing.
- Normal RGB encodes signed XYZ as `0.5 + 0.5 * n`. XY comes from array 1,
  Z is `sqrt(max(0, 1 - x*x - y*y))`. Metalness and emission are its B and A.
- Height is the register read by NORMAL before reuse. The raw `.f32` file is
  row-major little-endian float32 in recipe units. The preview maps 0–1.5 to
  0–255 with clipping. The generator multiplies central differences by
  `-(opcode strength / 8) * side / 256` before normalizing with Z = 1.
- The shared 256² detail PNG preserves RGB from pointer 5. Subtract 0.5 from
  normalized RG for slopes and from B for the height variation used in shading.
