# ADR-0008: Bounce light baked into an irradiance volume

**Status:** Accepted, 2026-12-17. Replaces the fill light of
[ADR-0005](0005-metallic-roughness-shading.md); the rest of ADR-0005 stands.

## Context

The room became a vaulted sci-fi corridor. Its lights hang below the vault and shine
downwards, so the vault gets no direct light: with the old fill light (a fixed colour,
brighter from below) it was either flat or black. Real interiors are lit above the lamps by
light bouncing off the floor and walls, and light strips colour the surfaces near them. The
lighting plan in the [concept](../spec/concept.md#lighting) already called for bounce light baked
at load, lighting moving objects too.

## Decision

- **An irradiance volume:** a grid of 9 x 6 x 13 probes (1.5, 1.18 and 2 m apart) over the
  corridor. Each probe stores, per colour channel, linear spherical harmonics: a constant and
  a gradient, so the cosine-weighted light from direction n is a + b·n. It is uploaded as an
  RGBA16F 3D texture, red, green and blue side by side along x.
- **Baked in wasm at load** (`gather()` in `src/lib.rs`), deterministic like the rest of the
  generation ([ADR-0004](0004-deterministic-generation.md)). Each probe casts 128 rays
  (a Fibonacci sphere). The corridor's cross-section is convex, so a ray's hit is the nearest
  of its planes: no triangles, no acceleration structure. A wall sends back its material's
  mean colour (measured from the generated texture) times the direct light there, computed
  as `room.frag` does, plus its mean emission. Three passes: direct light, then two bounces.
- **In `room.frag`:** three trilinear lookups per pixel, evaluated for the normal (diffuse)
  and the reflection vector (the specular fill, with the existing split-sum fit).
- **Coloured per fixture** (since 0.3.7-alpha): the direct light at a hit is summed per
  colour channel from each fixture's steady power and palette colour, as `room.frag` lights
  it; flicker is left out of the bake. Panels are not in the bake's shell, so their glow is
  never tinted twice. Checked by baking all four fixtures in neutral white (1, 0.9, 0.76)
  and then the fixture at (3, 4.38, 4) in amber: the probe beside it on the wall went from a
  blue to red ratio of 1.27 to 0.76, the one on the far wall near the opposite fixture from
  1.31 to 1.30.
- **Probes stay 0.5 m inside the walls,** and the gradient is shortened where a + b·n would go
  negative. Closer to a wall, a nearby light strip dominates a probe and tints the wall.

## Alternatives

- **Ambient cubes** (six colours per probe) were tried first. They need six lookups per pixel;
  the CPU renderer's frame took 361 ms against 267 ms with spherical harmonics.
- **Per-vertex lighting:** the corridor is made of long quads, so it would need tessellation.
- **A lightmap:** needs a UV unwrap and more memory, and does not light moving objects.
- **Baking on the GPU** (render cube maps from each probe): fast, but the result would differ
  between GPUs, and reading it back costs JS.

## Consequences

- Objects (ribs, pipes, cargo) are not in the bake: they neither block nor reflect bounce
  light. Their shadows on the bounce light (ambient occlusion) are a separate step.
- Generation takes about 110 ms longer (316 against 205 ms in Node on a laptop-class CPU).
- The volume covers this corridor's bounds. Larger levels need a grid per area or a sparse
  grid.
- In the CPU renderer (headless Chromium, 1280 x 720) a frame takes 258 ms against 178 ms in
  0.2.3-alpha: about 40 ms from the probe lookups and 40 ms from the larger lit scene. To check
  on a real phone with the HUD.
