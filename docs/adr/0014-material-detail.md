# ADR-0014: Reuse the detail tile at half frequency

**Status** Accepted for 0.3.17-alpha (issue #35).

## Decision

Sample the 256² detail tile again at four repeats per 2 m (two on cargo).
Offset the sample and swap the coordinates to keep the two sets of scratches
from lining up. Swap the slopes back, then mix them into the fine slopes at
0.65 strength on painted metal and 0.35 on deck plates. Stretch along the
pipe axis by four and scale that slope by 0.25 to match. Using the original
UVs avoids discontinuities at shuffled or mirrored panel boundaries.

This adds one trilinear lookup per fragment. Both layers are cleared for lamps
and strips. Only the fine layer affects albedo and gloss, so changing the new
strength leaves those channels alone. The generated Wasm is byte-identical.

## Comparison

The control was main at 8fef4b5, including the filtering changes since
0.3.13-alpha. All four builds used identical recipes, 8× AF on the arrays,
trilinear detail without AF, no bias and HDR. The 1024² control doubled only
the two base arrays and used eleven mip levels. The dedicated prototype
added a second 256² RGBA8 tile at the same frequency and strength as reuse,
with parallel machining lines and 180 clusters of fourteen 2×2 pits.

| Build | Packed HTML (bytes) | Arrays + detail with mips (MiB) | Wasm memory (MiB) | Generation (ms) |
|---|---:|---:|---:|---:|
| Fine only | 14,382 | 21.67 | 29.06 | 1,433 |
| Reuse | 14,470 | 21.67 | 29.06 | 1,433 |
| Dedicated | 14,648 | 22.00 | 29.31 | 1,481 |
| 1024² fine only | 14,374 | 85.67 | 110.06 | 4,292 |

Generation is the median CPU time of three production Wasm init calls after
one warm-up in Node 24 on the cloud VM. Reuse shares the control binary.
Texture totals exclude unchanged contact, probe, shadow and render targets.

[Fixed cameras](../material-diagnostics.md) at 1280 × 720, t = 0, eye height
1.65 m. The numbers are the percentage of full-frame pixels differing from
fine only by more than two levels in any 8-bit RGB channel.

| View (x, z) | Reuse | Dedicated | 1024² |
|---|---:|---:|---:|
| Wall (5.5, 2), +X | 2.58 | 3.34 | 4.73 |
| Cargo (−3.4, 7.72), −Z | 0.55 | 0.74 | 1.36 |
| Spawn (0, 10), −Z | 0.02 | 0.03 | 0.77 |
| Spawn looking down 0.47 rad | 0.10 | 0.15 | 1.80 |

Reuse gives the wall larger scores visible alongside the grain and breaks
up the grazing highlight on the pipe beside cargo. The effect is subtle
on the deck and nearly gone across the corridor. The dedicated pits were
more conspicuous up close but added little at spawn. Higher resolution
sharpened chips and stud edges while leaving flat paint comparatively bare.
Reuse was the cheapest way to add scores without increasing memory or
generation time.

## Motion and limits

Using the [filtering test](0013-texture-filtering.md) crops over 11 frames,
the share of pixels with absolute second luma difference above 0.1 changed
from 7.296% to 7.296% on a 2 cm/frame deck walk, 0.753% to 0.753% on a
0.002 rad/frame deck pan and 0.595% to 0.592% on the wall pan. Mean second
difference rose by 0.2%, 1.0% and 2.1% respectively. No obvious new seam
flashes, moiré or repeating bands appeared in the short paths.

Chromium 156 used SwiftShader. Median synchronized deck frames (seven
after two warm-ups) were 3,059 ms for fine only and 2,461 ms for reuse
under varying CPU contention. These timings cannot establish a speedup
or predict GPU cost. Desktop GPU and real Android timings remain unmeasured.
