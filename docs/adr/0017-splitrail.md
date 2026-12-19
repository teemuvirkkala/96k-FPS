# ADR-0017 — Trace Splitrail bolts over time

Accepted in 0.7.0-alpha. Updates [ADR-0015](0015-pulse-rifle.md).

Keep the mesh intersection test and save the view and eye at launch. Each
frame, test only the distance crossed by each bolt against the current mesh
and lift height. Turning after launch leaves the shot on course. A door can
intercept an incoming shot. A hit can rebuild the world even when no trigger
is pressed that frame.

Draw depth-tested plasma sprites before bloom. Standard bolts travel at 24 m/s
and charged bolts at 8 m/s. The visual offset near the muzzle fades with range.
Collision follows the center ray for both sizes. Each active bolt costs one
mesh scan and one draw per frame.

Generate one beveled mesh for Splitrail Overdrive and upload it once. The
vertex shader moves the rail covers and fins as charge increases. A second
WebGL2 canvas keeps the rifle independent of room depth. Store view depth
in alpha for the contact shadows and glow pass, then composite the result
with the display and charging effects on the existing 2D overlay. This costs
another context and texture but lets idle frames reuse the last drawing.

Rust handles charge timing, ammo and cooldown. Losing focus cancels input
without refilling the rifle.

## Cargo vaporization in 0.7.1-alpha

Keep the removed triangles after the rebuilt mesh in the same vertex buffer.
Draw that range separately for the dissolve so collision, contacts and shadows
still clear on impact. Reuse the depth-tested bolt sprites for rising steam.
