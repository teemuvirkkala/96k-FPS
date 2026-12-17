// 96k-fps prototype: generates one lit room and moves the camera through it.
//
// Compiled to WebAssembly with clang and no C library. Everything the GPU needs
// (textures, vertices, camera matrix, lights) is generated here into static
// buffers; the JavaScript loader only uploads and draws them.
//
// All generation uses integer hashing and our own sin/cos, never JavaScript's
// Math functions, so every browser produces the same bytes (see ADR-0004).

typedef unsigned char u8;
typedef unsigned int u32;
#define EXPORT(name) __attribute__((export_name(#name)))

// ---------------------------------------------------------------- maths

#define PI 3.14159265f
static float flo(float x) { return __builtin_floorf(x); }
static float fra(float x) { return x - flo(x); }
static float ab(float x) { return __builtin_fabsf(x); }
static float sqr(float x) { return __builtin_sqrtf(x); }
static float mn(float a, float b) { return a < b ? a : b; }
static float mx(float a, float b) { return a > b ? a : b; }
static float sat(float x) { return x < 0 ? 0 : x > 1 ? 1 : x; }
static float lerp(float a, float b, float t) { return a + (b - a) * t; }
static float smooth(float t) { return t * t * (3 - 2 * t); }

// sin(x) to about 0.1% with a refined parabola (Bhaskara-style).
static float sn(float x) {
  x *= 1 / (2 * PI);
  x -= flo(x + .5f);  // x in [-0.5, 0.5)
  float y = 8 * x - 16 * x * ab(x);
  return y + .225f * (y * ab(y) - y);
}
static float cs(float x) { return sn(x + PI / 2); }

static u32 hash(u32 x) {
  x ^= x >> 16; x *= 0x7feb352du;
  x ^= x >> 15; x *= 0x846ca68bu;
  return x ^ (x >> 16);
}
// Random value in [0, 1) for integer lattice point (x, y) and seed s.
static float rnd(int x, int y, u32 s) {
  return hash((u32)x * 0x9e3779b1u ^ hash((u32)y + s * 0x85ebca6bu)) * (1.f / 4294967296.f);
}
static int wrap(int i, int n) { return ((i % n) + n) % n; }

// ---------------------------------------------------------------- textures
//
// Each material is a small register program (see the opcode list below).
// Eight float registers hold one tileable 256x256 grayscale layer each.
// COLOR/PAINT/SHADE build the colour; GLOSS, METAL, EMIT and NORMAL fill the rest.
// Output per material: albedo RGBA8 (sRGB colour + gloss) and
// normal RGBA8 (tangent-space normal x and y + metalness + emission).
// The shader rebuilds the normal's z from x and y.

#define TS 256
#define TP (TS * TS)
#define NMAT 6

static u8 albedo[NMAT * TP * 4];
static u8 normals[NMAT * TP * 4];
static float reg[8][TP];
static float col[TP * 3];

enum { END, NOISE, CELLS, BRICK, ADD, MUL, MIX, SB, COLOR, PAINT, SHADE, GLOSS, EMIT, NORMAL, METAL };
// Signed byte parameters for SB: scale in 1/16 steps, bias in 1/64 steps.
#define S(x) (u8)(int)((x) * 16)
#define B(x) (u8)(int)((x) * 64)

// Tileable fractal value noise: base period f lattice cells, o octaves.
static float noise(float x, float y, int f, int o, u32 seed) {
  float sum = 0, amp = 1, tot = 0;
  for (int i = 0; i < o; i++, f *= 2, amp *= .5f) {
    float u = x * f, v = y * f;
    int xi = (int)flo(u), yi = (int)flo(v);
    float fx = smooth(u - xi), fy = smooth(v - yi);
    int x0 = wrap(xi, f), y0 = wrap(yi, f), x1 = wrap(xi + 1, f), y1 = wrap(yi + 1, f);
    u32 s = seed + i;
    sum += amp * lerp(lerp(rnd(x0, y0, s), rnd(x1, y0, s), fx),
                      lerp(rnd(x0, y1, s), rnd(x1, y1, s), fx), fy);
    tot += amp;
  }
  return sum / tot;
}

