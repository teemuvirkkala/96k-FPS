//! no_std Rust port of the texture slice of src/main.c: maths helpers, the
//! material programs and the shared detail tile. It must produce the same bytes
//! as ../slice.c; see ../README.md.
//!
//! All state lives in one static struct. There are three `unsafe` blocks: `init`
//! takes the one `&mut` to the state, `ptr` hands raw buffer addresses to
//! JavaScript, and `wrap` promises the compiler that its divisor is positive.
//! Everything else is safe Rust.

#![no_std]
#![allow(non_snake_case)]

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

// core has no stable floor or sqrt for f32. LLVM turns these libm calls into
// the f32.floor and f32.sqrt instructions, so the module still imports nothing.
unsafe extern "C" {
    safe fn floorf(x: f32) -> f32;
    safe fn sqrtf(x: f32) -> f32;
}

// ---------------------------------------------------------------- maths

const PI: f32 = 3.14159265;
fn flo(x: f32) -> f32 { floorf(x) }
fn fra(x: f32) -> f32 { x - flo(x) }
fn ab(x: f32) -> f32 { x.abs() }
fn sqr(x: f32) -> f32 { sqrtf(x) }
fn mn(a: f32, b: f32) -> f32 { if a < b { a } else { b } }
fn sat(x: f32) -> f32 { if x < 0.0 { 0.0 } else if x > 1.0 { 1.0 } else { x } }
fn lerp(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }
fn smooth(t: f32) -> f32 { t * t * (3.0 - 2.0 * t) }

// sin(x) to about 0.1% with a refined parabola (Bhaskara-style).
fn sn(x: f32) -> f32 {
    let mut x = x * (1.0 / (2.0 * PI));
    x -= flo(x + 0.5); // x in [-0.5, 0.5)
    let y = 8.0 * x - 16.0 * x * ab(x);
    y + 0.225 * (y * ab(y) - y)
}
fn cs(x: f32) -> f32 { sn(x + PI / 2.0) }

fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^ (x >> 16)
}
// Random value in [0, 1) for integer lattice point (x, y) and seed s.
fn rnd(x: i32, y: i32, s: u32) -> f32 {
    let h = hash((x as u32).wrapping_mul(0x9e3779b1) ^ hash((y as u32).wrapping_add(s.wrapping_mul(0x85ebca6b))));
    h as f32 * (1.0 / 4294967296.0)
}
fn wrap(i: i32, n: i32) -> i32 {
    // SAFETY: n is a lattice size from a material program (1 to 255), doubled
    // at most four times by noise's octaves.
    unsafe { core::hint::assert_unchecked(n > 0) };
    ((i % n) + n) % n
}

// ---------------------------------------------------------------- textures

const TS: usize = 512;
const RECIPE_SIZE: f32 = 256.0; // Mortar, bevel and height units per tile.
const TP: usize = TS * TS;
const NMAT: usize = 8;

type Texel = [u8; 4];

struct State {
    albedo: [[Texel; TP]; NMAT],  // sRGB colour + gloss
    normals: [[Texel; TP]; NMAT], // normal x and y + metalness + emission
    reg: [[f32; TP]; 8],
    col: [[f32; 3]; TP],
    // Per material, linear: average diffuse colour, average emitted light.
    mean: [[f32; 6]; NMAT],
    detail: [Texel; 256 * 256],
}

static mut STATE: State = State {
    albedo: [[[0; 4]; TP]; NMAT],
    normals: [[[0; 4]; TP]; NMAT],
    reg: [[0.0; TP]; 8],
    col: [[0.0; 3]; TP],
    mean: [[0.0; 6]; NMAT],
    detail: [[0; 4]; 256 * 256],
};

