# Changelog

All notable changes. Versions follow [Semantic Versioning](https://semver.org/).

## 0.2.0-alpha

Physically based shading ([ADR-0005](docs/adr/0005-metallic-roughness-shading.md)).

- GGX highlights with Fresnel and Smith visibility, and gloss as roughness.
- Metalness per pixel: bare ceiling metal and crate frames are metal, rust is not.
- Light panels shine downwards from the panel, and their highlights widen with their size.
- Fill light that comes mostly from below, standing in for bounce light.
- ACES tone mapping instead of Reinhard.
- 6,585 bytes of the 98,304-byte budget (+353).

## 0.1.0-alpha

Phase 0 prototype: one generated, lit room.

- Six procedural materials and the room geometry generated in wasm.
- WebGL2 lighting with four point lights, normal maps and specular.
- Keyboard and mouse, and touch controls for phones.
- One self-unpacking HTML page: 6,232 bytes of the 98,304-byte budget.
- Published to GitHub Pages from `main`.