// Tileable Worley noise on an n x n grid.
// mode 0: distance to nearest point, 1: F2 - F1 (cell edges), 2: cell id.
static float cells(float x, float y, int n, int mode, u32 seed) {
  float u = x * n, v = y * n, f1 = 9, f2 = 9, id = 0;
  int cx = (int)flo(u), cy = (int)flo(v);
  for (int j = -1; j <= 1; j++)
    for (int i = -1; i <= 1; i++) {
      int gx = wrap(cx + i, n), gy = wrap(cy + j, n);
      float px = cx + i + rnd(gx, gy, seed), py = cy + j + rnd(gx, gy, seed + 99);
      float d = sqr((px - u) * (px - u) + (py - v) * (py - v));
      if (d < f1) { f2 = f1; f1 = d; id = rnd(gx, gy, seed + 7); }
      else if (d < f2) f2 = d;
    }
  return mode == 0 ? f1 : mode == 1 ? f2 - f1 : id;
}

// Bricks/tiles: c columns, r rows, mortar and bevel in pixels,
// odd rows shifted by shift/256 of a brick. mode 0: shape, 1: brick id.
static float brick(float x, float y, const u8 *p) {
  int c = p[0], r = p[1];
  float u = x * c, v = y * r, row = flo(v);
  u += row * p[4] / 256.f;
  if (p[5]) return rnd(wrap((int)flo(u), c), (int)row, 77);
  float fx = fra(u), fy = fra(v);
  float e = mn(mn(fx, 1 - fx) * TS / c, mn(fy, 1 - fy) * TS / r);
  return sat((e - p[2]) / (p[3] + 1));
}

static const u8 param_count[] = {0, 4, 4, 7, 3, 3, 4, 4, 7, 8, 1, 1, 1, 2, 1};

static void run(int m, const u8 *p) {
  for (int i = 0; i < TP; i++) { col[i * 3] = col[i * 3 + 1] = col[i * 3 + 2] = .5f; }
  u8 *alb = albedo + m * TP * 4, *nrm = normals + m * TP * 4;
  for (int i = 0; i < TP; i++) { alb[i * 4 + 3] = 0; nrm[i * 4 + 2] = nrm[i * 4 + 3] = 0; }
  for (; *p != END; p += param_count[*p] + 1) {
    const u8 *a = p + 1;
    float *d = reg[a[0]], *r1 = reg[a[1] & 7], *r2 = reg[a[2] & 7], *r3 = reg[a[3] & 7];
    for (int i = 0; i < TP; i++) {
      int px = i % TS, py = i / TS;
      float x = (px + .5f) / TS, y = (py + .5f) / TS, *c = col + i * 3;
      switch (*p) {
        case NOISE: d[i] = noise(x, y, a[1], a[2], a[3]); break;
        case CELLS: d[i] = cells(x, y, a[1], a[2], a[3]); break;
        case BRICK: d[i] = brick(x, y, a + 1); break;
        case ADD: d[i] = r1[i] + r2[i]; break;
        case MUL: d[i] = r1[i] * r2[i]; break;
        case MIX: d[i] = lerp(r1[i], r2[i], r3[i]); break;
        case SB: d[i] = sat(r1[i] * (signed char)a[2] / 16.f + (signed char)a[3] / 64.f); break;
        case COLOR:
        case PAINT: {
          const u8 *k = a + (*p == PAINT ? 2 : 1);
          float t = sat(d[i]), mask = *p == PAINT ? sat(r1[i]) : 1;
          for (int j = 0; j < 3; j++) c[j] = lerp(c[j], lerp(k[j], k[j + 3], t) / 255, mask);
          break;
        }
        case SHADE: for (int j = 0; j < 3; j++) c[j] *= d[i]; break;
        case GLOSS: alb[i * 4 + 3] = (u8)(sat(d[i]) * 255); break;
        case EMIT: nrm[i * 4 + 3] = (u8)(sat(d[i]) * 255); break;
        case METAL: nrm[i * 4 + 2] = (u8)(sat(d[i]) * 255); break;
        case NORMAL: {
          float k = a[1] / 8.f;
          float dx = d[py * TS + (px + 1) % TS] - d[py * TS + (px + TS - 1) % TS];
          float dy = d[(py + 1) % TS * TS + px] - d[(py + TS - 1) % TS * TS + px];
          float nx = -dx * k, ny = -dy * k, l = 1 / sqr(nx * nx + ny * ny + 1);
          nrm[i * 4] = (u8)((nx * l * .5f + .5f) * 255);
          nrm[i * 4 + 1] = (u8)((ny * l * .5f + .5f) * 255);
          break;
        }
      }
    }
  }
  for (int i = 0; i < TP * 3; i++) alb[i / 3 * 4 + i % 3] = (u8)(sat(col[i]) * 255);
}

