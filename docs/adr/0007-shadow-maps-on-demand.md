# ADR-0007: Draw shadow maps only when the scene changes

**Status:** Accepted, 2026-12-17. Supersedes the "drawn every frame" part of
[ADR-0006](0006-shadow-maps.md); the rest of ADR-0006 stands.

## Context

After PBR and shadows the frame rate fluctuated. Frame times measured in headless Chromium
(SwiftShader, a CPU renderer, 960 x 540) showed where the time went:

| Variant | Median frame |
|---|---:|
| 0.2.0-alpha: shadow maps every frame, 16 shadow samples per pixel | 148 ms |
| Shadow lookups skipped where no light arrives | 119 ms |
| … and shadow maps drawn once | 110 ms |
| No shadows at all | 81 ms |

The main cost was reading the shadow maps: every pixel did 16 lookups, including the ceiling
and faces turned away from a light, where the result was multiplied by zero. A CPU renderer
does not weigh the costs as a phone's GPU does: there, each depth pass also writes a 4 MB
layer to memory. Nothing in the room moves yet, so redrawing the maps every frame does no
useful work.

wasm SIMD (`-msimd128`) was tried as well. At `-Oz` clang emits no SIMD instructions. At
`-O3` it vectorises the generators, but generation got slower (141 ms against 117 ms
without SIMD, in Node) and the module grew by 1.2 KB. The wasm's work per frame is about
0.1 µs, so it cannot change the frame rate.

## Decision

- **Shadow maps are drawn on the first frame and then only when asked:** `game.js` sets
  `shadows` to draw them again. Since 0.4.0-alpha the lift door sets it whenever its height changes.
  Both vertex shaders apply the same offset to the door vertices.
- **`#shadows` at the end of the address redraws them every frame**, to measure that cost on
  real devices.
- **`room.frag` skips a light where no light arrives** (`continue` when the falloff times
  N·L is zero), so the ceiling and faces turned away do no shadow lookups and no highlight.
  The image is unchanged (every pixel within 1 of 255).
- **The HUD shows fps, the average and worst frame time, and the GPU time per frame** where
  `EXT_disjoint_timer_query_webgl2` is available (most desktop browsers, some phones).
- **No wasm SIMD** for now.

## Consequences

- Once objects move, redrawing all four maps every frame costs the depth passes again. The
  plan stays: keep the static depth in one texture and redraw only the moving objects over a
  copy of it, for the lights near them.
- The shader's branch makes the cost depend on how much of the screen is lit; looking at the
  ceiling is cheapest.
- To measure on a phone, compare the HUD with and without `#shadows`.
