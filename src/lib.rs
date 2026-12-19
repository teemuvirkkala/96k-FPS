//! Deterministic game generator. The wasm instance is single-threaded and has
//! no imports, so calls from JavaScript cannot re-enter an export.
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
fn flo(x: f32) -> f32 {
    floorf(x)
}
fn fra(x: f32) -> f32 {
    x - flo(x)
}
fn ab(x: f32) -> f32 {
    x.abs()
}
fn sqr(x: f32) -> f32 {
    sqrtf(x)
}
// Sharing these short helpers saves packed bytes even after wasm-opt.
#[inline(never)]
fn mn(a: f32, b: f32) -> f32 {
    if a < b { a } else { b }
}
#[inline(never)]
fn sat(x: f32) -> f32 {
    if x < 0.0 {
        0.0
    } else if x > 1.0 {
        1.0
    } else {
        x
    }
}
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

// sin(x) to about 0.1% with a refined parabola (Bhaskara-style).
fn sn(x: f32) -> f32 {
    let mut x = x * (1.0 / (2.0 * PI));
    x -= flo(x + 0.5); // x in [-0.5, 0.5)
    let y = 8.0 * x - 16.0 * x * ab(x);
    y + 0.225 * (y * ab(y) - y)
}
fn cs(x: f32) -> f32 {
    sn(x + PI / 2.0)
}

fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^ (x >> 16)
}
// Random value in [0, 1) for integer lattice point (x, y) and seed s.
fn rnd(x: i32, y: i32, s: u32) -> f32 {
    let h = hash(
        (x as u32).wrapping_mul(0x9e3779b1)
            ^ hash((y as u32).wrapping_add(s.wrapping_mul(0x85ebca6b))),
    );
    h as f32 * (1.0 / 4294967296.0)
}
fn wrap(i: i32, n: i32) -> i32 {
    // SAFETY: n is a lattice size from a material program (1 to 255), doubled
    // at most four times by noise's octaves.
    unsafe { core::hint::assert_unchecked(n > 0) };
    ((i % n) + n) % n
}

// ---------------------------------------------------------------- textures

#[cfg(not(feature = "large-maps"))]
const TS: usize = 512;
#[cfg(feature = "large-maps")]
const TS: usize = 1024;
const RECIPE_SIZE: f32 = 256.0; // Mortar, bevel and height units per tile.
const TP: usize = TS * TS;
const NMAT: usize = 10;

type Texel = [u8; 4];

// Keep static storage zeroed so the linker can omit the large buffers.
// An initial value for even one field would put the whole struct in the file.
struct State {
    verts: [[f32; 9]; 32768], // position, normal, UV, material layer
    solid: [[f32; 4]; 32],    // collision rectangles (x0, z0, x1, z1)
    feet: [[f32; 6]; 32],     // contact footprints (low xyz, high xyz)
    pr: [Pt; 64],
    pl: [[f32; 6]; 48],
    contact: [Texel; CW * CH],
    pos: [f32; 2],
    fr: [f32; 65],
    destroyed: u32,
    cargo: [(usize, usize); 7], // triangle vertex ranges by crate
    nv: usize,
    nsolid: usize,
    nfeet: usize,
    np: usize,
    npl: usize,
    probe: Grid,
    prev: Grid,
    yaw: f32,
    pitch: f32,
    time: f32,
    lift: f32,
    opening: bool,

    #[cfg(feature = "diagnostics")]
    height: [[f32; TP]; NMAT],
    albedo: [[Texel; TP]; NMAT],  // sRGB colour + gloss
    normals: [[Texel; TP]; NMAT], // normal x and y + metalness + emission
    reg: [[f32; TP]; 8],
    col: [[f32; 3]; TP],
    // Per material, linear: average diffuse colour, average emitted light.
    mean: [[f32; 6]; NMAT],
    detail: [Texel; 256 * 256],
}

