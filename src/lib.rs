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

mod gameplay;
mod geometry;
mod lighting;
#[allow(dead_code)]
mod layout;
mod materials;
mod math;
mod world;

use geometry::*;
use lighting::*;
use layout::*;
use materials::*;
use math::*;
use world::*;

// Keep static storage zeroed so the linker can omit the large buffers.
// An initial value for even one field would put the whole struct in the file.
struct State {
    verts: [[f32; VERTEX_STRIDE]; 32768], // position, normal, UV, material layer
    solid: [[f32; 4]; 32],    // collision rectangles (x0, z0, x1, z1)
    feet: [[f32; 6]; 32],     // contact footprints (low xyz, high xyz)
    pr: [Pt; 64],
    pl: [[f32; 6]; 48],
    contact: [Texel; CW * CH],
    pos: [f32; 2],
    fr: [f32; FRAME_LEN],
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
    verts: [[0.; VERTEX_STRIDE]; 32768],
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
    fr: [0.; FRAME_LEN],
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
        match i as usize {
            PTR_ALBEDO => (&raw mut (*s).albedo).cast(),
            PTR_NORMALS => (&raw mut (*s).normals).cast(),
            PTR_VERTICES => (&raw mut (*s).verts).cast(),
            PTR_FRAME => (&raw mut (*s).fr).cast(),
            PTR_PROBES => (&raw mut (*s).probe).cast(),
            PTR_DETAIL => (&raw mut (*s).detail).cast(),
            #[cfg(feature = "diagnostics")]
            PTR_HEIGHT => (&raw mut (*s).height).cast(),
            // Unknown selectors historically alias contact, including height in production.
            PTR_CONTACT => (&raw mut (*s).contact).cast(),
            _ => (&raw mut (*s).contact).cast(),
        }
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
            let y = v[1] + if v[8] == 6. { f[DOOR_HEIGHT] } else { 0. };
            let row = |r: usize| {
                let k = FRAME_VIEW_START + r;
                f[k] * v[0] + f[k + FRAME_ROW_STRIDE] * y
                    + f[k + 2 * FRAME_ROW_STRIDE] * v[2] + f[k + 3 * FRAME_ROW_STRIDE]
            };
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
    for j in 0..(HIT_Z - HIT_X + 1) {
        s.fr[HIT_X + j] = s.fr[FRAME_EYE_START + j] + nearest * s.fr[FRAME_VIEW_START + FRAME_ROW_STRIDE * j + 3];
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
    s.fr[DOOR_HEIGHT] = smooth(s.lift) * 3.7;
    s.fr[DOOR_ACTION] = if !s.in_reach() {
        0.
    } else if s.opening {
        -1.
    } else {
        1.
    };
    let fr = &mut s.fr;
    fr[FRAME_EYE_START] = ex;
    fr[FRAME_EYE_START + 1] = ey;
    fr[FRAME_EYE_START + 2] = ez;
    fr[FRAME_EYE_START + 3] = t;
    // Two equal banks of vec4s: position/radius, then color/intensity.
    const BANK: usize = FRAME_LIGHTS_LEN / 2;
    for i in 0..BANK / FRAME_ROW_STRIDE {
        let pos = FRAME_LIGHTS_START + i * FRAME_ROW_STRIDE;
        let color = pos + BANK;
        let p = lpos(i);
        fr[pos + 3] = RADIUS;
        // A failing tube goes dark in bursts, panel and light together.
        let b = if i == 3 && rnd((t * 1.5) as i32, 1, 5) > 0.6 && rnd((t * 15.) as i32, 0, 5) > 0.5
        {
            0.
        } else {
            1.
        };
        for j in 0..3 {
            fr[pos + j] = p[j];
            fr[color + j] = lcol(i)[j];
        }
        fr[color + 3] = steady(i) * b;
    }
    fr.as_ptr()
}