const END: u8 = 0;
const NOISE: u8 = 1;
const CELLS: u8 = 2;
const BRICK: u8 = 3;
const ADD: u8 = 4;
const MUL: u8 = 5;
const MIX: u8 = 6;
const SB: u8 = 7;
const COLOR: u8 = 8;
const PAINT: u8 = 9;
const SHADE: u8 = 10;
const GLOSS: u8 = 11;
const EMIT: u8 = 12;
const NORMAL: u8 = 13;
const METAL: u8 = 14;
const STRIPE: u8 = 15;
const DOTS: u8 = 16;
const TO: u8 = 17;

// As the C macros, which compute in double: SB scale in 1/8 steps, bias in
// 1/32 steps, and the gloss byte for perceptual roughness r.
const fn S(x: f64) -> u8 { (x * 8.0) as i32 as u8 }
const fn B(x: f64) -> u8 { (x * 32.0) as i32 as u8 }
const fn G(r: f64) -> u8 { ((1.0 - r) / (0.92f32 as f64) * 255.0 + 0.5) as u8 }

// Tileable fractal value noise: base period f lattice cells, o octaves.
fn noise(x: f32, y: f32, mut f: i32, o: i32, seed: u32) -> f32 {
    let (mut sum, mut amp, mut tot) = (0.0, 1.0, 0.0);
    for i in 0..o {
        let (u, v) = (x * f as f32, y * f as f32);
        let (xi, yi) = (flo(u) as i32, flo(v) as i32);
        let (fx, fy) = (smooth(u - xi as f32), smooth(v - yi as f32));
        let (x0, y0, x1, y1) = (wrap(xi, f), wrap(yi, f), wrap(xi + 1, f), wrap(yi + 1, f));
        let s = seed.wrapping_add(i as u32);
        sum += amp * lerp(lerp(rnd(x0, y0, s), rnd(x1, y0, s), fx),
                          lerp(rnd(x0, y1, s), rnd(x1, y1, s), fx), fy);
        tot += amp;
        f *= 2;
        amp *= 0.5;
    }
    sum / tot
}

// Tileable Worley noise on an n x n grid.
// mode 0: distance to nearest point, 1: F2 - F1 (cell edges), 2: cell id.
fn cells(x: f32, y: f32, n: i32, mode: i32, seed: u32) -> f32 {
    let (u, v) = (x * n as f32, y * n as f32);
    let (mut f1, mut f2, mut id) = (9.0, 9.0, 0.0);
    let (cx, cy) = (flo(u) as i32, flo(v) as i32);
    for j in -1..2 {
        for i in -1..2 {
            let (gx, gy) = (wrap(cx + i, n), wrap(cy + j, n));
            let px = (cx + i) as f32 + rnd(gx, gy, seed);
            let py = (cy + j) as f32 + rnd(gx, gy, seed + 99);
            let d = sqr((px - u) * (px - u) + (py - v) * (py - v));
            if d < f1 {
                f2 = f1;
                f1 = d;
                id = rnd(gx, gy, seed + 7);
            } else if d < f2 {
                f2 = d;
            }
        }
    }
    if mode == 0 { f1 } else if mode == 1 { f2 - f1 } else { id }
}

// Bricks/tiles: c columns, r rows, mortar and bevel in recipe units,
// odd rows shifted by shift/256 of a brick. mode 0: shape, 1: brick id.
// p: the BRICK op's bytes after the destination register.
fn brick(x: f32, y: f32, p: &[u8; 7]) -> f32 {
    let (c, r) = (p[0] as i32, p[1] as i32);
    let (mut u, v) = (x * c as f32, y * r as f32);
    let row = flo(v);
    u += row * p[4] as f32 / 256.0;
    if p[5] != 0 {
        return rnd(wrap(flo(u) as i32, c), row as i32, 77);
    }
    let (fx, fy) = (fra(u), fra(v));
    let e = mn(mn(fx, 1.0 - fx) * RECIPE_SIZE / c as f32, mn(fy, 1.0 - fy) * RECIPE_SIZE / r as f32);
    sat((e - p[2] as f32) / (p[3] as i32 + 1) as f32)
}

