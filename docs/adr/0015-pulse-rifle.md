# ADR-0015 — Aim the pulse rifle against the rendered mesh

Accepted in 0.5.0-alpha.

Player collision uses floor rectangles. They omit the upper crates in each stack
and cannot tell whether a shot clears the rising door.

On each shot, wasm projects the scene triangles onto the two camera axes and
finds the nearest face covering the crosshair. This uses the same door offset
as the vertex shader. The room shader lights the impact. A transparent canvas
draws the rifle, reticle and pulse so the gun stays visible near walls.

Each crate owns a range of vertices. When a full charge hits one, mark it and
any supported crate as destroyed. Rebuild geometry, collision and floor contacts
from the surviving objects and refresh the shadow maps. Static textures and
bounce probes stay in place. This costs a rebuild on a successful blast but
keeps the existing single draw call for the room.