// Material programs. Register use is noted in the comments.
static const u8 materials[] = {
  // 0 floor: 2x2 stone tiles with cracks and dirt
  BRICK, 0, 2, 2, 3, 10, 0, 0,          // r0 tile shape
  BRICK, 1, 2, 2, 3, 10, 0, 1,          // r1 tile id
  NOISE, 2, 8, 5, 3,                    // r2 dirt
  CELLS, 3, 6, 1, 7,                    // r3 cell edges
  SB, 3, 3, S(7.9), B(-.1),             // r3 crack mask
  MUL, 4, 0, 3,                         // r4 height
  COLOR, 1, 70, 74, 80, 118, 120, 126,
  SB, 5, 2, S(-.8), B(1.3), SHADE, 5,   // dirt
  SB, 5, 4, S(.45), B(.55), SHADE, 5,   // dark grout and cracks
  SB, 6, 2, S(-1), B(1), MUL, 6, 6, 4, GLOSS, 6,
  NORMAL, 4, 24, END,

  // 1 walls: offset bricks with grime
  BRICK, 0, 4, 8, 3, 6, 128, 0,         // r0 brick shape
  BRICK, 1, 4, 8, 3, 6, 128, 1,         // r1 brick id
  NOISE, 2, 16, 5, 21,                  // r2 fine roughness
  NOISE, 3, 4, 4, 22,                   // r3 grime
  SB, 4, 2, S(.3), B(-.15), ADD, 4, 4, 0,  // r4 height
  COLOR, 1, 115, 58, 42, 165, 96, 68,
  SB, 5, 0, S(-1), B(1),                // r5 mortar mask
  PAINT, 2, 5, 90, 88, 84, 130, 128, 122,
  SB, 5, 3, S(.9), B(.35), SHADE, 5,
  SB, 6, 0, S(.25), B(0), GLOSS, 6,
  NORMAL, 4, 30, END,

  // 2 metal: ceiling panels and beams with rust
  BRICK, 0, 2, 2, 2, 4, 0, 0,           // r0 panel shape
  CELLS, 1, 10, 0, 31,                  // r1 rust spots
  NOISE, 2, 8, 6, 32,
  MUL, 3, 1, 2, SB, 3, 3, S(-3), B(1.2),  // r3 rust mask
  COLOR, 2, 120, 126, 134, 170, 176, 184,
  PAINT, 2, 3, 80, 42, 22, 150, 78, 36,
  SB, 4, 0, S(.5), B(.5), SHADE, 4,
  SB, 5, 3, S(-.9), B(.95), MUL, 5, 5, 0, GLOSS, 5,
  SB, 5, 3, S(-1), B(1), METAL, 5,       // bare metal, rust is not
  NORMAL, 0, 20, END,

  // 3 concrete: pillars
  NOISE, 0, 4, 7, 41,                   // r0 mottling
  CELLS, 1, 5, 1, 42,
  SB, 2, 1, S(7.9), B(0),               // r2 crack mask
  NOISE, 3, 32, 3, 43,                  // r3 pores
  SB, 4, 3, S(.3), B(.7), MUL, 4, 4, 2,  // r4 height
  COLOR, 0, 100, 100, 96, 152, 150, 142,
  SB, 5, 2, S(.5), B(.5), SHADE, 5,
  SB, 6, 0, S(.3), B(.05), GLOSS, 6,
  NORMAL, 4, 16, END,

  // 4 light panel: bright diffuser in a dark frame
  BRICK, 0, 1, 1, 14, 18, 0, 0,
  COLOR, 0, 50, 52, 56, 255, 246, 226,
  EMIT, 0, SB, 1, 0, S(0), B(.5), GLOSS, 1,
  NORMAL, 0, 12, END,

  // 5 crate: planks in a metal frame
  BRICK, 0, 1, 1, 22, 10, 0, 0,         // r0 inside of the frame
  BRICK, 1, 1, 6, 2, 3, 0, 0,           // r1 planks
  BRICK, 2, 1, 6, 2, 3, 0, 1,           // r2 plank id
  NOISE, 3, 16, 5, 51,
  SB, 5, 0, S(-1), B(1),                // r5 frame mask
  SB, 6, 0, S(0), B(1),                 // r6 constant 1
  SB, 7, 1, S(.7), B(0), MIX, 4, 7, 6, 5,  // r4 height
  COLOR, 2, 104, 70, 38, 150, 104, 58,
  PAINT, 3, 5, 62, 64, 68, 96, 98, 104,
  SB, 7, 3, S(.6), B(.6), SHADE, 7,
  SB, 7, 5, S(.6), B(.1), GLOSS, 7, METAL, 5,  // metal frame
  NORMAL, 4, 35, END,
};

