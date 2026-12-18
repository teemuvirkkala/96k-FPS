# ADR-0013: Trilinear detail, 8x AF on the arrays, no mip bias

**Status:** Accepted, 2026-12-18. Real-hardware checks are still open (see Consequences).

## Context

Both material arrays had trilinear filtering and an unclamped request for 8x anisotropic
filtering (AF). The 256² detail map, repeated every 25 cm on the deck and walls, kept WebGL's
default `NEAREST_MIPMAP_LINEAR`: nearest texel within a mip level. An earlier test changed
16x AF, trilinear detail and −0.5 bias together; the oblique deck changed slightly and a close
wall did not. Issue #34 asked for each setting alone, on one fixed material build.

## Measurements

`npm run filtering` (`tools/filtering.mjs`) renders 1280 × 720 frames with the 0.3.15-alpha
materials in headless Chromium 158 on SwiftShader (software Vulkan; extension limit 16x). Views:
the deck from (0, 1.65, 10), yaw 0, pitch −0.47, and the control wall from (5.5, 1.65, 2)
facing +X, at t = 0. Motion: 31 frames walking 2 cm a frame down the deck, and panning 0.002 rad
a frame on the deck and on the wall. Instability is the mean absolute second difference of luma
between frames; flashes are pixels where it exceeds 0.1. Relative to 0.3.15-alpha:

| Setting | Deck still: pixels changed | Deck pan instability | Deck pan flashes | Wall pan instability | Wall pan flashes |
|---|---:|---:|---:|---:|---:|
| Trilinear detail | 0.30% | −4.7% | −0.5% | −20% | −43% |
| + detail AF 4x | 0.36% | −1.2% | −0.1% | −20% | −42% |
| + detail AF 8x | 0.36% | −1.2% | −0.1% | −20% | −42% |
| 16x on all three | 0.37% | −1.2% | +1.3% | −20% | −42% |
| Trilinear, bias −0.25 | 1.2% | −0.2% | +18% | −20% | −43% |
| Trilinear, bias −0.5 | 2.9% | +3.4% | +34% | −20% | −43% |

On the walk, instability changes by about 1% or less, except with bias −0.5 (+2.2%). The wall
still is identical in all of them: 0.5 m away the detail map is magnified. Two runs gave the
same image metrics. Median software frame times on the deck, after five warm-up frames, were
287–301 ms for 0.3.15-alpha, 312–322 ms with trilinear detail, 319–334 ms with detail AF or
16x, and 338–369 ms with bias. A CPU renderer says little about the cost on a GPU.

## Decision

- **Trilinear detail:** `LINEAR_MIPMAP_LINEAR` on the detail map. It gives the largest gain,
  mostly on walls seen at a slant, and makes nothing worse.
- **No AF on the detail map:** it gave nothing over trilinear and slightly undid the deck gain.
- **8x AF on the arrays, clamped** to `MAX_TEXTURE_MAX_ANISOTROPY_EXT`. 16x did not help.
  Without the extension the arrays stay trilinear.
- **No mip bias:** negative bias sharpens the deck a little but adds flashes in proportion.

## Consequences

- 28 bytes. Trilinear filtering of the detail map reads up to eight texels instead of two;
  on SwiftShader the frame took about 8% longer.
- Not tested on real hardware: frame time on a desktop GPU and on Android at matched
  resolution, and shimmer judged by eye while walking. Revisit the decision if a GPU shows a
  measurable cost or a difference that SwiftShader does not.
