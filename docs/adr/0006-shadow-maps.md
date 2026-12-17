# ADR-0006: Real-time shadow maps for downward lights

**Status:** Accepted, 2026-12-17. Drawing the maps every frame is superseded by
[ADR-0007](0007-shadow-maps-on-demand.md).

## Context

PBR ([ADR-0005](0005-metallic-roughness-shading.md)) decides how a surface reflects light,
not whether light reaches it. The game will have moving objects and detailed models, so
shadows must work for any triangles and any motion. Shadows baked into a lightmap would not
follow moving objects. Tracing rays against boxes in the shader only scales to a few boxes.

## Decision

- **Shadow maps, drawn every frame.** One depth layer per light in a `DEPTH_COMPONENT24`
  texture array (1024 x 1024 x 4), sampled through one `sampler2DArrayShadow` with hardware
  comparison.
- **Downward projection, no matrices.** Every light looks straight down from its position,
  152 degrees wide (tan 76° = 4), near plane 0.1 m, far plane at infinity. `shadow.vert` and
  `room.frag` both compute it from the light position. Points outside the map are lit; they
  are near the panel's plane, where its cosine falloff leaves little light anyway.
- **Back faces as occluders, no depth bias.** The projection mirrors the image, so the
  default back-face culling drops the faces turned towards the light and keeps those turned
  away. A lit surface is therefore never compared with itself, which removes shadow acne
  without a bias. Occluders must be closed meshes.
- **Soft edges:** four bilinear comparisons 3 texels apart (16 depth samples per light),
  about 10 cm wide on the floor. The width does not grow with the distance to the occluder.
- **Fill light is not shadowed.** It stands in for bounce light.

## Consequences

- Four extra depth passes per frame. Each one draws the whole scene at 1024 x 1024 with no
  colour output. The main pass does 16 shadow samples per light per pixel. To measure on
  real phones; if too slow, use 512 x 512 maps or two taps.
- Moving objects will cast and receive shadows without further work.
- Lights that do not face down (wall lamps, a torch) need a real view matrix or a cube map.
- Still to do: cache the static depth once objects move, and limit shadows to the lights
  near the player once levels have more than four.
- Soft shadows whose penumbra grows with the distance to the occluder (PCSS) would need a
  second, non-comparing sampler on the same depth.
