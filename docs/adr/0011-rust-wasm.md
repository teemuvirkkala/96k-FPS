# ADR-0011: Generate content with no_std Rust

**Status:** Proposed. Supersedes the language choice in [ADR-0002](0002-c-and-webgl2.md)
on acceptance. WebGL2 stays.

## Context

The 96 KiB limit makes the size of the whole page the deciding measurement. On the same
machine with Node 24 and Binaryen 132, the C generator at d55a4a1 (clang 19) produced
7,067 packed wasm bytes and a 12,328-byte page. Rust 1.97.0 produces 7,644 packed wasm
bytes and a 12,926-byte page. The page costs 598 extra bytes because the build compresses
the module and JavaScript together.

## Decision

Use a dependency-free `#![no_std]` crate with fixed-size arrays. Keep indexing and buffer
copies in safe Rust. The single-threaded module has no imports, so JavaScript cannot
re-enter it during an exclusive borrow of its static state. Revisit this assumption
before adding threads or callbacks.

Pin the toolchain and wasm target. Keep the 64 KiB stack and run `wasm-opt -Oz` before
packing. Preserve the target features section until that step so Binaryen can validate
saturating conversions.

## Consequences

- Building requires rustup. The page has 85,378 bytes left for further content.
- The same JavaScript interface and [determinism test](../../test/build.test.mjs)
  cover the port. The generated buffers match the C version byte for byte.
- Out-of-bounds indexing traps without formatting a panic message. The generator
  must stay within the fixed capacities.
