# ADR-0002: C compiled by clang, rendered with WebGL2

**Status:** Accepted, 2026-12-17

## Context

The concept listed C, Zig and `no_std` Rust for the wasm code, and WebGL2 or WebGPU for
rendering.

## Decision

- **C, compiled by clang to `wasm32` with no C library**, then `wasm-opt -Oz`. clang with the
  wasm target and `wasm-ld` ship with standard LLVM packages, and C gives the most direct
  control over code size. The module imports nothing.
- **WebGL2.** Its set-up code is smaller than WebGPU's, and it runs on every phone that
  ADR-0001 targets.

## Consequences

- Generation runs on the CPU in wasm. Phase 0's six 256 x 256 materials take about 0.2 s
  in Node on a desktop CPU.
- Moving generation to the GPU later would need WebGPU compute or WebGL2 render-to-texture.
  Revisit if generation time on phones becomes a problem.