// ---------------------------------------------------------------- geometry
//
// The room is built from boxes. Vertex: position, normal, uv, material layer.

#define MAXV 4096
#define VS 9
static float verts[MAXV * VS];
static int nv;
static float solid[16][4];  // collision rectangles x0, z0, x1, z1
static int nsolid;

enum { INWARD = 1, FIT = 2, SOLID = 4 };

// side/bottom/top are the material of the box's faces, -1 to leave a face out.
static void box(float x0, float y0, float z0, float x1, float y1, float z1,
                int side, int bottom, int top, int flags) {
  float lo[3] = {x0, y0, z0}, hi[3] = {x1, y1, z1};
  if (flags & SOLID) {
    float *s = solid[nsolid++];
    s[0] = x0; s[1] = z0; s[2] = x1; s[3] = z1;
  }
  for (int a = 0; a < 3; a++)
    for (int s = 0; s < 2; s++) {
      int m = a != 1 ? side : s ? top : bottom;
      if (m < 0) continue;
      int flip = s ^ !(flags & INWARD);  // 1 when the normal points to -axis
      int ua = (a + 1) % 3, va = (a + 2) % 3;
      int tu = a == 0 ? 2 : 0, tv = a == 1 ? 2 : 1;  // walls keep v vertical
      float c[4][VS];
      for (int k = 0; k < 4; k++) {
        int q = flip ? (4 - k) & 3 : k;
        float *v = c[k], p[3];
        p[a] = s ? hi[a] : lo[a];
        p[ua] = q == 1 || q == 2 ? hi[ua] : lo[ua];
        p[va] = q >= 2 ? hi[va] : lo[va];
        for (int j = 0; j < 3; j++) { v[j] = p[j]; v[3 + j] = j == a ? (flip ? -1 : 1) : 0; }
        v[6] = flags & FIT ? (p[tu] - lo[tu]) / (hi[tu] - lo[tu]) : p[tu] * .5f;
        v[7] = flags & FIT ? (p[tv] - lo[tv]) / (hi[tv] - lo[tv]) : p[tv] * .5f;
        v[8] = m;
      }
      static const u8 tri[6] = {0, 1, 2, 0, 2, 3};
      for (int k = 0; k < 6; k++, nv++)
        for (int j = 0; j < VS; j++) verts[nv * VS + j] = c[tri[k]][j];
    }
}

#define RX 8.f   // room half width
#define RZ 12.f  // room half length
#define RH 4.5f  // room height

// Objects come before the room shell: drawn first, they fill the depth buffer,
// and the GPU skips the hidden parts of the walls, floor and ceiling before
// running the lighting shader on them.
static void build(void) {
  for (int i = -1; i <= 1; i++) {
    float z = i * 8.f;
    box(-RX, 0, z - .5f, -RX + .9f, RH, z + .5f, 3, -1, -1, SOLID);  // pillars
    box(RX - .9f, 0, z - .5f, RX, RH, z + .5f, 3, -1, -1, SOLID);
    box(-RX, RH - .55f, z - .3f, RX, RH, z + .3f, 2, 2, -1, 0);      // beam
  }
  for (int i = 0; i < 4; i++) {  // light fixtures
    float x = i & 1 ? 3 : -3, z = i & 2 ? 4 : -4;
    box(x - .7f, RH - .1f, z - .35f, x + .7f, RH, z + .35f, 2, 4, -1, FIT);
  }
  box(2, 0, -7, 3.2f, 1.2f, -5.8f, 5, -1, 5, FIT | SOLID);  // crates
  box(-4, 0, 6, -2.8f, 1.2f, 7.2f, 5, -1, 5, FIT | SOLID);
  box(-3.85f, 1.2f, 6.15f, -2.95f, 2.1f, 7.05f, 5, -1, 5, FIT);
  box(4.5f, 0, 8, 5.5f, 1, 9, 5, -1, 5, FIT | SOLID);
  box(-RX, 0, -RZ, RX, RH, RZ, 1, 0, 2, INWARD);  // room shell
}

