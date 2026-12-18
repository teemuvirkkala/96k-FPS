# ADR-0010: Contact darkening from a baked top-down map

**Status:** Accepted, 2026-12-18.

## Context

Objects are not in the bounce-light bake ([ADR-0008](0008-baked-bounce-light.md)), so crates,
buttresses and the corridor's walls meet the deck with no darkening at the join: they look
pasted on. Full ambient occlusion (screen-space or baked per surface) costs frame time on
phones or a UV unwrap. The objects that touch the deck are boxes and the corridor's walls,
all on a 5 cm grid, and contact darkening only needs a short band around each join.

## Decision

- **Feet.** `box()` records the footprint of each box flagged `REST` (it stands on the
  surface below it): crates, buttresses and doors. The ribs add their own footprints on the
  buttresses. The bases of the kick plates and end walls are computed from the corridor's size.
- **A top-down contact map, baked in wasm at load:** 256 x 512 RGBA8 texels of 5 cm over
  x -6.4..6.4 m and z -12.8..12.8 m. Texel edges fall on the footprints' edges.
  - r: signed distance to the nearest foot on the floor or wall base, negative inside.
  - g: the same for feet standing on a box (the stacked crate, the ribs). A box's own top is
    inside its foot, so it is not darkened.
  - b: the height of the surface there (the top of the highest foot, in cm).
  Distances are stored from -0.32 to 0.32 m. The minimum of signed distances is the union's,
  and it interpolates through 0 exactly at an edge, so linear filtering adds no halo.
- **In `room.frag`,** one lookup 5 cm out along the vertex normal. Faces turned up read r at
  the floor and g above it; other faces use their height above the surface they stand on
  (`P.y` minus b). The bounce light, diffuse and specular, is scaled from 0.3 at the contact
  to 1 at 20 cm (smoothstep), before the direct lights: emission and shadows are unchanged.
  Inside a foot (a negative distance) nothing is darkened.

## Alternatives

- **A float per vertex:** about 15 KiB more vertex data, and the deck is one quad 24 m long,
  so it would need splitting into many quads around each crate to hold a 20 cm gradient.
- **Analytic boxes in the shader:** a loop over every box for every pixel, and a second copy
  of the layout in GLSL.
- **Screen-space ambient occlusion:** a depth pre-pass and many samples per pixel: too slow
  for phones, and it shimmers.
- **The issue's starting values** (0.62 over 16 cm) changed a pixel by at most 12 of 255:
  direct light dominates near the crates. 0.3 over 20 cm reads as contact without a dark ring.

## Consequences

- No new vertices. The map takes 512 KiB of wasm memory and 512 KiB on the GPU (no mipmaps).
  Baking it is lost in the noise of generation time.
- In the CPU renderer a frame takes about 5% longer on desktop (361 ms against 344 ms at
  1280 x 720) and 2% at the Pixel 7 viewport (925 ms against 908 ms). To check on a real phone.
- It only knows box footprints and walls standing on horizontal surfaces. Pipes, brackets
  and fixtures cast nothing, and objects still do not occlude the probes themselves. A
  moving object would need its feet redrawn into the map, or analytic contact of its own.
- Larger levels need a map per area, like the probe grid.
