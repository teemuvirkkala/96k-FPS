# ADR-0004: Generation never uses JavaScript maths

**Status:** Accepted, 2026-12-17

## Context

All content is generated at load time. `Math.sin` and similar JavaScript functions may
return slightly different results in different browsers, which could change textures and
geometry from one machine to the next. Wasm floating-point arithmetic is IEEE 754 and gives
the same results everywhere.

## Decision

- Generation code uses only wasm arithmetic: integer hashing, `sqrt`, `floor`, `abs` and its
  own `sin`/`cos` approximations (`sn`/`cs` in `src/lib.rs`). The wasm module has no imports.
- Do not compile with `-ffast-math` or run `wasm-opt --fast-math`.
- `test/build.test.mjs` hashes the generated textures and vertices and compares the hash
  with a stored value.

## Consequences

- Any change to generation code or material programs changes the hash. Update the stored
  value in the same commit, on purpose.
- The GPU still filters and shades differently on different devices. Only the generated data
  is identical.
