# ADR 0016: Keep the seven crate placements procedural

## Status

Accepted after measurement. Keep the direct `crate_box` calls in `world.rs`.

## Context

The seven placements are split between `service_bay()` and `build()`. A compact-record candidate used a fixed `[i16; 8]` row for each crate: ID, six bounds in integer centimetres, and flags. It decoded each coordinate with `cm as f32 / 100.0` and called `crate_box` in a small loop. The two groups stayed at their original insertion points, preserving emission order. The rows carried the existing `FIT`, `REST`, `SOLID`, and `BV` combinations, including support masks.

This candidate stores 112 bytes of records for the seven crates. Its production build includes both those records and the decoding and placement loops; no parser, interpreter, or new dependency was involved.

## Measurements

Clean production builds used Node 24.22.3 and the repository's Rust 1.97.0 toolchain. Both builds used the same locked npm dependencies, Rust target, and production build command.

| Representation | Wasm raw | Wasm packed | JS and shaders packed | `dist/index.html` |
| --- | ---: | ---: | ---: | ---: |
| Direct calls | 20,822 B | 10,994 B | 8,078 B | 20,959 B |
| Centimetre records and loop | 20,986 B | 11,068 B | 8,078 B | 21,030 B |
| Candidate delta | +164 B | +74 B | 0 B | **+71 B** |

The final page remains under the 98,304-byte cap in either build. The page size is the decision metric because JavaScript and Wasm compress together.

## Behavior comparison

Diagnostic snapshots from base and candidate builds were byte-identical before destruction and after each of the seven sequential crate destructions. The comparison covered active vertex buffers, all seven cargo ranges, active solid rectangles, active contact footprints, and the full contact map. It also checked the returned vertex count after each rebuild. This includes negative coordinates such as `-385 cm`: converting the compact records back to metres produced the same `f32` bytes as the original negative literals.

The candidate also passed `npm test` with all 33 tests, including the deterministic content hash and existing cargo destruction fixtures. The base passed the same suite. The temporary diagnostic comparison hooks and compact candidate were not retained.

## Decision

Retain the direct calls. For this seven-placement level, the compact representation adds 71 bytes to the shipped page while providing no behavior or storage advantage that offsets the decoder and loop cost. The calls also make each structure's bounds and flags visible beside its insertion point.

Repeat this experiment if a level grows to several dozen repeated placements, if levels need to be edited as data, or if placement data is shared across multiple levels. Measure the final production page again with the same toolchain and compare all placement-derived buffers before adopting records.