const PARAM_COUNT: [u8; 18] = [0, 4, 4, 7, 3, 3, 4, 4, 7, 8, 1, 1, 1, 2, 1, 3, 2, 3];

// Runs the material program that starts at MATERIALS[pc].
fn run(s: &mut State, m: usize, mut pc: usize) {
    s.col.fill([0.5; 3]);
    let (alb, nrm, mean) = (&mut s.albedo[m], &mut s.normals[m], &mut s.mean[m]);
    for i in 0..TP {
        alb[i][3] = 0;
        nrm[i][2] = 0;
        nrm[i][3] = 0;
    }
    let reg = &mut s.reg;
    while MATERIALS[pc] != END {
        let op = MATERIALS[pc];
        // The op's bytes, read past its end as zeros.
        let mut a = [0u8; 8];
        for k in 0..8 {
            a[k] = *MATERIALS.get(pc + 1 + k).unwrap_or(&0);
        }
        let r = |k: usize| a[k] as usize & 7; // register operand
        let (d, r1, r2, r3) = (r(0), r(1), r(2), r(3));
        let p = &[a[1], a[2], a[3], a[4], a[5], a[6], a[7]];
        for i in 0..TP {
            let (px, py) = (i % TS, i / TS);
            let (x, y) = ((px as f32 + 0.5) / TS as f32, (py as f32 + 0.5) / TS as f32);
            let c = &mut s.col[i];
            match op {
                NOISE => reg[d][i] = noise(x, y, a[1] as i32, a[2] as i32, a[3] as u32),
                CELLS => reg[d][i] = cells(x, y, a[1] as i32, a[2] as i32, a[3] as u32),
                BRICK => reg[d][i] = brick(x, y, p),
                ADD => reg[d][i] = reg[r1][i] + reg[r2][i],
                MUL => reg[d][i] = reg[r1][i] * reg[r2][i],
                MIX => reg[d][i] = lerp(reg[r1][i], reg[r2][i], reg[r3][i]),
                SB => reg[d][i] = sat(reg[r1][i] * a[2] as i8 as f32 / 8.0 + a[3] as i8 as f32 / 32.0),
                // Towards the constant a[2] / 255 where the mask r1 is 1.
                TO => reg[d][i] = lerp(reg[d][i], a[2] as f32 / 255.0, sat(reg[r1][i])),
                COLOR | PAINT => {
                    let k = if op == PAINT { 2 } else { 1 };
                    let t = sat(reg[d][i]);
                    let mask = if op == PAINT { sat(reg[r1][i]) } else { 1.0 };
                    for j in 0..3 {
                        c[j] = lerp(c[j], lerp(a[k + j] as f32, a[k + j + 3] as f32, t) / 255.0, mask);
                    }
                }
                SHADE => {
                    for j in 0..3 {
                        c[j] *= reg[d][i];
                    }
                }
                GLOSS => alb[i][3] = (sat(reg[d][i]) * 255.0) as u8,
                EMIT => nrm[i][3] = (sat(reg[d][i]) * 255.0) as u8,
                METAL => nrm[i][2] = (sat(reg[d][i]) * 255.0) as u8,
                NORMAL => {
                    // A texel step shrinks as resolution rises. Keep the same slope per tile.
                    let k = a[1] as f32 / 8.0 * TS as f32 / RECIPE_SIZE;
                    let h = &reg[d];
                    let dx = h[py * TS + (px + 1) % TS] - h[py * TS + (px + TS - 1) % TS];
                    let dy = h[(py + 1) % TS * TS + px] - h[(py + TS - 1) % TS * TS + px];
                    let (nx, ny) = (-dx * k, -dy * k);
                    let l = 1.0 / sqr(nx * nx + ny * ny + 1.0);
                    nrm[i][0] = ((nx * l * 0.5 + 0.5) * 255.0) as u8;
                    nrm[i][1] = ((ny * l * 0.5 + 0.5) * 255.0) as u8;
                }
                // Parallel lines kx * x + ky * y = integer: 0 on a line, 1 halfway between.
                STRIPE => {
                    let t = fra(x * a[1] as i8 as f32 + y * a[2] as i8 as f32);
                    reg[d][i] = 2.0 * mn(t, 1.0 - t);
                }
                // n x n grid of dots: 0 at a dot's centre, 1 halfway to the next.
                DOTS => {
                    let u = fra(x * a[1] as f32) - 0.5;
                    let v = fra(y * a[1] as f32) - 0.5;
                    reg[d][i] = 2.0 * sqr(u * u + v * v);
                }
                _ => {}
            }
        }
        pc += PARAM_COUNT[op as usize] as usize + 1;
    }
    for i in 0..TP {
        for j in 0..3 {
            let v = sat(s.col[i][j]);
            let l = v * v / TP as f32; // v squared: close enough to sRGB decoding
            alb[i][j] = (v * 255.0) as u8;
            mean[j] += l * (1.0 - nrm[i][2] as f32 / 510.0); // metal reflects half of it diffusely here
            mean[3 + j] += l * nrm[i][3] as f32 * (4.0 / 255.0); // as room.frag: colour x emission x 4
        }
    }
}

