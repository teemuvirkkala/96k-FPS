# ADR-0005: Metallic-roughness shading and texture channels

**Status:** Accepted, 2026-12-17. The fill light is superseded by
[ADR-0008](0008-baked-bounce-light.md).

## Context

Phase 0 used Blinn-Phong highlights, point lights that shone in every direction and Reinhard
tone mapping. Metal and stone reflected light the same way, and the light panels lit the
ceiling they hang from. Later lighting (shadow maps, baked bounce light) and detailed
models need a shading model that matches real materials.

## Decision

- **Shading model:** metallic-roughness PBR in `src/shaders/room.frag`. GGX distribution,
  Schlick Fresnel, Hammon's approximation of height-correlated Smith visibility. Gloss
  0..1 maps to perceptual roughness 1..0.08 (alpha = roughness squared). Material programs
  give roughness, not gloss: `G(r)` in `src/lib.rs` is the inverse of the shader's decoding.
- **Texture channels:**
  - Albedo array: sRGB colour + gloss (unchanged).
  - Normal array: normal x, y + metalness + emission. The shader rebuilds z as
    `sqrt(1 - x² - y²)`, which frees the blue channel. Material programs set metalness with the
    `METAL` opcode; it defaults to 0.
- **Light units:** light colours sent to the shader include the factor pi, so a Lambert
  surface reflects `albedo × colour × cos` and the GGX term is multiplied by pi.
- **Light shape:** each light sits at its panel and emits downwards with a cosine falloff.
  The highlight widens with the panel's apparent size (alpha + 0.3 / distance).
- **Specular anti-aliasing:** roughness grows with the screen-space change of the normal
  (after Kaplanyan), so normal-mapped gloss does not sparkle on phones.
- **Fill light and tone mapping:** a fill light, brighter from below, stands in for bounce
  light. Diffuse fill uses the normal; specular fill uses the reflection vector and Karis's
  fit of the split-sum BRDF. Exposure 1.8, then Narkowicz's fit of ACES.

## Consequences

- Shadows are separate work: PBR does not decide whether light reaches a point. The plan is
  in [the concept](../spec/concept.md#lighting).
- Metal needs a bright albedo (it is the specular colour), so metal colours in material
  programs are lighter than in Phase 0.
- About 300 more compressed bytes of shader. The fragment shader does a little more work
  per light; it is still one pass with four lights.
- The fill light is a placeholder, to be replaced by baked bounce light.
