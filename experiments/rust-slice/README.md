# Rust slice: is `no_std` Rust as small as C?

A test for the language question in [ADR-0002](../../docs/adr/0002-c-and-webgl2.md). This folder
does not change the build.

- [`slice.c`](slice.c): the texture part of `src/main.c` (maths helpers, `noise`, `cells`,
  `brick`, the material interpreter `run`, the eight material programs and the detail tile),
  copied unchanged, with an `init` that makes only the textures. That is about 45% of the C
  source and 36% of the compressed wasm.
- [`rust/src/lib.rs`](rust/src/lib.rs): the same code in `#![no_std]` Rust. The material table is
  converted from the C source by a script, so the programs are the same bytes.
- [`compare.mjs`](compare.mjs): builds `main.c`, the C slice and the Rust slice with the flags of
  `tools/build.mjs` and the same `wasm-opt -Oz`. It prints their sizes and generation times and
  fails if any texture byte differs.

```sh
rustup target add wasm32-unknown-unknown
node experiments/rust-slice/compare.mjs
```

## Results

Rust 1.97, clang 18, binaryen 132, measured on `main` as of `d55a4a1` (all fixtures cool white).
The straight port and the typed-array version were rebuilt with that commit's material table. "Packed" is raw deflate at level 9, as in the build's size
table. Time is the fastest of three `init()` calls in Node 22 on the 4-core build container, as a
share of the C slice's time in the same run (C took 750–1,000 ms). Runs vary by up to 30%,
but Rust was faster in every run. A phone has not been measured.

| Module | Raw bytes | Packed | `init()` vs C |
|---|---:|---:|---:|
| C slice | 4,878 | 2,559 | 1 |
| Rust, straight port (commit `974e5fa`) | 5,511 | 3,050 (+491, +19%) | 0.89–0.91 |
| Rust, typed arrays instead of sub-slices | 4,904 | 2,667 (+108, +4%) | 0.77–0.85 |
| Rust, plus one `unsafe` hint in `wrap` (current) | 4,867 | 2,628 (**+69, +2.7%**) | 0.78–0.88 |

All three Rust versions produce the same texture, detail and material-mean bytes as the C slice.
The C slice's textures match the full `main.c`. The Rust module imports nothing, like the C one.

## What made the difference

- **Sub-slices cost the most.** Each `&x[a..][..n]` called a range-check function that rustc
  would not inline and that returned its result through the stack in memory. That cost about
  380 packed bytes. Typed arrays fixed it with no `unsafe`: one `[[u8; 4]; TP]` array per
  material instead of offsets into one flat byte array, and the op's argument bytes copied into
  an `[u8; 8]` instead of a slice into the material table. This version is also more idiomatic.
- **A small stack frame remains.** Rust keeps that `[u8; 8]` in a 16-byte frame on the stack,
  because `COLOR` and `PAINT` index it with a runtime offset. The C module needs no stack
  pointer at all, so this costs Rust a global and a few instructions.
- **Integer `%` and `/` keep their traps.** `wrap(i, n)` computes `((i % n) + n) % n`. Rust
  traps when `n` is 0 and when `i32::MIN % -1` overflows, even with overflow checks off. This
  costs 39 packed bytes. `core::hint::assert_unchecked(n > 0)` removes the traps. If that
  promise is ever wrong, the behaviour is undefined, as it already is in C.
- **Bounds checks on indexing are cheap here.** Indices bounded by a constant-length loop over
  a fixed-size array get no checks. The checks that remain (`NORMAL`'s wrapped neighbours,
  `PARAM_COUNT[op]`) cost a few bytes each.
- **The panic handler is a single `unreachable`**, so no formatting code is linked in.
- **`core` has no stable `floor` or `sqrt` for `f32`.** Declaring the libm functions `floorf`
  and `sqrtf` as `extern "C"` works: LLVM turns the calls into the `f32.floor` and `f32.sqrt`
  instructions, and nothing is imported. The no-imports test would catch it if this ever
  stopped working.
- **Rust uses `i32.trunc_sat` for `as` casts.** This needs the non-trapping float-to-int
  feature, which current browsers support (Chrome 75, Firefox 64, Safari 15). `wasm-opt`
  learns about it from the module's target-features section, so `Cargo.toml` must not set
  `strip = true`.
- **What did not help:** writing out the three colour channels so that every index into the
  op's bytes is a constant. The module got bigger (+139 against +68, measured with the earlier
  light-panel colour) and the stack frame stayed.

The Rust code that came out smallest is idiomatic. All buffers are fields of one `State` struct
in a single `static mut`, and `run` and `make_detail` take it as `&mut State`. There are three
`unsafe` blocks: `init` takes the one `&mut` to the state, `ptr` hands raw buffer addresses to
JavaScript without making a reference, and `wrap` has the `assert_unchecked` hint. Everything
else is safe code. The `static mut` itself cannot go: a wasm export gets no context argument
from JavaScript.

## What it means for the whole module

Estimated, not measured: if the rest of `main.c` (geometry, contact map, bounce light, movement)
ported with the same overhead, the whole wasm would grow by about 2–4%, roughly 150–300 bytes
packed. That part has more computed indices into the vertex and probe arrays, where bounds
checks stay, so the overhead could be higher. A straight port without this tuning would cost
about 1.3 KB.