// Material programs, converted from src/main.c. Register use is noted in the comments.
static MATERIALS: &[u8] = &[
  // 0 deck: 1 m floor plates with a raised tread, worn to bare metal on top
  BRICK, 0, 2, 2, 3, 2, 0, 0,           // r0 plate shape
  BRICK, 1, 2, 2, 2, 5, 0, 1,           // r1 plate id
  DOTS, 2, 24,
  SB, 6, 2, S(-2.5), B(1.25),           // r6 near a bump
  SB, 2, 2, S(-4.0), B(1.4), MUL, 2, 2, 0,   // r2 tread bumps inside the plates
  SB, 4, 2, S(0.25), B(0.0), ADD, 4, 4, 0,    // r4 height
  COLOR, 1, 66, 70, 76, 88, 92, 100,
  // Grime: broad and fine noise, kept to the seams and the bumps' feet.
  NOISE, 3, 4, 3, 61, SB, 3, 3, S(2.0), B(-0.5),
  NOISE, 5, 32, 2, 62, SB, 5, 5, S(0.375), B(0.0), ADD, 3, 3, 5,  // r3 dirt
  BRICK, 5, 2, 2, 1, 40, 0, 0, SB, 5, 5, S(-1.0), B(1.0), ADD, 5, 5, 6,  // r5 near a seam or bump
  ADD, 5, 5, 3, SB, 5, 5, S(2.5), B(-3.25),
  PAINT, 3, 5, 46, 45, 43, 70, 67, 62,
  PAINT, 2, 2, 130, 132, 136, 130, 132, 136,  // bare metal on the bumps
  SB, 7, 0, S(0.5), B(0.5), SHADE, 7,     // dark seams
  // Gloss: paint, smoother where feet wear the plate faces, bare steel on
  // the bumps, matte grime, and here and there a fresh patch of oil.
  NOISE, 6, 2, 3, 63, SB, 6, 6, S(3.0), B(-0.75), MUL, 6, 6, 0,  // r6 traffic wear
  SB, 7, 0, S(0.0), B(0.4375),             // r7 paint, roughness .60
  TO, 7, 6, G(0.35), TO, 7, 2, G(0.22), TO, 7, 5, G(0.85),
  NOISE, 6, 4, 4, 64, SB, 6, 6, S(6.0), B(-3.75), TO, 7, 6, G(0.10),  // oil
  GLOSS, 7,
  METAL, 2,
  NORMAL, 4, 24, END,

  // 1 wall panels: painted 1 m panels with a raised centre, some with vents
  BRICK, 0, 2, 2, 4, 2, 0, 0,           // r0 panel seams
  BRICK, 1, 2, 2, 3, 4, 0, 1,           // r1 panel id
  BRICK, 2, 2, 2, 21, 2, 0, 0,          // r2 raised centre
  STRIPE, 3, 0, 48,
  SB, 3, 3, S(-8.0), B(3.9),              // r3 slots
  SB, 4, 1, S(5.0), B(-4.0), SB, 4, 4, S(4.0), B(0.0), MUL, 4, 4, 2,  // r4 vents: id over 0.8, one in four
  MUL, 5, 3, 4,                         // r5 vent openings
  SB, 6, 0, S(0.4), B(0.0), SB, 7, 2, S(0.4), B(0.0), ADD, 6, 6, 7,
  SB, 7, 0, S(0.0), B(0.0), MIX, 6, 6, 7, 5,   // r6 height, sunk at the openings
  // Chips: paint flaked off to steel along the raised lips of the panel and
  // of its centre (not around vents), most often right at the lip.
  BRICK, 3, 2, 2, 7, 4, 0, 0, SB, 3, 3, S(-1.0), B(1.0), MUL, 3, 3, 0,   // r3 outer lip
  BRICK, 7, 2, 2, 24, 4, 0, 0, SB, 7, 7, S(-1.0), B(1.0), MUL, 7, 7, 2,  // r7 centre lip
  SB, 4, 4, S(-1.0), B(1.0), MUL, 7, 7, 4, ADD, 3, 3, 7,
  NOISE, 7, 16, 5, 73, SB, 7, 7, S(4.0), B(-1.75), ADD, 3, 3, 7,
  SB, 1, 3, S(2.0), B(-2.75), SB, 1, 1, S(4.0), B(-1.5),                // r1 chips
  COLOR, 1, 140, 142, 140, 170, 172, 168,
  SB, 5, 5, S(3.0), B(-1.0), PAINT, 5, 5, 20, 22, 24, 20, 22, 24,
  NOISE, 3, 4, 3, 71, SB, 3, 3, S(2.0), B(-0.5),
  NOISE, 4, 32, 2, 72, SB, 4, 4, S(0.375), B(0.0), ADD, 3, 3, 4,  // r3 dirt
  BRICK, 4, 2, 2, 2, 40, 0, 0, SB, 4, 4, S(-1.0), B(1.0),  // r4 near a seam
  BRICK, 5, 1, 2, 0, 0, 0, 1, SB, 5, 5, S(-1.25), B(1.1), ADD, 4, 4, 5,  // more in row 1 (low walls)
  ADD, 3, 3, 4, SB, 3, 3, S(2.5), B(-3.625), SB, 3, 3, S(-0.375), B(1.0), SHADE, 3,  // grime
  PAINT, 7, 1, 96, 100, 106, 150, 154, 160,  // steel in the chips, toned by r7 (noise)
  SB, 7, 0, S(0.5), B(0.5), SHADE, 7,
  SB, 7, 3, S(0.75), B(-0.3125), TO, 7, 1, G(0.22), GLOSS, 7,  // roughness: paint .60, grime .85, steel .22
  METAL, 1,
  NORMAL, 6, 20, END,

  // 2 dark metal: ribs, frames, fixtures; plates with rivets along the seams
  BRICK, 0, 1, 2, 3, 2, 0, 0,           // r0 plates
  BRICK, 1, 1, 2, 14, 1, 0, 0,          // r1 away from the seams
  DOTS, 2, 16,
  SB, 2, 2, S(-5.0), B(1.5),
  SB, 3, 1, S(-1.0), B(1.0), MUL, 2, 2, 3, MUL, 2, 2, 0,  // r2 rivets
  NOISE, 4, 32, 3, 81,                  // r4 grain
  SB, 5, 2, S(0.5), B(0.0), ADD, 5, 5, 0,  // r5 height
  COLOR, 4, 62, 66, 72, 88, 92, 98,
  SB, 6, 0, S(0.6), B(0.4), SHADE, 6,
  SB, 6, 4, S(0.8), B(0.2), GLOSS, 6,
  SB, 6, 0, S(0.0), B(0.85), METAL, 6,
  NORMAL, 5, 26, END,

  // 3 pipe: steel with a joint every metre; v runs round from the top
  STRIPE, 0, 2, 0,
  SB, 1, 0, S(-12.0), B(1.0),               // r1 joints
  NOISE, 2, 16, 4, 91,
  COLOR, 2, 112, 116, 120, 150, 154, 158,
  PAINT, 1, 1, 70, 72, 74, 70, 72, 74,
  // Gloss: worn steel polished in streaks, rough joints, dust on top.
  // The tile repeats every 2 m on every pipe, so no oil here.
  STRIPE, 4, 0, 1,                      // r4 0 on top, 1 underneath
  NOISE, 5, 8, 3, 92, SB, 5, 5, S(4.0), B(-1.5),
  SB, 6, 4, S(-4.0), B(1.25), MUL, 6, 6, 5,  // r6 dust
  SB, 3, 0, S(0.0), B(0.59375),            // r3 worn steel, roughness .45
  SB, 5, 2, S(2.0), B(-0.5), TO, 3, 5, G(0.22),
  TO, 3, 1, G(0.60), TO, 3, 6, G(0.85), GLOSS, 3,
  SB, 3, 0, S(0.0), B(0.9), METAL, 3,
  NORMAL, 1, 10, END,

  // 4 light panel: bright diffuser in a dark frame; the shader tints the
  // diffuser with its fixture's colour
  BRICK, 0, 1, 1, 14, 18, 0, 0,
  COLOR, 0, 40, 42, 46, 255, 255, 255,
  EMIT, 0, SB, 1, 0, S(0.0), B(0.5), GLOSS, 1,
  NORMAL, 0, 12, END,

  // 5 cargo container: corrugated orange panel in a metal frame
  BRICK, 0, 1, 1, 26, 2, 0, 0,         // r0 inside of the frame
  STRIPE, 1, 10, 0,                     // r1 corrugation
  NOISE, 2, 8, 5, 101,                  // r2 wear
  SB, 3, 0, S(-4.0), B(2.5),              // r3 paint cut, independent of the bevel
  SB, 4, 1, S(0.6), B(0.0), MUL, 4, 4, 0,
  SB, 5, 0, S(-1.0), B(1.0), ADD, 4, 4, 5,  // r4 height
  // Chips: steel on the corrugation crests, rusty where the paint is dirty.
  SB, 6, 1, S(2.0), B(-1.0), MUL, 6, 6, 0,  // r6 crests
  NOISE, 7, 16, 4, 102, SB, 7, 7, S(4.0), B(-1.875), ADD, 6, 6, 7,
  SB, 6, 6, S(2.0), B(-2.75), SB, 6, 6, S(4.0), B(-1.5),  // r6 chips
  SB, 7, 2, S(6.0), B(-3.25), MUL, 7, 7, 6,  // r7 rust
  COLOR, 2, 160, 70, 22, 196, 96, 30,
  PAINT, 2, 3, 60, 62, 66, 84, 86, 90,
  SB, 5, 2, S(-1.2), B(1.5), SHADE, 5,
  PAINT, 2, 6, 100, 104, 110, 150, 154, 160,
  PAINT, 2, 7, 104, 50, 26, 70, 36, 20,
  SB, 5, 3, S(0.3), B(0.3), TO, 5, 6, G(0.22), TO, 5, 7, G(0.95), GLOSS, 5,
  ADD, 3, 3, 6, SB, 7, 7, S(-1.0), B(1.0), MUL, 3, 3, 7, METAL, 3,
  NORMAL, 4, 30, END,

  // 6 hazard stripes: yellow and black paint, worn through in places
  STRIPE, 0, 4, 1,                      // diagonal on the 0.5 m floor edge
  SB, 1, 0, S(8.0), B(-4.0),                // r1 stripes
  NOISE, 2, 8, 5, 111,
  SB, 3, 2, S(6.0), B(-3.7),              // r3 worn patches
  COLOR, 1, 22, 22, 22, 210, 165, 20,
  PAINT, 2, 3, 110, 112, 116, 130, 132, 136,
  NOISE, 4, 32, 3, 112, SB, 5, 4, S(0.5), B(0.6), SHADE, 5,
  SB, 5, 3, S(0.375), B(0.4375), GLOSS, 5,  // roughness: paint .60, bare steel .25
  METAL, 3,
  NORMAL, 3, 8, END,

  // 7 light strip: LED segments in a dark housing, across the whole v range
  STRIPE, 0, 0, 1,                      // r0 0 at the edges, 1 in the middle
  SB, 1, 0, S(6.0), B(-2.4),
  STRIPE, 2, 16, 0, SB, 2, 2, S(8.0), B(-0.4), MUL, 1, 1, 2,  // r1 lit segments
  COLOR, 1, 30, 32, 36, 120, 230, 255,
  SB, 3, 1, S(0.5), B(0.0), EMIT, 3,
  SB, 3, 0, S(2.0), B(0.0), NORMAL, 3, 16,
  SB, 4, 1, S(0.0), B(0.6), GLOSS, 4, END,
];