// ---------------------------------------------------------------- player and frame

static float px = 0, pz = 10, yaw, pitch, t;
static float fr[52];  // view-projection, eye + time, 4 light positions, 4 light colours

#define R .35f  // player radius

static void move(float *p, float d, int ax, float lim) {
  *p += d;
  *p = mx(-lim + R, mn(lim - R, *p));
  for (int i = 0; i < nsolid; i++) {
    float *s = solid[i];
    if (px > s[0] - R && px < s[2] + R && pz > s[1] - R && pz < s[3] + R)
      *p = d > 0 ? s[ax] - R : s[ax + 2] + R;
  }
}

static void row(int r, float x, float y, float z, float w) {
  fr[r] = x; fr[4 + r] = y; fr[8 + r] = z; fr[12 + r] = w;
}

EXPORT(init) int init(void) {
  const u8 *p = materials;
  for (int m = 0; m < NMAT; m++) {
    run(m, p);
    while (*p != END) p += param_count[*p] + 1;
    p++;
  }
  build();
  return nv;
}

// 0: albedo layers, 1: normal layers, 2: vertices, 3: frame data
EXPORT(ptr) void *ptr(int i) {
  void *a[] = {albedo, normals, verts, fr};
  return a[i];
}

// Moves the player (strafe, forward in -1..1), turns by dyaw/dpitch radians and
// returns the frame data for the given aspect ratio (width / height).
EXPORT(frame) float *frame(float dt, float strafe, float fwd, float dyaw, float dpitch, float aspect) {
  dt = mn(dt, .1f);
  t += dt;
  yaw += dyaw;
  pitch = mx(-1.5f, mn(1.5f, pitch - dpitch));
  float sy = sn(yaw), cy = cs(yaw), sp = sn(pitch), cp = cs(pitch);
  float l = strafe * strafe + fwd * fwd, k = 4.5f * dt / (l > 1 ? sqr(l) : 1);
  move(&px, (cy * strafe + sy * fwd) * k, 0, RX);
  move(&pz, (sy * strafe - cy * fwd) * k, 1, RZ);

  float ex = px, ey = 1.65f, ez = pz;
  float fx = sy * cp, fy = sp, fz = -cy * cp;     // forward
  float rx = cy, rz = sy;                         // right
  float ux = -sy * sp, uy = cp, uz = cy * sp;     // up
  float f = 1.43f, n = .05f, far = 60;            // 70 degree field of view
  float fa = aspect < 1 ? f : f / aspect, fb = aspect < 1 ? f * aspect : f;
  float A = (far + n) / (n - far), Bz = 2 * far * n / (n - far);
  row(0, rx * fa, 0, rz * fa, -(rx * ex + rz * ez) * fa);
  row(1, ux * fb, uy * fb, uz * fb, -(ux * ex + uy * ey + uz * ez) * fb);
  row(2, -fx * A, -fy * A, -fz * A, (fx * ex + fy * ey + fz * ez) * A + Bz);
  row(3, fx, fy, fz, -(fx * ex + fy * ey + fz * ez));
  fr[16] = ex; fr[17] = ey; fr[18] = ez; fr[19] = t;

  for (int i = 0; i < 4; i++) {
    float *L = fr + 20 + i * 4, *C = fr + 36 + i * 4;
    L[0] = i & 1 ? 3 : -3; L[1] = RH - .12f; L[2] = i & 2 ? 4 : -4; L[3] = 15;
    // A failing tube: steady for a while, then a burst of flicker in which
    // it goes dark, panel and light together (C[3] dims the panel's glow).
    float b = i == 3 && rnd((int)(t * 1.5f), 1, 5) > .6f && rnd((int)(t * 15), 0, 5) > .5f ? 0 : 1;
    float k = 12 * b;  // the shader's light colours include the factor pi (ADR-0005)
    C[0] = k; C[1] = k * .86f; C[2] = k * .68f; C[3] = b;
  }
  return fr;
}
