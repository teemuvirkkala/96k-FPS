# ADR-0009: Shuffle wall and deck panels in the shader

**Status:** Accepted, 2026-12-18.

## Context

Each material is one tileable 2 m texture. On the long walls and the deck the repeat is easy
to see: the same vents, stains and tints come back every 2 m along the corridor. Noisier
textures do not help, because a noisy tile still repeats. A bigger texture costs memory and
generation time and only moves the repeat further away. The panels themselves must stay on a
regular 1 m grid with aligned seams, and vents are in the normal map, so colour and normal
must move together.

## Decision

- **Shuffle whole panels.** In `room.frag`, for the deck and wall panels (layers 0 and 1), each
  1 m panel of the surface shows one of the four panels of its 2 m tile, mirrored in u, v,
  both or neither: 16 variants. A hash of the panel's cell picks the variant. Both walls, the
  vault and the end walls share texture coordinates, so the hash also uses the side of the
  corridor and the sign of the normal's y and z. Colour and normal are read from the same
  coordinate, and a mirrored axis flips that component of the normal.
- **Per-panel tone and a broad wave.** The hash also scales each panel's colour by 0.93 to 1.07,
  and two crossed sine waves in world space vary it by up to 8% over several metres.
- **Grime in the generator.** Broad (4 cells per tile) and fine (32 cells) tileable noise,
  added to a mask near the seams (and the tread bumps on the deck) and thresholded, so dirt
  gathers in seams in irregular patches and most of each panel stays clean. The wall tile's
  lower row (no vents) gets more dirt, and the lowest wall panels always take that row.
- **Mip levels at seams.** The shuffled coordinate jumps at panel edges, and the hardware
  then picks the smallest mip level for the 2 x 2 pixel block there. Those blocks sample a
  second time with `textureGrad` and the gradients of the unshuffled coordinate. Everywhere
  else plain `texture` keeps anisotropic filtering at full speed.

## Alternatives

- **`textureGrad` for every pixel:** the simplest, but in the CPU renderer a frame took 720 ms
  instead of 258 ms. Mobile GPUs can also run it slower than `texture`.
- **`textureLod` with a computed level:** cheaper, but loses anisotropic filtering, which the
  deck needs at grazing angles.
- **Larger or more textures:** more GPU memory (already 21.3 MiB) and generation time.
- **Random offsets by fractions of a panel** (texture bombing): breaks the seam grid.

## Consequences

- Only four panels per tile, so a variant can appear twice close together. That looks like two
  similar panels, not a pattern.
- Other materials can use the same shuffle once their panels are aligned on the tile.
- In the CPU renderer a frame takes about 9% longer: 304 ms against 279 ms at 1280 x 720,
  767 ms against 700 ms at the Pixel 7 viewport. To check on a real phone with the HUD.
- Gloss that varies with wear and worn paint on raised edges can reuse the grime noise and
  seam masks in the deck and wall recipes.

## Amendment — straight side walls

The straight side walls follow the corridor's 8 m rib spacing, with four
2 m bays per section. An X-braced plate starts each section; the remaining
bays are quiet plates except in the section containing that wall's service
assembly, where a ribbed plate and hatch occupy the next bay and an upper
vent appears in the following bay. The corridor ends clip the first and last
sections. This leaves 31 of 48 nominal square metres per wall as plain faces.

The shader derives section, bay and vent placement from the wall's integer
cell grid. It clears cell bits before hashing merged plates so their tone and
mirroring are shared. Hatches retain the paired rib-and-hatch texture mapping,
while vents use the upper wall-texture row. The deck, vault and ends retain the
original shuffle. Straight walls use ±2% per-plate tone and ±5% broad
modulation; other surfaces keep ±7% and ±8%.

Layers 8 and 9 reuse the existing wall recipe, preserving seam widths and vent
pitch without adding texture layers. The default face is now a shallow,
unclipped painted plate. World-position weathering adds vertical runoff, base
grime, a muted stripe and soft wear near each service assembly. Its detail-map
sample uses explicit gradients, so runoff remains continuous across panel
boundaries while retaining the seam-only `textureGrad` fallback for the panel
arrays.