// Shared detail tile. Reuse a material register as a scratch height field.
// Wrap strokes and differences across both edges so mipmaps tile cleanly.
fn pixel(x: i32, y: i32) -> usize { ((x & 255) + (y & 255) * 256) as usize }

fn make_detail(s: &mut State) {
    let h = &mut s.reg[0];
    for i in 0..65536 {
        h[i] = 0.45 + 0.1 * rnd(i as i32, 0, 1);
    }
    for i in 0..640 {
        // Short, isolated pits and longer scored lines of varying depth.
        let (mut x, mut y) = (256.0 * rnd(i, 1, 1), 256.0 * rnd(i, 2, 1));
        let (a, depth) = (2.0 * PI * rnd(i, 3, 1), 0.12 + 0.3 * rnd(i, 4, 1));
        let len = if i < 48 { 8 + (48.0 * rnd(i, 5, 1)) as i32 } else { 1 };
        for _ in 0..len {
            let p = pixel(flo(x) as i32, flo(y) as i32);
            h[p] = mn(h[p], 0.5 - depth);
            x += cs(a);
            y += sn(a);
        }
    }
    for i in 0..65536 {
        let (x, y) = ((i % 256) as i32, (i / 256) as i32);
        s.detail[i] = [
            (255.0 * (0.5 + h[pixel(x - 1, y)] - h[pixel(x + 1, y)])) as u8,
            (255.0 * (0.5 + h[pixel(x, y - 1)] - h[pixel(x, y + 1)])) as u8,
            (255.0 * h[i]) as u8,
            255,
        ];
    }
}

// ---------------------------------------------------------------- exports

#[unsafe(no_mangle)]
pub extern "C" fn init() -> i32 {
    let s = unsafe { &mut *(&raw mut STATE) };
    let mut p = 0;
    for m in 0..NMAT {
        run(s, m, p);
        while MATERIALS[p] != END {
            p += PARAM_COUNT[MATERIALS[p] as usize] as usize + 1;
        }
        p += 1;
    }
    make_detail(s);
    0
}

// 0: albedo layers, 1: normal layers, 2: detail, 3: material means
#[unsafe(no_mangle)]
pub extern "C" fn ptr(i: i32) -> *mut u8 {
    let s = &raw mut STATE;
    unsafe {
        match i {
            0 => (&raw mut (*s).albedo).cast(),
            1 => (&raw mut (*s).normals).cast(),
            2 => (&raw mut (*s).detail).cast(),
            _ => (&raw mut (*s).mean).cast(),
        }
    }
}