static mut STATE: State = State {
    verts: [[0.; 9]; 32768],
    solid: [[0.; 4]; 32],
    feet: [[0.; 6]; 32],
    pr: [Pt {
        x: 0.,
        y: 0.,
        nx: 0.,
        ny: 0.,
        v: 0.,
        m: 0,
        start: false,
    }; 64],
    pl: [[0.; 6]; 48],
    contact: [[0; 4]; CW * CH],
    pos: [0.; 2],
    fr: [0.; 65],
    destroyed: 0,
    cargo: [(0, 0); 7],
    nv: 0,
    nsolid: 0,
    nfeet: 0,
    np: 0,
    npl: 0,
    probe: [[[[0.; 4]; 3 * GX]; GY]; GZ],
    prev: [[[[0.; 4]; 3 * GX]; GY]; GZ],
    yaw: 0.,
    pitch: 0.,
    time: 0.,
    lift: 0.,
    opening: false,

    #[cfg(feature = "diagnostics")]
    height: [[0.; TP]; NMAT],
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
const fn S(x: f64) -> u8 {
    (x * 8.0) as i32 as u8
}
const fn B(x: f64) -> u8 {
    (x * 32.0) as i32 as u8
}
const fn G(r: f64) -> u8 {
    ((1.0 - r) / (0.92f32 as f64) * 255.0 + 0.5) as u8
}

// Tileable fractal value noise: base period f lattice cells, o octaves.
fn noise(x: f32, y: f32, mut f: i32, o: i32, seed: u32) -> f32 {
    let (mut sum, mut amp, mut tot) = (0.0, 1.0, 0.0);
    for i in 0..o {
        let (u, v) = (x * f as f32, y * f as f32);
        let (xi, yi) = (flo(u) as i32, flo(v) as i32);
        let (fx, fy) = (smooth(u - xi as f32), smooth(v - yi as f32));
        let (x0, y0, x1, y1) = (wrap(xi, f), wrap(yi, f), wrap(xi + 1, f), wrap(yi + 1, f));
        let s = seed.wrapping_add(i as u32);
        sum += amp
            * lerp(
                lerp(rnd(x0, y0, s), rnd(x1, y0, s), fx),
                lerp(rnd(x0, y1, s), rnd(x1, y1, s), fx),
                fy,
            );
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
    if mode == 0 {
        f1
    } else if mode == 1 {
        f2 - f1
    } else {
        id
    }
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
    let e = mn(
        mn(fx, 1.0 - fx) * RECIPE_SIZE / c as f32,
        mn(fy, 1.0 - fy) * RECIPE_SIZE / r as f32,
    );
    sat((e - p[2] as f32) / (p[3] as i32 + 1) as f32)
}

const PARAM_COUNT: [u8; 18] = [0, 4, 4, 7, 3, 3, 4, 4, 7, 8, 1, 1, 1, 2, 1, 3, 2, 3];

// Sculpt the seven faces in the existing wall layers before differentiating
// the height field. Coordinates are in recipe units (128 per metre).
fn wall_face(m: usize, x: f32, y: f32, h: &mut f32, colour: &mut [f32; 3]) {
    let width = if m == 9 { 256. } else { 128. };
    let height = if m == 1 { 128. } else { 256. };
    let u = fra(x / width) * width;
    let v = fra(y / height) * height;
    let dx = mn(u, width - u);
    let dy = mn(v, height - v);
    let edge = mn(dx, dy);
    let inside = sat((edge - CENTRE as f32) / (CENTRE_BEVEL + 1) as f32);
    let band = |d: f32| sat(0.5 * d);
    let tone;
    if m == 9 {
        // Diagonal stiffeners meet the inside of the perimeter frame.
        let brace = inside * band(9. - ab(dx - dy));
        *h += 0.42 * brace;
        tone = 1. - 0.28 * (inside - brace);
    } else if m == 8 {
        if x < 128. {
            // Five vertical ribs on the tall plate.
            let rib = inside * band(4. - ab(fra(u / 16.) - 0.5) * 16.);
            *h = lerp(*h, 1.2, rib);
            tone = 1. + 0.18 * rib;
        } else {
            // A vertical pull across a recessed pocket on the hatch.
            let a = ab(u - 92.);
            let b = ab(v - 128.);
            let pocket = band(mn(9. - a, 25. - b));
            let handle = band(mn(4. - a, 21. - b));
            *h += 0.95 * handle - 0.48 * pocket;
            tone = 1. - 0.72 * pocket + 0.89 * handle;
        }
    } else if y >= 128. {
        if x < 128. {
            // Recess the centre below the surrounding rim.
            *h -= 0.7 * inside;
            tone = 1. - 0.26 * inside;
        } else {
            // Clip each corner of the raised face at 45 degrees.
            let cut = inside * band(65. - dx - dy);
            *h -= 0.4 * cut;
            tone = 1. - 0.32 * cut;
        }
    } else if x < 128. {
        // Four bolt heads seated in dark circular sockets around the vent.
        let a = dx - 12.;
        let b = dy - 12.;
        let radius = sqr(a * a + b * b);
        let socket = band(7. - radius);
        let bolt = band(4.5 - radius);
        *h += 0.65 * bolt - 0.25 * socket;
        tone = 1. - 0.7 * socket + 0.92 * bolt;
    } else {
        // A second raised frame separated from the centre by a channel.
        let frame = band(5. - ab(edge - 12.));
        *h += 0.36 * frame;
        tone = 1. - 0.32 * band(4. - ab(edge - 18.));
    }
    for channel in colour {
        *channel *= tone;
    }
}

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
        // Only the 2 by 2 panel masks change. Keep the grime gradient,
        // edge widths and slot pitch in the original 2 m texture space.
        if m >= 8 && op == BRICK && a[1] == 2 && a[2] == 2 {
            a[1] = if m == 8 { 2 } else { 1 };
            a[2] = 1;
        }
        let r = |k: usize| a[k] as usize & 7; // register operand
        let (d, r1, r2, r3) = (r(0), r(1), r(2), r(3));
        let p = &[a[1], a[2], a[3], a[4], a[5], a[6], a[7]];
        if op == NORMAL && (m == 1 || m >= 8) {
            let unit = RECIPE_SIZE / TS as f32;
            for i in 0..TP {
                wall_face(
                    m,
                    ((i % TS) as f32 + 0.5) * unit,
                    ((i / TS) as f32 + 0.5) * unit,
                    &mut reg[d][i],
                    &mut s.col[i],
                );
            }
        }
        for i in 0..TP {
            let (px, py) = (i % TS, i / TS);
            let (x, y) = ((px as f32 + 0.5) / TS as f32, (py as f32 + 0.5) / TS as f32);
            let c = &mut s.col[i];
            match op {
                NOISE => reg[d][i] = noise(x, y, a[1] as i32, a[2] as i32, a[3] as u32),
                CELLS => reg[d][i] = cells(x, y, a[1] as i32, a[2] as i32, a[3] as u32),
                // Keep the vent mask on square plates only.
                BRICK if m >= 8 && p[5] != 0 && p[1] == 1 => reg[d][i] = 0.,
                BRICK => reg[d][i] = brick(x, y, p),
                ADD => reg[d][i] = reg[r1][i] + reg[r2][i],
                MUL => reg[d][i] = reg[r1][i] * reg[r2][i],
                MIX => reg[d][i] = lerp(reg[r1][i], reg[r2][i], reg[r3][i]),
                SB => {
                    reg[d][i] = sat(reg[r1][i] * a[2] as i8 as f32 / 8.0 + a[3] as i8 as f32 / 32.0)
                }
                // Towards the constant a[2] / 255 where the mask r1 is 1.
                TO => reg[d][i] = lerp(reg[d][i], a[2] as f32 / 255.0, sat(reg[r1][i])),
                COLOR | PAINT => {
                    let k = if op == PAINT { 2 } else { 1 };
                    let t = sat(reg[d][i]);
                    let mask = if op == PAINT { sat(reg[r1][i]) } else { 1.0 };
                    for j in 0..3 {
                        c[j] = lerp(
                            c[j],
                            lerp(a[k + j] as f32, a[k + j + 3] as f32, t) / 255.0,
                            mask,
                        );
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
                    #[cfg(feature = "diagnostics")]
                    {
                        // Later instructions may overwrite this register.
                        s.height[m][i] = h[i];
                    }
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

// Wall panel edges in recipe units (128 per 1 m panel, 2 texels each at
// 512). The seam groove is flat for SEAM units from the panel edge, then a
// bevel of SEAM_BEVEL + 1 units rises to the panel face: a 3 cm dark floor
// between two 1.6 cm bevels. Only the floor is darkened, so the bevels keep
// the paint and catch the light. A narrower floor flickers under motion at
// 3 m; a 1-unit bevel is under 3 pixels wide at 1.5 m. Paint chips off the
// outer lip from the top of that bevel, fading out over LIP + 1 units, so
// they follow the raised edge when the seam changes. CENTRE and
// CENTRE_BEVEL do the same for the raised centre.
const SEAM: u8 = 2;
const SEAM_BEVEL: u8 = 1;
const LIP: u8 = 4;
const CENTRE: u8 = 21;
const CENTRE_BEVEL: u8 = 2;

// Material programs. Register use is noted in the comments.
#[rustfmt::skip]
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
  BRICK, 0, 2, 2, SEAM, SEAM_BEVEL, 0, 0,  // r0 panel seams
  BRICK, 1, 2, 2, 3, 4, 0, 1,           // r1 panel id
  BRICK, 2, 2, 2, CENTRE, CENTRE_BEVEL, 0, 0,  // r2 raised centre
  STRIPE, 3, 0, 48,
  SB, 3, 3, S(-8.0), B(3.9),              // r3 slots
  SB, 4, 1, S(5.0), B(-4.0), SB, 4, 4, S(4.0), B(0.0), MUL, 4, 4, 2,  // r4 vents: id over 0.8, one in four
  MUL, 5, 3, 4,                         // r5 vent openings
  SB, 6, 0, S(0.4), B(0.0), SB, 7, 2, S(0.4), B(0.0), ADD, 6, 6, 7,
  SB, 7, 0, S(0.0), B(0.0), MIX, 6, 6, 7, 5,   // r6 height, sunk at the openings
  // Chips: paint flaked off to steel along the raised lips of the panel and
  // of its centre (not around vents), most often right at the lip.
  BRICK, 3, 2, 2, SEAM + SEAM_BEVEL + 1, LIP, 0, 0, SB, 3, 3, S(-1.0), B(1.0), MUL, 3, 3, 0,  // r3 outer lip
  BRICK, 7, 2, 2, CENTRE + CENTRE_BEVEL + 1, 4, 0, 0, SB, 7, 7, S(-1.0), B(1.0), MUL, 7, 7, 2,  // r7 centre lip
  SB, 4, 4, S(-1.0), B(1.0), MUL, 7, 7, 4, ADD, 3, 3, 7,
  NOISE, 7, 16, 5, 73, SB, 7, 7, S(4.0), B(-1.75), ADD, 3, 3, 7,
  SB, 1, 3, S(2.0), B(-2.75), SB, 1, 1, S(4.0), B(-1.5),                // r1 chips
  COLOR, 1, 140, 142, 140, 170, 172, 168,
  SB, 5, 5, S(3.0), B(-1.0), PAINT, 5, 5, 20, 22, 24, 20, 22, 24,
  NOISE, 3, 4, 3, 71, SB, 3, 3, S(2.0), B(-0.5),
  NOISE, 4, 32, 2, 72, SB, 4, 4, S(0.375), B(0.0), ADD, 3, 3, 4,  // r3 dirt
  BRICK, 4, 2, 2, 2, 10, 0, 0, SB, 4, 4, S(-0.75), B(0.75),  // r4 near a seam
  BRICK, 5, 1, 2, 0, 0, 0, 1, SB, 5, 5, S(-2.625), B(2.28125), ADD, 4, 4, 5,  // more in row 1 (low walls)
  ADD, 3, 3, 4, SB, 3, 3, S(2.5), B(-3.625), SB, 3, 3, S(-0.375), B(1.0), SHADE, 3,  // grime
  PAINT, 7, 1, 96, 100, 106, 150, 154, 160,  // steel in the chips, toned by r7 (noise)
  SB, 7, 0, S(4.0), B(0.5), SHADE, 7,  // dark seam floor, not the bevel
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

  // 3 pipe: steel with a joint every 2 m; v runs round from the top
  STRIPE, 0, 1, 0,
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

  // 5 cargo container: corrugated panel in weathered, muted orange in a metal frame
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
  COLOR, 2, 118, 74, 46, 146, 96, 62,
  PAINT, 2, 3, 60, 62, 66, 84, 86, 90,
  SB, 5, 2, S(-1.2), B(1.5), SHADE, 5,
  PAINT, 2, 6, 100, 104, 110, 150, 154, 160,
  PAINT, 2, 7, 104, 50, 26, 70, 36, 20,
  SB, 5, 3, S(0.3), B(0.3), TO, 5, 6, G(0.22), TO, 5, 7, G(0.95), GLOSS, 5,
  ADD, 3, 3, 6, SB, 7, 7, S(-1.0), B(1.0), MUL, 3, 3, 7, METAL, 3,
  NORMAL, 4, 30, END,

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
fn pixel(x: i32, y: i32) -> usize {
    ((x & 255) + (y & 255) * 256) as usize
}

fn make_detail(s: &mut State) {
    let h = &mut s.reg[0];
    for i in 0..65536 {
        h[i] = 0.45 + 0.1 * rnd(i as i32, 0, 1);
    }
    for i in 0..640 {
        // Short, isolated pits and longer scored lines of varying depth.
        let (mut x, mut y) = (256.0 * rnd(i, 1, 1), 256.0 * rnd(i, 2, 1));
        let (a, depth) = (2.0 * PI * rnd(i, 3, 1), 0.12 + 0.3 * rnd(i, 4, 1));
        let len = if i < 48 {
            8 + (48.0 * rnd(i, 5, 1)) as i32
        } else {
            1
        };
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
#[cfg(feature = "diagnostics")]
pub extern "C" fn texture_size() -> usize {
    TS
}

#[unsafe(no_mangle)]
pub extern "C" fn init() -> i32 {
    // SAFETY: single-threaded, non-reentrant wasm instance.
    let s = unsafe { &mut *(&raw mut STATE) };
    let mut p = 0;
    // Layer 6 (hazard stripes until 0.3.20-alpha) stays empty.
    for m in [0, 1, 2, 3, 4, 5, 7] {
        if m == 1 {
            // Reuse the wall program for two tall plates and one full plate.
            run(s, 8, p);
            run(s, 9, p);
        }
        run(s, m, p);
        while MATERIALS[p] != END {
            p += PARAM_COUNT[MATERIALS[p] as usize] as usize + 1;
        }
        p += 1;
    }
    make_detail(s);
    s.pos = [0., 10.];
    s.yaw = 0.;
    s.pitch = 0.;
    s.time = 0.;
    s.lift = 0.;
    s.opening = false;
    s.destroyed = 0;
    s.rebuild();
    for b in 0..3 {
        s.prev.copy_from_slice(&s.probe);
        s.gather(b != 0);
    }
    s.nv as i32
}

#[unsafe(no_mangle)]
pub extern "C" fn ptr(i: i32) -> *mut u8 {
    let s = &raw mut STATE;
    // SAFETY: only form raw addresses of fields in static storage.
    unsafe {
        match i {
            0 => (&raw mut (*s).albedo).cast(),
            1 => (&raw mut (*s).normals).cast(),
            2 => (&raw mut (*s).verts).cast(),
            3 => (&raw mut (*s).fr).cast(),
            4 => (&raw mut (*s).probe).cast(),
            5 => (&raw mut (*s).detail).cast(),
            #[cfg(feature = "diagnostics")]
            7 => (&raw mut (*s).height).cast(),
            _ => (&raw mut (*s).contact).cast(),
        }
    }
}

#[inline(never)]
fn mx(a: f32, b: f32) -> f32 {
    if a > b { a } else { b }
}
const FIT: i32 = 2;
const SOLID: i32 = 4;
const REST: i32 = 8;
// Chamfer the four vertical edges at 45 degrees, 2 cm (BV) or 4 cm (BV2) in.
const BV: i32 = 16;
const BV2: i32 = 32;
const FW: f32 = 5.;
const RW: f32 = 6.;
const WH: f32 = 3.2;
const VH: f32 = 3.;
const RZ: f32 = 12.;
const PLAYER_RADIUS: f32 = 0.35;
const DOOR_FRONT: f32 = -12.1;
const DOOR_BACK: f32 = -12.3;
const BAY_END: f32 = -21.;

#[derive(Clone, Copy)]
struct Pt {
    x: f32,
    y: f32,
    nx: f32,
    ny: f32,
    v: f32,
    m: i32,
    start: bool,
}
#[inline(never)]
fn dist(a: Pt, b: Pt) -> f32 {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    sqr(dx * dx + dy * dy)
}

impl State {
    fn foot(&mut self, x: f32, y: f32, z: f32, X: f32, Y: f32, Z: f32) {
        self.feet[self.nfeet] = [x, y, z, X, Y, Z];
        self.nfeet += 1;
    }
    // Wind the two triangles towards the first vertex normal.
    fn quad(&mut self, c: &[[f32; 9]; 4]) {
        let mut e = [[0.; 3]; 2];
        for j in 0..3 {
            e[0][j] = c[1][j] - c[0][j];
            e[1][j] = c[2][j] - c[0][j];
        }
        let mut s = 0.;
        for j in 0..3 {
            let a = (j + 1) % 3;
            let b = (j + 2) % 3;
            s += (e[0][a] * e[1][b] - e[0][b] * e[1][a]) * c[0][3 + j];
        }
        for &k in &[[0, 1, 2, 0, 2, 3], [0, 3, 2, 0, 2, 1]][(s < 0.) as usize] {
            self.verts[self.nv] = c[k];
            self.nv += 1;
        }
    }
    // Negative material numbers omit a face. A chamfer trims the sides, cuts
    // the caps' corners (each cap becomes three quads) and adds a narrow face
    // per vertical edge, with the side material and the UV of the sides it
    // joins, so texture scale and the outer bounds stay as they were.
    fn cuboid(
        &mut self,
        x: f32,
        y: f32,
        z: f32,
        X: f32,
        Y: f32,
        Z: f32,
        side: i32,
        bottom: i32,
        top: i32,
        flags: i32,
    ) {
        let lo = [x, y, z];
        let hi = [X, Y, Z];
        if flags & SOLID != 0 {
            self.solid[self.nsolid] = [x, z, X, Z];
            self.nsolid += 1;
        }
        if flags & REST != 0 {
            self.foot(x, y, z, X, Y, Z);
        }
        let b = mn((flags >> 4) as f32 * 0.02, 0.25 * mn(X - x, Z - z));
        let uv = |p: &[f32; 3], j: usize| {
            if flags & FIT != 0 {
                (p[j] - lo[j]) / (hi[j] - lo[j])
            } else {
                p[j] * 0.5
            }
        };
        for a in 0..3 {
            for s in 0..2 {
                let m = if a != 1 {
                    side
                } else if s == 1 {
                    top
                } else {
                    bottom
                };
                if m < 0 {
                    continue;
                }
                let u = (a + 1) % 3;
                let v = (a + 2) % 3;
                let mut n = [0.; 3];
                n[a] = if s == 1 { 1. } else { -1. };
                // A chamfered cap: strips along z, the outer two with cut corners.
                for t in 0..if a == 1 && b > 0. { 3 } else { 1 } {
                    let mut c = [[0.; 9]; 4];
                    for k in 0..4 {
                        let mut p = lo;
                        if s == 1 {
                            p[a] = hi[a];
                        }
                        if k == 1 || k == 2 {
                            p[u] = hi[u];
                        }
                        if k >= 2 {
                            p[v] = hi[v];
                        }
                        if a == 1 && b > 0. {
                            p[2] = [z, z + b, Z - b, Z][t + (k == 1 || k == 2) as usize];
                        }
                        if a == 0 {
                            p[2] = mx(z + b, mn(Z - b, p[2]));
                        } else if p[2] == z || p[2] == Z {
                            p[0] = mx(x + b, mn(X - b, p[0]));
                        }
                        c[k] = [
                            p[0],
                            p[1],
                            p[2],
                            n[0],
                            n[1],
                            n[2],
                            uv(&p, if a == 0 { 2 } else { 0 }),
                            uv(&p, if a == 1 { 2 } else { 1 }),
                            m as f32,
                        ];
                    }
                    self.quad(&c);
                }
            }
        }
        if b > 0. && side >= 0 {
            for i in 0..4 {
                // Corner (cx, cz); the face runs from the side facing z to the side facing x.
                let (sx, sz) = (if i & 1 != 0 { 1. } else { -1. }, if i & 2 != 0 { 1. } else { -1. });
                let (cx, cz) = (if i & 1 != 0 { X } else { x }, if i & 2 != 0 { Z } else { z });
                let mut c = [[0.; 9]; 4];
                for k in 0..4 {
                    let e = k == 1 || k == 2;
                    let p = [
                        if e { cx } else { cx - sx * b },
                        if k >= 2 { Y } else { y },
                        if e { cz - sz * b } else { cz },
                    ];
                    c[k] = [
                        p[0],
                        p[1],
                        p[2],
                        sx * 0.70710677,
                        0.,
                        sz * 0.70710677,
                        uv(&p, if e { 2 } else { 0 }),
                        uv(&p, 1),
                        side as f32,
                    ];
                }
                self.quad(&c);
            }
        }
    }
    fn add(&mut self, x: f32, y: f32, nx: f32, ny: f32, m: i32, start: bool) {
        self.pr[self.np] = Pt {
            x,
            y,
            nx,
            ny,
            m,
            start,
            v: 0.,
        };
        self.np += 1;
    }
    fn line(&mut self, x: f32, y: f32, X: f32, Y: f32, m: i32) {
        let dx = X - x;
        let dy = Y - y;
        let l = sqr(dx * dx + dy * dy);
        self.add(x, y, -dy / l, dx / l, m, true);
        self.add(X, Y, -dy / l, dx / l, m, false);
    }
    // Positive sign points into the vault, negative out of a pipe.
    fn arc(
        &mut self,
        x: f32,
        y: f32,
        rx: f32,
        ry: f32,
        a0: f32,
        a1: f32,
        n: i32,
        m: i32,
        sign: f32,
    ) {
        for i in 0..=n {
            let a = a0 + (a1 - a0) * i as f32 / n as f32;
            let (c, s) = (cs(a), sn(a));
            let (nx, ny) = (-ry * c, -rx * s);
            let l = sqr(nx * nx + ny * ny) * sign;
            self.add(x + rx * c, y + ry * s, nx / l, ny / l, m, i == 0);
        }
    }
    // Fit whole tiles across each smooth strip. Offset ribs also need end caps.
    fn sweep(&mut self, z0: f32, z1: f32, d: f32) {
        let mut i = 0;
        while i < self.np {
            let mut j = i + 1;
            let mut len = 0.;
            while j < self.np && !self.pr[j].start {
                len += dist(self.pr[j - 1], self.pr[j]);
                self.pr[j].v = len;
                j += 1;
            }
            let scale = mx(1., flo(len * 0.5 + 0.5)) / len;
            for q in i..j {
                self.pr[q].v *= scale;
            }
            i = j;
        }
        for i in 1..self.np {
            if self.pr[i].start {
                continue;
            }
            let m = self.pr[i - 1].m as f32;
            for face in 0..if d == 0. { 1 } else { 3 } {
                let mut c = [[0.; 9]; 4];
                for k in 0..4 {
                    let p = self.pr[i - 1 + (k == 1 || k == 2) as usize];
                    let o = if face == 0 || k >= 2 { d } else { 0. };
                    let x = p.x + p.nx * o;
                    let y = p.y + p.ny * o;
                    c[k] = if face == 0 {
                        let z = if k < 2 { z0 } else { z1 };
                        [x, y, z, p.nx, p.ny, 0., z * 0.5, p.v, m]
                    } else {
                        [
                            x,
                            y,
                            if face == 1 { z0 } else { z1 },
                            0.,
                            0.,
                            if face == 1 { -1. } else { 1. },
                            x * 0.5,
                            y * 0.5,
                            m,
                        ]
                    };
                }
                self.quad(&c);
            }
        }
    }
    // A short sleeve around an existing pipe. The pipe closes the inside;
    // annular end faces join its radius to the larger outer profile.
    fn pipe_collar(&mut self, x: f32, y: f32, r: f32, z0: f32, z1: f32, m: i32) {
        let outer = r + 0.02;
        self.np = 0;
        self.arc(x, y, outer, outer, PI / 2., PI * 2.5, 10, m, -1.);
        self.sweep(z0, z1, 0.);
        // The support closes the end at z0; cap only the exposed end.
        for i in 0..10 {
            let a0 = PI / 2. + PI * 2. * i as f32 / 10.;
            let a1 = PI / 2. + PI * 2. * (i + 1) as f32 / 10.;
            let (c0, s0) = (cs(a0), sn(a0));
            let (c1, s1) = (cs(a1), sn(a1));
            let point = |radius: f32, c: f32, s: f32| {
                let px = x + radius * c;
                let py = y + radius * s;
                [px, py, z1, 0., 0., 1., px * 0.5, py * 0.5, m as f32]
            };
            self.quad(&[
                point(r, c0, s0),
                point(outer, c0, s0),
                point(outer, c1, s1),
                point(r, c1, s1),
            ]);
        }
    }
    fn upper(&mut self, m: i32, strip: i32) {
        let h = if strip != 0 { 1.12 } else { 1. };
        self.line(RW, h, RW, WH, m);
        self.arc(0., WH, RW, VH, 0., PI * 0.485, 12, m, 1.);
        self.arc(
            0.,
            WH,
            RW,
            VH,
            PI * 0.485,
            PI * 0.515,
            1,
            if strip != 0 { 7 } else { m },
            1.,
        );
        self.arc(0., WH, RW, VH, PI * 0.515, PI, 12, m, 1.);
        self.line(-RW, WH, -RW, h, m);
    }
    // Wall-local depth grows into the room. Sink the backs into the wall
    // and overlap the stepped rails so no exposed faces share a plane.
    fn service_panel(&mut self, wall: f32, z: f32, fins: i32) {
        let mut part = |depth: f32, y: f32, dz: f32, h: f32, half: f32, mat: i32| {
            let front = wall * (RW - depth);
            let back = wall * (RW + 0.02);
            self.cuboid(
                mn(front, back), y, z + dz - half,
                mx(front, back), y + h, z + dz + half,
                mat, mat, mat, 0,
            );
        };
        part(0.04, 1.35, 0., 0.62, 0.42, 2); // recessed plate
        for y in [1.32, 1.92] {
            part(0.18, y, 0., 0.08, 0.48, 2);
        }
        for dz in [-0.42, 0.42] {
            part(0.15, 1.38, dz, 0.56, 0.04, 2);
        }
        let pitch = 0.52 / fins as f32;
        for i in 0..fins {
            let y = 1.4 + (i as f32 + 0.3) * pitch;
            part(0.12, y, 0., 0.4 * pitch, 0.39, 3);
        }
    }

    // Draw objects first so depth testing skips hidden shell fragments.
    fn rebuild(&mut self) {
        self.nv = 0;
        self.nfeet = 0;
        self.nsolid = 0;
        self.npl = 0;
        self.build();
        self.bake_contact();
    }

    fn crate_box(&mut self, id: usize, x: f32, y: f32, z: f32, X: f32, Y: f32, Z: f32, flags: i32) {
        let start = self.nv;
        if self.destroyed & (1 << id) == 0 {
            self.cuboid(x, y, z, X, Y, Z, 5, -1, 5, flags);
        }
        self.cargo[id] = (start, self.nv);
    }

    fn service_bay(&mut self) {
        // Bulkhead, jambs and guide lights, visible from both sides.
        for side in [-1., 1.] {
            let span = |a: f32, b: f32| if side > 0. { (a, b) } else { (-b, -a) };
            let (x, X) = span(1.9, RW);
            self.cuboid(x, 0., -12.4, X, 6.3, -RZ, 1, -1, -1, SOLID);
            let (x, X) = span(1.5, 1.9);
            self.cuboid(x, 0., -12.55, X, 4.1, -11.85, 2, -1, 2, SOLID | REST);
            let (x, X) = span(1.62, 1.78);
            self.cuboid(x, 0.4, -12.57, X, 3.3, -11.83, 7, 7, 7, FIT);
            let (x, X) = span(4., 4.2);
            self.cuboid(x, 0., -21., X, 4.6, -12.4, 1, -1, -1, SOLID);
            let (x, X) = span(3.75, 4.);
            for z in [-19., -15.] {
                self.cuboid(x, 0., z, X, 4.6, z + 0.35, 2, -1, -1, SOLID);
            }
        }
        self.cuboid(-1.9, 4.1, -12.4, 1.9, 6.3, -RZ, 1, -1, -1, 0);
        self.cuboid(-1.9, 3.7, -12.55, 1.9, 4.1, -11.85, 2, 2, -1, 0);
        // Layer 6 tags the moving slab for both vertex shaders.
        self.cuboid(-1.5, 0., DOOR_BACK, 1.5, 3.7, DOOR_FRONT, 6, 6, 6, FIT);
        self.cuboid(-4., -0.1, -21., 4., 0., -RZ, -1, -1, 0, 0);
        self.cuboid(-4., 4.6, -21., 4., 4.7, -12.4, -1, 2, -1, 0);
        self.cuboid(-4., 0., -21.2, 4., 4.6, -21., 1, -1, -1, 0);
        self.cuboid(-0.7, 4.4, -17.35, 0.7, 4.6, -16.65, 2, 4, -1, FIT);
        self.cuboid(-2.8, 2.8, -21., 2.8, 3., -20.95, 7, 7, 7, FIT);
        let cargo = FIT | SOLID | BV;
        self.crate_box(0, -3.3, 0., -20., -2., 1.3, -18.7, cargo);
        self.crate_box(1, -3.2, 1.3, -19.9, -2.1, 2.4, -18.8, FIT | BV);
        self.crate_box(2, 1.6, 0., -17., 3., 1.4, -15.6, cargo);
    }

    fn build(&mut self) {
        for i in -1..=1 {
            // ribs on buttresses
            let z = i as f32 * 8.;
            self.np = 0;
            self.upper(2, 0);
            self.sweep(z - 0.3, z + 0.3, 0.35);
            self.cuboid(
                FW - 0.4,
                0.,
                z - 0.3,
                RW,
                1.2,
                z + 0.3,
                2,
                -1,
                2,
                SOLID | REST | BV2,
            );
            self.cuboid(
                -RW,
                0.,
                z - 0.3,
                -FW + 0.4,
                1.2,
                z + 0.3,
                2,
                -1,
                2,
                SOLID | REST | BV2,
            );
            self.foot(RW - 0.35, 1.2, z - 0.3, RW, 1.2, z + 0.3); // the rib, on the buttress
            self.foot(-RW, 1.2, z - 0.3, -RW + 0.35, 1.2, z + 0.3);
        }
        for i in 0..4 {
            // light fixtures, hung from the vault
            let [x, _, z] = lpos(i);
            self.cuboid(x - 0.7, 4.4, z - 0.35, x + 0.7, 4.5, z + 0.35, 2, 4, 2, FIT);
            self.cuboid(
                x - 0.6,
                4.5,
                z - 0.03,
                x - 0.54,
                6.3,
                z + 0.03,
                2,
                -1,
                -1,
                0,
            );
            self.cuboid(
                x + 0.54,
                4.5,
                z - 0.03,
                x + 0.6,
                6.3,
                z + 0.03,
                2,
                -1,
                -1,
                0,
            );
        }
        for c in [-3., 3.] {
            // Ladder cable trays above each row of lights: two side rails,
            // rungs every 30 cm, three cables, and trapezes every 4 m that
            // share the fixtures' hangers or hang from the vault and ribs.
            for s in [-1., 1.] {
                let r = c + s * 0.4;
                self.cuboid(mn(r, r + s * 0.03), 4.95, -11.85, mx(r, r + s * 0.03), 5.07, 11.85, 3, 3, 3, 0);
            }
            for i in 0..79 {
                let z = i as f32 * 0.3 - 11.7;
                self.cuboid(c - 0.4, 4.95, z - 0.015, c + 0.4, 4.98, z + 0.015, 3, 3, -1, 0);
            }
            for i in 0..3 {
                let r = 0.022 + 0.008 * i as f32;
                self.np = 0;
                self.arc(c - 0.2 + 0.17 * i as f32, 4.98 + r, r, r, PI / 2., PI * 2.5, 6, 2, -1.);
                self.sweep(-11.85, 11.85, 0.);
            }
            for i in 0..5 {
                let z = i as f32 * 4. - 8.;
                self.cuboid(c - 0.6, 4.9, z - 0.03, c + 0.6, 4.95, z + 0.03, 2, 2, 2, 0);
                if i & 1 == 0 {
                    for s in [-1., 1.] {
                        let r = c + s * 0.57;
                        self.cuboid(r - 0.012, 4.95, z - 0.012, r + 0.012, 6.3, z + 0.012, 2, -1, -1, 0);
                    }
                }
            }
        }
        // Above the strip and outside the walkable deck. No floor contacts.
        self.service_panel(1., 4., 5);
        self.service_panel(-1., -4., 3);
        let pipes = [
            [5.62, 2.95, 0.2],
            [5.66, 2.45, 0.12],
            [5.55, 3.5, 0.14],
            [-5.6, 2.8, 0.16],
            [-5.58, 3.3, 0.16],
            [-5.2, 0.55, 0.18],
        ];
        for p in pipes {
            self.np = 0;
            self.arc(p[0], p[1], p[2], p[2], PI / 2., PI * 2.5, 10, 3, -1.); // v = 0 on top
            self.sweep(-RZ, RZ, 0.);
        }
        for i in 0..6 {
            // pipe brackets, between the ribs
            let z = i as f32 * 4. - 10.;
            self.cuboid(5.3, 2.2, z - 0.05, RW, 3.75, z + 0.05, 2, 2, 2, 0);
            if i & 1 == 1 {
                // Selected supports for the large positive-X pipe. The collar
                // sits just beyond the bracket edge, where it stays visible.
                self.pipe_collar(5.62, 2.95, 0.2, z + 0.05, z + 0.11, 3);
                // Paired bolt heads sit on the bracket's exposed x=5.3 face.
                for y in [2.3, 3.65] {
                    self.cuboid(5.25, y - 0.04, z - 0.04, 5.34, y + 0.04, z + 0.04, 2, 2, 2, 0);
                }
            }
            self.cuboid(-RW, 2.55, z - 0.05, -5.3, 3.55, z + 0.05, 2, 2, 2, 0);
            self.cuboid(-5.35, 0., z - 0.05, -5.05, 0.4, z + 0.05, 2, -1, 2, 0);
        }
        // Sealed door behind spawn.
        self.cuboid(-1.9, 0., 11.85, 1.9, 4.1, RZ, 2, -1, 2, REST);
        self.cuboid(-1.5, 0., 11.75, 1.5, 3.7, RZ, 2, -1, 2, FIT | REST);
        self.cuboid(-0.7, 4.25, 11.92, 0.7, 4.4, RZ, 7, 7, 7, FIT);
        self.service_bay();
        let k = FIT | SOLID | REST | BV;
        self.crate_box(3, 2., 0., -7., 3.2, 1.2, -5.8, k); // cargo
        self.crate_box(4, -4., 0., 6., -2.8, 1.2, 7.2, k);
        self.crate_box(5, -3.85, 1.2, 6.15, -2.95, 2.1, 7.05, FIT | REST | BV);
        self.crate_box(6, 3.3, 0., 8.6, 4.3, 1., 9.6, k);

        // The corridor shell, counter-clockwise seen from +z, so normals point in.
        self.np = 0;
        self.line(-FW, 0., FW, 0., 0);
        self.line(FW, 0., RW, 1., 2);
        self.line(RW, 1., RW, 1.12, 7);
        self.upper(1, 1);
        self.line(-RW, 1.12, -RW, 1., 7);
        self.line(-RW, 1., -FW, 0., 2);
        self.sweep(-RZ, RZ, 0.);

        for i in 1..self.np {
            let (a, b) = (self.pr[i - 1], self.pr[i]);
            if b.start {
                continue;
            }
            // Only the spawn end is capped. The bay has a framed opening.
            let vertex = |x: f32, y: f32| [x, y, RZ, 0., 0., -1., x * 0.5, y * 0.5, 1.];
            let centre = vertex(0., 2.5);
            self.quad(&[vertex(a.x, a.y), vertex(b.x, b.y), centre, centre]);
            let l = dist(a, b);
            if l < 1e-3 {
                continue;
            }
            // Plane point, inward normal, material and segment length for the bake.
            self.pl[self.npl] = [a.x, a.y, -(b.y - a.y) / l, (b.x - a.x) / l, a.m as f32, l];
            self.npl += 1;
        }
    }
    // ---------------------------------------------------------------- contact map
    //
    // Contact darkening, baked top-down over the corridor in 5 cm texels (texel
    // edges fall on the footprints' edges, which are on a 5 cm grid). room.frag
    // darkens the bounce light within 20 cm of a contact:
    //   r: signed distance to the nearest foot standing on the floor or to the
    //      base of a wall, negative inside: for faces turned up at the floor
    //   g: the same for feet standing on a box (a stacked crate, a rib): for faces
    //      turned up above the floor. A box's own top is inside its foot: unshaded.
    //   b: height of the surface there, in cm: for the other faces, which room.frag
    //      samples 5 cm out along the normal, onto the surface they stand on.
    // Signed distances (the union's is the minimum) interpolate through 0 exactly
    // at an edge, so the linear filter adds no halo.
    fn bake_contact(&mut self) {
        for i in 0..CW * CH {
            let x = ((i % CW) as f32 + 0.5) * 0.05 - 6.4;
            let z = ((i / CW) as f32 + 0.5) * 0.05 - 12.8;
            let mut d = [mn(FW - ab(x), RZ - ab(z)), 9.];
            let mut top = 0.;
            for f in &self.feet[..self.nfeet] {
                let dx = mx(f[0] - x, x - f[3]);
                let dz = mx(f[2] - z, z - f[5]);
                let e = mx(dx, dz);
                let k = (f[1] > 0.) as usize;
                d[k] = mn(
                    d[k],
                    if e < 0. {
                        top = mx(top, f[4]);
                        e
                    } else {
                        sqr(mx(dx, 0.) * mx(dx, 0.) + mx(dz, 0.) * mx(dz, 0.))
                    },
                );
            }
            let encode = |v: f32| (sat((v + 0.32) / 0.64) * 255. + 0.5) as u8;
            // Keep the low byte of centimetres, including door heights above 255.
            self.contact[i] = [
                encode(d[0]),
                encode(d[1]),
                (top * 100. + 0.5) as u32 as u8,
                255,
            ];
        }
    }
}
const CW: usize = 256;
const CH: usize = 512;
// ---------------------------------------------------------------- bounce light
//
// An irradiance volume: a grid of probes, each storing the light that arrives
// from all directions as linear spherical harmonics, per colour channel: a
// constant and a gradient, so the cosine-weighted light from direction n is
// a + b.n. room.frag blends the eight probes around a point (one trilinear
// lookup per channel) and evaluates them for the normal and the reflection.
// The bake casts rays from each probe to the corridor's walls, which are
// convex, so a ray's hit is the nearest of the shell's planes. What a wall
// sends back is its material's mean colour times the light arriving there:
// direct light from the panels, and (after the first pass) the bounce light
// of the previous pass. Small objects are left out of the bake.
const GX: usize = 9;
const GY: usize = 6;
const GZ: usize = 13;
const RAYS: usize = 128;
type Grid = [[[[f32; 4]; 3 * GX]; GY]; GZ];
type Vec3 = [f32; 3];
const ORG: Vec3 = [-6., 0.3, -12.];
const STP: Vec3 = [1.5, 1.18, 2.];
const LI: f32 = 12.;
const RADIUS: f32 = 12.;

// Bake the steady output. Only the live light and diffuser flicker.
fn steady(i: usize) -> f32 {
    LI * [1., 0.75, 1., 0.55, 1.][i]
}

#[inline(never)]
fn lpos(i: usize) -> Vec3 {
    if i == 4 { return [0., 4.38, -17.]; }
    [
        if i & 1 != 0 { 3. } else { -3. },
        4.38,
        if i & 2 != 0 { 4. } else { -4. },
    ]
}
// Cool white, warm service, warning amber, machinery cyan, emergency red.
const LRGB: [Vec3; 5] = [
    [0.672, 0.807, 1.],
    [1., 0.672, 0.366],
    [1., 0.254, 0.018],
    [0.054, 0.701, 0.644],
    [1., 0.03, 0.014],
];
const TINT: [usize; 5] = [0, 0, 0, 0, 1];
fn lcol(i: usize) -> &'static Vec3 {
    &LRGB[TINT[i]]
}

// Add panel light as in room.frag, without shadows.
fn direct(h: &Vec3, n: &Vec3, out: &mut Vec3) {
    for i in 0..4 {
        let mut l = lpos(i);
        let mut d2 = 0.;
        for k in 0..3 {
            l[k] -= h[k];
            d2 += l[k] * l[k];
        }
        let r = d2 / (RADIUS * RADIUS);
        let d = sqr(d2);
        let mut nl = 0.;
        for k in 0..3 {
            nl += n[k] * l[k] / d;
        }
        let w = sat(1. - r * r);
        let s = steady(i) * w * w / (d2 + 1.) * mx(l[1] / d, 0.) * mx(nl, 0.);
        for j in 0..3 {
            out[j] += s * lcol(i)[j];
        }
    }
}

// Trilinear interpolation of the previous pass.
fn cube(prev: &Grid, p: &Vec3, n: &Vec3, out: &mut Vec3) {
    let mut g = [0.; 3];
    let mut base = [0; 3];
    for k in 0..3 {
        g[k] = mx(
            0.,
            mn((p[k] - ORG[k]) / STP[k], [GX, GY, GZ][k] as f32 - 1.001),
        );
        base[k] = g[k] as usize;
        g[k] -= base[k] as f32;
    }
    for c in 0usize..8 {
        let mut w = 1.;
        let mut q = [0; 3];
        for k in 0..3 {
            let b = c >> k & 1;
            w *= if b != 0 { g[k] } else { 1. - g[k] };
            q[k] = base[k] + b;
        }
        for j in 0..3 {
            let t = &prev[q[2]][q[1]][j * GX + q[0]];
            out[j] += w * (t[0] + t[1] * n[0] + t[2] * n[1] + t[3] * n[2]);
        }
    }
}

impl State {
    fn gather(&mut self, bounce: bool) {
        for iz in 0..GZ {
            for iy in 0..GY {
                for ix in 0..GX {
                    // Keep probes half a metre inside to avoid over-weighting a nearby light strip.
                    let mut p = [
                        ORG[0] + ix as f32 * STP[0],
                        ORG[1] + iy as f32 * STP[1],
                        ORG[2] + iz as f32 * STP[2],
                    ];
                    for _ in 0..2 {
                        for P in &self.pl[..self.npl] {
                            let e = (p[0] - P[0]) * P[2] + (p[1] - P[1]) * P[3];
                            if e < 0.5 {
                                p[0] += P[2] * (0.5 - e);
                                p[1] += P[3] * (0.5 - e);
                            }
                        }
                    }
                    p[2] = mx(-RZ + 0.5, mn(RZ - 0.5, p[2]));
                    let mut acc = [[0.; 4]; 3];
                    for r in 0..RAYS {
                        // Fibonacci sphere
                        let y = 1. - (2. * r as f32 + 1.) / RAYS as f32;
                        let s = sqr(1. - y * y);
                        let ph = r as f32 * 2.39996;
                        let d = [cs(ph) * s, y, sn(ph) * s];
                        let mut t = if d[2] == 0. {
                            99.
                        } else {
                            (if d[2] > 0. { RZ } else { -RZ } - p[2]) / d[2]
                        };
                        let mut n = [0., 0., if d[2] > 0. { -1. } else { 1. }];
                        let mut m = 1;
                        for P in &self.pl[..self.npl] {
                            let dn = d[0] * P[2] + d[1] * P[3];
                            if dn > -1e-6 {
                                continue;
                            }
                            let tj = ((p[0] - P[0]) * P[2] + (p[1] - P[1]) * P[3]) / -dn;
                            // Break ties between coplanar strips by checking which contains the hit.
                            let s =
                                (p[0] + d[0] * tj - P[0]) * P[3] - (p[1] + d[1] * tj - P[1]) * P[2];
                            if tj < t - 1e-4 || (tj < t + 1e-4 && s >= 0. && s <= P[5]) {
                                t = tj;
                                n = [P[2], P[3], 0.];
                                m = P[4] as usize;
                            }
                        }
                        let mut h = [0.; 3];
                        let mut e = [0.; 3];
                        for k in 0..3 {
                            h[k] = p[k] + d[k] * t;
                        }
                        direct(&h, &n, &mut e);
                        if bounce {
                            cube(&self.prev, &h, &n, &mut e);
                        }
                        for j in 0..3 {
                            let L = self.mean[m][j] * e[j] + self.mean[m][3 + j];
                            acc[j][0] += L;
                            for a in 0..3 {
                                acc[j][a + 1] += L * d[a];
                            }
                        }
                    }
                    // Limit the gradient so irradiance cannot go negative.
                    for j in 0..3 {
                        let a = &mut acc[j];
                        let mut b = 0.;
                        for k in 1..4 {
                            a[k] *= 2.;
                            b += a[k] * a[k];
                        }
                        b = mn(1., a[0] / mx(sqr(b), 1e-9));
                        for k in 0..4 {
                            self.probe[iz][iy][j * GX + ix][k] =
                                a[k] * (if k != 0 { b } else { 1. }) / RAYS as f32;
                        }
                    }
                }
            }
        }
    }
}

impl State {
    fn under_door(&self) -> bool {
        self.pos[1] > DOOR_BACK - PLAYER_RADIUS && self.pos[1] < DOOR_FRONT + PLAYER_RADIUS
    }

    fn in_reach(&self) -> bool {
        ab(self.pos[0]) < 1.9 && ab(self.pos[1] + 12.2) < 2.5 && !self.under_door()
    }

    // Resolve one axis at a time against the room and expanded rectangles.
    fn move_axis(&mut self, axis: usize, d: f32, low: f32, high: f32) {
        const R: f32 = PLAYER_RADIUS;
        self.pos[axis] = mx(low + R, mn(high - R, self.pos[axis] + d));
        for s in &self.solid[..self.nsolid] {
            let [x, z] = self.pos;
            if x > s[0] - R && x < s[2] + R && z > s[1] - R && z < s[3] + R {
                self.pos[axis] = if d > 0. { s[axis] - R } else { s[axis + 2] + R };
            }
        }
    }
    fn row(&mut self, r: usize, x: f32, y: f32, z: f32, w: f32) {
        self.fr[r] = x;
        self.fr[4 + r] = y;
        self.fr[8 + r] = z;
        self.fr[12 + r] = w;
    }
}

// Intersect the crosshair with the same triangles the player sees. In clip
// space the aim ray has x=y=0, so signed edge areas give barycentric weights
// without dividing by depth (even for triangles crossing the eye plane).
#[unsafe(no_mangle)]
pub extern "C" fn shoot(power: f32) -> usize {
    // SAFETY: single-threaded, non-reentrant wasm instance.
    let s = unsafe { &mut *(&raw mut STATE) };
    let f = &s.fr;
    let mut nearest = 60.;
    let mut hit = s.nv;
    for i in (0..s.nv).step_by(3) {
        let project = |j: usize| {
            let v = &s.verts[i + j];
            let y = v[1] + if v[8] == 6. { f[60] } else { 0. };
            let row = |r: usize| f[r] * v[0] + f[r + 4] * y + f[r + 8] * v[2] + f[r + 12];
            [row(0), row(1), row(3)]
        };
        let (a, b, c) = (project(0), project(1), project(2));
        let edge = |p: Vec3, q: Vec3| p[0] * q[1] - p[1] * q[0];
        let (u, v, w) = (edge(b, c), edge(c, a), edge(a, b));
        if u >= 0. && v >= 0. && w >= 0. && u + v + w > 0. {
            let depth = (u * a[2] + v * b[2] + w * c[2]) / (u + v + w);
            if depth >= 0.05 && depth < nearest {
                nearest = depth;
                hit = i;
            }
        }
    }
    for j in 0..3 {
        s.fr[62 + j] = s.fr[16 + j] + nearest * s.fr[4 * j + 3];
    }
    if power < 1. {
        return 0;
    }
    for (id, &(start, end)) in s.cargo.iter().enumerate() {
        if start <= hit && hit < end {
            // A destroyed support takes the box above it with it.
            s.destroyed |= (if id == 0 || id == 4 { 3 } else { 1 }) << id;
            s.rebuild();
            return s.nv;
        }
    }
    0
}

#[unsafe(no_mangle)]
pub extern "C" fn interact() {
    // SAFETY: single-threaded, non-reentrant wasm instance.
    let s = unsafe { &mut *(&raw mut STATE) };
    if s.in_reach() {
        s.opening = !s.opening;
    }
}

// View-projection, eye and time, five lights, door height and action.
#[unsafe(no_mangle)]
pub extern "C" fn frame(
    dt: f32,
    strafe: f32,
    fwd: f32,
    dyaw: f32,
    dpitch: f32,
    aspect: f32,
) -> *const f32 {
    // SAFETY: single-threaded, non-reentrant wasm instance.
    let s = unsafe { &mut *(&raw mut STATE) };
    let dt = mn(dt, 0.1);
    if cfg!(feature = "diagnostics") {
        // Capture interprets the four input axes as an absolute pose.
        s.pos = [strafe, fwd];
        s.yaw = dyaw;
        s.pitch = dpitch;
        s.time = 0.;
    } else {
        s.time += dt;
        s.yaw += dyaw;
        s.pitch = mx(-1.5, mn(1.5, s.pitch - dpitch));
    }
    let (sy, cy, sp, cp) = (sn(s.yaw), cs(s.yaw), sn(s.pitch), cs(s.pitch));
    if !cfg!(feature = "diagnostics") {
        let l = strafe * strafe + fwd * fwd;
        let k = 4.5 * dt / if l > 1. { sqr(l) } else { 1. };
        // Reverse if someone enters the closing door's travel.
        if s.under_door() {
            s.opening = true;
        }
        s.lift = sat(s.lift + if s.opening { dt * 1.5 } else { -dt * 1.5 });
        s.move_axis(0, (cy * strafe + sy * fwd) * k, -FW, FW);
        let (low, high) = if s.lift < 0.55 {
            if s.pos[1] > -12.2 {
                (DOOR_FRONT, RZ - 0.25)
            } else {
                (BAY_END, DOOR_BACK)
            }
        } else {
            (BAY_END, RZ - 0.25)
        };
        s.move_axis(1, (sy * strafe - cy * fwd) * k, low, high);
    }
    let [ex, ez] = s.pos;
    let ey = 1.65;
    let (fx, fy, fz) = (sy * cp, sp, -cy * cp);
    let (rx, rz) = (cy, sy);
    let (ux, uy, uz) = (-sy * sp, cp, cy * sp);
    let (f, n, far) = (1.43, 0.05, 60.);
    let (fa, fb) = if aspect < 1. {
        (f, f * aspect)
    } else {
        (f / aspect, f)
    };
    let A = (far + n) / (n - far);
    let Bz = 2. * far * n / (n - far);
    s.row(0, rx * fa, 0., rz * fa, -(rx * ex + rz * ez) * fa);
    s.row(
        1,
        ux * fb,
        uy * fb,
        uz * fb,
        -(ux * ex + uy * ey + uz * ez) * fb,
    );
    let dot = fx * ex + fy * ey + fz * ez;
    s.row(2, -fx * A, -fy * A, -fz * A, dot * A + Bz);
    s.row(3, fx, fy, fz, -dot);
    let t = s.time;
    s.fr[60] = smooth(s.lift) * 3.7;
    s.fr[61] = if !s.in_reach() { 0. } else if s.opening { -1. } else { 1. };
    let fr = &mut s.fr;
    fr[16] = ex;
    fr[17] = ey;
    fr[18] = ez;
    fr[19] = t;
    for i in 0..5 {
        let p = lpos(i);
        fr[23 + i * 4] = RADIUS;
        // A failing tube goes dark in bursts, panel and light together.
        let b = if i == 3 && rnd((t * 1.5) as i32, 1, 5) > 0.6 && rnd((t * 15.) as i32, 0, 5) > 0.5
        {
            0.
        } else {
            1.
        };
        for j in 0..3 {
            fr[20 + i * 4 + j] = p[j];
            fr[40 + i * 4 + j] = lcol(i)[j];
        }
        fr[43 + i * 4] = steady(i) * b;
    }
    fr.as_ptr()
}
