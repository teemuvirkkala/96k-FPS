# ADR-0021 — Share elliptical profiles between world and rifle meshes

Accepted. Extends [ADR-0018](0018-mesh-recipes.md) and
[ADR-0017](0017-splitrail.md).

World pipes and the rifle need the same ordered ring of points. Use
`recipe::profile` for both. It samples an ellipse with the existing Rust
trigonometry and supplies the scaled offsets and unit-circle coordinates.
World arcs include the seam endpoint for UVs and compute smooth normals from
the radii. Existing world flags, contacts and triangle order stay in Rust.

The `ring(n, radius)` export requests a circle without the repeated endpoint.
It returns a byte offset to scratch space for up to 24 XY float pairs.
Only counts from 3 through 24 are valid. The overlay copies the points before
the next call, including when a ring places other tubes. It maps the pairs to
muzzle/up/left coordinates, bridges loops and computes flat triangle normals.
Only the finished seven-float vertices go into the static weapon upload.
Neither the scratch space nor this upload belongs to a world draw or ray range.

## Add a rail light

Inside the mirrored side loop in `createOverlay`, add a small plasma lens
next to the existing muzzle hardware.

```js
tube(6, 2.51, 0.111, 0.655 * s, 0.012, 0.008, 2, 8);
```

This uses an eight-point ring, extruded along local left (axis 2).
The anchor meets the tube rule for a spreading rail (x > 1.91, y > −0.12,
absolute z > 0.26). The adapter adds 10 to material 6, so every vertex carries
16. The shader spreads the two sides by up to 0.148 each. For an explicit
rising fin outside that automatic region, use 26. The tens digit is 0 for
fixed parts, 1 for rails, 2 for fins and 3 for combined motion. Apply the
group only once.

Keep the JS triangle, quad and bridge adapters, beveled plate, block and
bevel helpers, tube caps and cubic cable path. The world box recipe has
different chamfers and no cubic path. In isolation, esbuild minification
and raw DEFLATE measured 415 bytes for plate and block together, 81 for
bevel and 179 for cable. These are estimates of code available to replace,
not additive page savings. Moving those shapes would also require transferring
variable profiles and preserving weapon-specific motion and shading.
