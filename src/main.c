// 96k-fps prototype: generates a lit sci-fi corridor and moves the camera through it.
//
// Compiled to WebAssembly with clang and no C library. Everything the GPU needs
// (textures, vertices, bounce light, camera matrix, lights) is generated here
// into static buffers; the JavaScript loader only uploads and draws them.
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
// Eight float registers hold one tileable 512x512 grayscale layer each.
// COLOR/PAINT/SHADE build the colour; GLOSS, METAL, EMIT and NORMAL fill the rest.
// Gloss masks are built with TO, which blends a register towards G(roughness).
// Output per material: albedo RGBA8 (sRGB colour + gloss) and
// normal RGBA8 (tangent-space normal x and y + metalness + emission).
// The shader rebuilds the normal's z from x and y.

#define TS 512
#define RECIPE_SIZE 256  // Mortar, bevel and height units per tile.
#define TP (TS * TS)
#define NMAT 8

static u8 albedo[NMAT * TP * 4];
static u8 normals[NMAT * TP * 4];
static float reg[8][TP];
static float col[TP * 3];
// Per material, linear: average diffuse colour, average emitted light.
// The bounce-light bake uses them for the surfaces it sees.
static float mean[NMAT][6];

enum { END, NOISE, CELLS, BRICK, ADD, MUL, MIX, SB, COLOR, PAINT, SHADE, GLOSS, EMIT, NORMAL, METAL,
       STRIPE, DOTS, TO };
// Signed byte parameters for SB: scale in 1/8 steps (to +-16), bias in 1/32 steps (to +-4).
#define S(x) (u8)(int)((x) * 8)
#define B(x) (u8)(int)((x) * 32)
// Gloss byte for perceptual roughness r: the inverse of room.frag's r = 1 - gloss * .92.
#define G(r) (u8)((1 - (r)) / .92f * 255 + .5f)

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

// Bricks/tiles: c columns, r rows, mortar and bevel in recipe units,
// odd rows shifted by shift/256 of a brick. mode 0: shape, 1: brick id.
static float brick(float x, float y, const u8 *p) {
  int c = p[0], r = p[1];
  float u = x * c, v = y * r, row = flo(v);
  u += row * p[4] / 256.f;
  if (p[5]) return rnd(wrap((int)flo(u), c), (int)row, 77);
  float fx = fra(u), fy = fra(v);
  float e = mn(mn(fx, 1 - fx) * RECIPE_SIZE / c, mn(fy, 1 - fy) * RECIPE_SIZE / r);
  return sat((e - p[2]) / (p[3] + 1));
}

static const u8 param_count[] = {0, 4, 4, 7, 3, 3, 4, 4, 7, 8, 1, 1, 1, 2, 1, 3, 2, 3};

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
        case SB: d[i] = sat(r1[i] * (signed char)a[2] / 8.f + (signed char)a[3] / 32.f); break;
        // Towards the constant a[2] / 255 where the mask r1 is 1.
        case TO: d[i] = lerp(d[i], a[2] / 255.f, sat(r1[i])); break;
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
          // A texel step shrinks as resolution rises. Keep the same slope per tile.
          float k = a[1] / 8.f * TS / RECIPE_SIZE;
          float dx = d[py * TS + (px + 1) % TS] - d[py * TS + (px + TS - 1) % TS];
          float dy = d[(py + 1) % TS * TS + px] - d[(py + TS - 1) % TS * TS + px];
          float nx = -dx * k, ny = -dy * k, l = 1 / sqr(nx * nx + ny * ny + 1);
          nrm[i * 4] = (u8)((nx * l * .5f + .5f) * 255);
          nrm[i * 4 + 1] = (u8)((ny * l * .5f + .5f) * 255);
          break;
        }
        // Parallel lines kx * x + ky * y = integer: 0 on a line, 1 halfway between.
        case STRIPE: {
          float s = fra(x * (signed char)a[1] + y * (signed char)a[2]);
          d[i] = 2 * mn(s, 1 - s);
          break;
        }
        // n x n grid of dots: 0 at a dot's centre, 1 halfway to the next.
        case DOTS: {
          float u = fra(x * a[1]) - .5f, v = fra(y * a[1]) - .5f;
          d[i] = 2 * sqr(u * u + v * v);
          break;
        }
      }
    }
  }
  for (int i = 0; i < TP * 3; i++) {
    float v = sat(col[i]), l = v * v / TP;  // v squared: close enough to sRGB decoding
    u8 *n = nrm + i / 3 * 4;
    alb[i / 3 * 4 + i % 3] = (u8)(v * 255);
    mean[m][i % 3] += l * (1 - n[2] / 510.f);  // metal reflects half of it diffusely here
    mean[m][3 + i % 3] += l * n[3] * (4 / 255.f);   // as room.frag: colour x emission x 4
  }
}

// Material programs. Register use is noted in the comments.
static const u8 materials[] = {
  // 0 deck: 1 m floor plates with a raised tread, worn to bare metal on top
  BRICK, 0, 2, 2, 3, 2, 0, 0,           // r0 plate shape
  BRICK, 1, 2, 2, 2, 5, 0, 1,           // r1 plate id
  DOTS, 2, 24,
  SB, 6, 2, S(-2.5), B(1.25),           // r6 near a bump
  SB, 2, 2, S(-4), B(1.4), MUL, 2, 2, 0,   // r2 tread bumps inside the plates
  SB, 4, 2, S(.25), B(0), ADD, 4, 4, 0,    // r4 height
  COLOR, 1, 66, 70, 76, 88, 92, 100,
  // Grime: broad and fine noise, kept to the seams and the bumps' feet.
  NOISE, 3, 4, 3, 61, SB, 3, 3, S(2), B(-.5),
  NOISE, 5, 32, 2, 62, SB, 5, 5, S(.375), B(0), ADD, 3, 3, 5,  // r3 dirt
  BRICK, 5, 2, 2, 1, 40, 0, 0, SB, 5, 5, S(-1), B(1), ADD, 5, 5, 6,  // r5 near a seam or bump
  ADD, 5, 5, 3, SB, 5, 5, S(2.5), B(-3.25),
  PAINT, 3, 5, 46, 45, 43, 70, 67, 62,
  PAINT, 2, 2, 130, 132, 136, 130, 132, 136,  // bare metal on the bumps
  SB, 7, 0, S(.5), B(.5), SHADE, 7,     // dark seams
  // Gloss: paint, smoother where feet wear the plate faces, bare steel on
  // the bumps, matte grime, and here and there a fresh patch of oil.
  NOISE, 6, 2, 3, 63, SB, 6, 6, S(3), B(-.75), MUL, 6, 6, 0,  // r6 traffic wear
  SB, 7, 0, S(0), B(.4375),             // r7 paint, roughness .60
  TO, 7, 6, G(.35), TO, 7, 2, G(.22), TO, 7, 5, G(.85),
  NOISE, 6, 4, 4, 64, SB, 6, 6, S(6), B(-3.75), TO, 7, 6, G(.10),  // oil
  GLOSS, 7,
  METAL, 2,
  NORMAL, 4, 24, END,

  // 1 wall panels: painted 1 m panels with a raised centre, some with vents
  BRICK, 0, 2, 2, 4, 2, 0, 0,           // r0 panel seams
  BRICK, 1, 2, 2, 3, 4, 0, 1,           // r1 panel id
  BRICK, 2, 2, 2, 21, 2, 0, 0,          // r2 raised centre
  STRIPE, 3, 0, 48,
  SB, 3, 3, S(-8), B(3.9),              // r3 slots
  SB, 4, 1, S(5), B(-4), SB, 4, 4, S(4), B(0), MUL, 4, 4, 2,  // r4 vents: id over 0.8, one in four
  MUL, 5, 3, 4,                         // r5 vent openings
  SB, 6, 0, S(.4), B(0), SB, 7, 2, S(.4), B(0), ADD, 6, 6, 7,
  SB, 7, 0, S(0), B(0), MIX, 6, 6, 7, 5,   // r6 height, sunk at the openings
  // Chips: paint flaked off to steel along the raised lips of the panel and
  // of its centre (not around vents), most often right at the lip.
  BRICK, 3, 2, 2, 7, 4, 0, 0, SB, 3, 3, S(-1), B(1), MUL, 3, 3, 0,   // r3 outer lip
  BRICK, 7, 2, 2, 24, 4, 0, 0, SB, 7, 7, S(-1), B(1), MUL, 7, 7, 2,  // r7 centre lip
  SB, 4, 4, S(-1), B(1), MUL, 7, 7, 4, ADD, 3, 3, 7,
  NOISE, 7, 16, 5, 73, SB, 7, 7, S(4), B(-1.75), ADD, 3, 3, 7,
  SB, 1, 3, S(2), B(-2.75), SB, 1, 1, S(4), B(-1.5),                // r1 chips
  COLOR, 1, 140, 142, 140, 170, 172, 168,
  SB, 5, 5, S(3), B(-1), PAINT, 5, 5, 20, 22, 24, 20, 22, 24,
  NOISE, 3, 4, 3, 71, SB, 3, 3, S(2), B(-.5),
  NOISE, 4, 32, 2, 72, SB, 4, 4, S(.375), B(0), ADD, 3, 3, 4,  // r3 dirt
  BRICK, 4, 2, 2, 2, 40, 0, 0, SB, 4, 4, S(-1), B(1),  // r4 near a seam
  BRICK, 5, 1, 2, 0, 0, 0, 1, SB, 5, 5, S(-1.25), B(1.1), ADD, 4, 4, 5,  // more in row 1 (low walls)
  ADD, 3, 3, 4, SB, 3, 3, S(2.5), B(-3.625), SB, 3, 3, S(-.375), B(1), SHADE, 3,  // grime
  PAINT, 7, 1, 96, 100, 106, 150, 154, 160,  // steel in the chips, toned by r7 (noise)
  SB, 7, 0, S(.5), B(.5), SHADE, 7,
  SB, 7, 3, S(.75), B(-.3125), TO, 7, 1, G(.22), GLOSS, 7,  // roughness: paint .60, grime .85, steel .22
  METAL, 1,
  NORMAL, 6, 20, END,

  // 2 dark metal: ribs, frames, fixtures; plates with rivets along the seams
  BRICK, 0, 1, 2, 3, 2, 0, 0,           // r0 plates
  BRICK, 1, 1, 2, 14, 1, 0, 0,          // r1 away from the seams
  DOTS, 2, 16,
  SB, 2, 2, S(-5), B(1.5),
  SB, 3, 1, S(-1), B(1), MUL, 2, 2, 3, MUL, 2, 2, 0,  // r2 rivets
  NOISE, 4, 32, 3, 81,                  // r4 grain
  SB, 5, 2, S(.5), B(0), ADD, 5, 5, 0,  // r5 height
  COLOR, 4, 62, 66, 72, 88, 92, 98,
  SB, 6, 0, S(.6), B(.4), SHADE, 6,
  SB, 6, 4, S(.8), B(.2), GLOSS, 6,
  SB, 6, 0, S(0), B(.85), METAL, 6,
  NORMAL, 5, 26, END,

  // 3 pipe: steel with a joint every metre; v runs round from the top
  STRIPE, 0, 2, 0,
  SB, 1, 0, S(-12), B(1),               // r1 joints
  NOISE, 2, 16, 4, 91,
  COLOR, 2, 112, 116, 120, 150, 154, 158,
  PAINT, 1, 1, 70, 72, 74, 70, 72, 74,
  // Gloss: worn steel polished in streaks, rough joints, dust on top.
  // The tile repeats every 2 m on every pipe, so no oil here.
  STRIPE, 4, 0, 1,                      // r4 0 on top, 1 underneath
  NOISE, 5, 8, 3, 92, SB, 5, 5, S(4), B(-1.5),
  SB, 6, 4, S(-4), B(1.25), MUL, 6, 6, 5,  // r6 dust
  SB, 3, 0, S(0), B(.59375),            // r3 worn steel, roughness .45
  SB, 5, 2, S(2), B(-.5), TO, 3, 5, G(.22),
  TO, 3, 1, G(.60), TO, 3, 6, G(.85), GLOSS, 3,
  SB, 3, 0, S(0), B(.9), METAL, 3,
  NORMAL, 1, 10, END,

  // 4 light panel: bright diffuser in a dark frame; the shader tints the
  // diffuser with its fixture's colour
  BRICK, 0, 1, 1, 14, 18, 0, 0,
  COLOR, 0, 40, 42, 46, 255, 255, 255,
  EMIT, 0, SB, 1, 0, S(0), B(.5), GLOSS, 1,
  NORMAL, 0, 12, END,

  // 5 cargo container: corrugated orange panel in a metal frame
  BRICK, 0, 1, 1, 26, 2, 0, 0,         // r0 inside of the frame
  STRIPE, 1, 10, 0,                     // r1 corrugation
  NOISE, 2, 8, 5, 101,                  // r2 wear
  SB, 3, 0, S(-4), B(2.5),              // r3 paint cut, independent of the bevel
  SB, 4, 1, S(.6), B(0), MUL, 4, 4, 0,
  SB, 5, 0, S(-1), B(1), ADD, 4, 4, 5,  // r4 height
  // Chips: steel on the corrugation crests, rusty where the paint is dirty.
  SB, 6, 1, S(2), B(-1), MUL, 6, 6, 0,  // r6 crests
  NOISE, 7, 16, 4, 102, SB, 7, 7, S(4), B(-1.875), ADD, 6, 6, 7,
  SB, 6, 6, S(2), B(-2.75), SB, 6, 6, S(4), B(-1.5),  // r6 chips
  SB, 7, 2, S(6), B(-3.25), MUL, 7, 7, 6,  // r7 rust
  COLOR, 2, 160, 70, 22, 196, 96, 30,
  PAINT, 2, 3, 60, 62, 66, 84, 86, 90,
  SB, 5, 2, S(-1.2), B(1.5), SHADE, 5,
  PAINT, 2, 6, 100, 104, 110, 150, 154, 160,
  PAINT, 2, 7, 104, 50, 26, 70, 36, 20,
  SB, 5, 3, S(.3), B(.3), TO, 5, 6, G(.22), TO, 5, 7, G(.95), GLOSS, 5,
  ADD, 3, 3, 6, SB, 7, 7, S(-1), B(1), MUL, 3, 3, 7, METAL, 3,
  NORMAL, 4, 30, END,

  // 6 hazard stripes: yellow and black paint, worn through in places
  STRIPE, 0, 4, 1,                      // diagonal on the 0.5 m floor edge
  SB, 1, 0, S(8), B(-4),                // r1 stripes
  NOISE, 2, 8, 5, 111,
  SB, 3, 2, S(6), B(-3.7),              // r3 worn patches
  COLOR, 1, 22, 22, 22, 210, 165, 20,
  PAINT, 2, 3, 110, 112, 116, 130, 132, 136,
  NOISE, 4, 32, 3, 112, SB, 5, 4, S(.5), B(.6), SHADE, 5,
  SB, 5, 3, S(.375), B(.4375), GLOSS, 5,  // roughness: paint .60, bare steel .25
  METAL, 3,
  NORMAL, 3, 8, END,

  // 7 light strip: LED segments in a dark housing, across the whole v range
  STRIPE, 0, 0, 1,                      // r0 0 at the edges, 1 in the middle
  SB, 1, 0, S(6), B(-2.4),
  STRIPE, 2, 16, 0, SB, 2, 2, S(8), B(-.4), MUL, 1, 1, 2,  // r1 lit segments
  COLOR, 1, 30, 32, 36, 120, 230, 255,
  SB, 3, 1, S(.5), B(0), EMIT, 3,
  SB, 3, 0, S(2), B(0), NORMAL, 3, 16,
  SB, 4, 1, S(0), B(.6), GLOSS, 4, END,
};

// ---------------------------------------------------------------- geometry
//
// Vertex: position, normal, uv, material layer. Boxes for objects; sweeps of
// a cross-section along z for the corridor, its ribs and the pipes.

#define MAXV 32768
#define VS 9
static float verts[MAXV * VS];
static int nv;
static float solid[32][4];  // collision rectangles x0, z0, x1, z1
static int nsolid;
static float feet[32][6];  // footprints that darken what they stand on: x0, y0, z0, x1, y1, z1
static int nfeet;

static void foot(float x0, float y0, float z0, float x1, float y1, float z1) {
  float *f = feet[nfeet++];
  f[0] = x0; f[1] = y0; f[2] = z0; f[3] = x1; f[4] = y1; f[5] = z1;
}

static void vx(float *v, float x, float y, float z, float nx, float ny, float nz, float u, float w, int m) {
  v[0] = x; v[1] = y; v[2] = z; v[3] = nx; v[4] = ny; v[5] = nz; v[6] = u; v[7] = w; v[8] = m;
}

// Two triangles, wound so that the side the first normal points to is the front.
static void quad(float c[4][VS]) {
  float e[2][3], s = 0;
  for (int j = 0; j < 3; j++) e[0][j] = c[1][j] - c[0][j], e[1][j] = c[2][j] - c[0][j];
  for (int j = 0; j < 3; j++) {
    int a = (j + 1) % 3, b = (j + 2) % 3;
    s += (e[0][a] * e[1][b] - e[0][b] * e[1][a]) * c[0][3 + j];
  }
  static const u8 tri[2][6] = {{0, 1, 2, 0, 2, 3}, {0, 3, 2, 0, 2, 1}};
  for (int k = 0; k < 6; k++, nv++)
    for (int j = 0; j < VS; j++) verts[nv * VS + j] = c[tri[s < 0][k]][j];
}

enum { FIT = 2, SOLID = 4, REST = 8 };  // REST: stands on the surface below it

// side/bottom/top are the material of the box's faces, -1 to leave a face out.
static void box(float x0, float y0, float z0, float x1, float y1, float z1,
                int side, int bottom, int top, int flags) {
  float lo[3] = {x0, y0, z0}, hi[3] = {x1, y1, z1};
  if (flags & SOLID) {
    float *s = solid[nsolid++];
    s[0] = x0; s[1] = z0; s[2] = x1; s[3] = z1;
  }
  if (flags & REST) foot(x0, y0, z0, x1, y1, z1);
  for (int a = 0; a < 3; a++)
    for (int s = 0; s < 2; s++) {
      int m = a != 1 ? side : s ? top : bottom;
      if (m < 0) continue;
      int ua = (a + 1) % 3, va = (a + 2) % 3;
      int tu = a == 0 ? 2 : 0, tv = a == 1 ? 2 : 1;  // walls keep v vertical
      float c[4][VS], p[3], n[3] = {0, 0, 0};
      n[a] = s ? 1 : -1;
      for (int k = 0; k < 4; k++) {
        p[a] = s ? hi[a] : lo[a];
        p[ua] = k == 1 || k == 2 ? hi[ua] : lo[ua];
        p[va] = k >= 2 ? hi[va] : lo[va];
        vx(c[k], p[0], p[1], p[2], n[0], n[1], n[2],
           flags & FIT ? (p[tu] - lo[tu]) / (hi[tu] - lo[tu]) : p[tu] * .5f,
           flags & FIT ? (p[tv] - lo[tv]) / (hi[tv] - lo[tv]) : p[tv] * .5f, m);
      }
      quad(c);
    }
}

// A cross-section in the xy plane: points with their normal and the material
// of the strip they belong to. A strip is a run of points shaded smoothly
// (an arc) or a straight segment; strips meet at hard edges.
typedef struct { float x, y, nx, ny, v; int m, start; } Pt;
static Pt pr[64];
static int np;

static void add(float x, float y, float nx, float ny, int m, int start) {
  Pt *p = pr + np++;
  p->x = x; p->y = y; p->nx = nx; p->ny = ny; p->m = m; p->start = start;
}
static float dist(Pt *a, Pt *b) {
  float dx = b->x - a->x, dy = b->y - a->y;
  return sqr(dx * dx + dy * dy);
}
// A straight strip. Normals point left of the direction of travel.
static void line(float x0, float y0, float x1, float y1, int m) {
  float dx = x1 - x0, dy = y1 - y0, l = sqr(dx * dx + dy * dy);
  add(x0, y0, -dy / l, dx / l, m, 1);
  add(x1, y1, -dy / l, dx / l, m, 0);
}
// An elliptical arc from angle a0 to a1 (counter-clockwise) in n steps.
// s = 1: normals point inwards (the vault); s = -1: outwards (a pipe).
static void arc(float cx, float cy, float rx, float ry, float a0, float a1, int n, int m, float s) {
  for (int i = 0; i <= n; i++) {
    float a = a0 + (a1 - a0) * i / n, c = cs(a), si = sn(a);
    float nx = -ry * c, ny = -rx * si, l = sqr(nx * nx + ny * ny) * s;
    add(cx + rx * c, cy + ry * si, nx / l, ny / l, m, i == 0);
  }
}

// Sweeps the cross-section along z from z0 to z1, moved d metres along its
// normals. With d != 0 it also closes the band between the cross-section and
// the moved copy at both ends (a rib). Textures run 2 m per tile along z and
// a whole number of tiles across each strip, so panel seams meet the edges.
static void sweep(float z0, float z1, float d) {
  for (int i = 0, j; i < np; i = j) {
    float L = 0, s = 0;
    for (j = i + 1; j < np && !pr[j].start; j++) L += dist(pr + j - 1, pr + j);
    float k = mx(1, flo(L * .5f + .5f)) / L;
    for (int q = i; q < j; q++) {
      if (q > i) s += dist(pr + q - 1, pr + q);
      pr[q].v = s * k;
    }
  }
  for (int i = 0; i + 1 < np; i++) {
    Pt *a = pr + i;
    if (a[1].start) continue;
    float c[4][VS];
    for (int k = 0; k < 4; k++) {
      Pt *p = a + (k == 1 || k == 2);
      float z = k < 2 ? z0 : z1;
      vx(c[k], p->x + p->nx * d, p->y + p->ny * d, z, p->nx, p->ny, 0, z * .5f, p->v, a->m);
    }
    quad(c);
    for (int e = 0; d && e < 2; e++) {
      for (int k = 0; k < 4; k++) {
        Pt *p = a + (k == 1 || k == 2);
        float o = k >= 2 ? d : 0, x = p->x + p->nx * o, y = p->y + p->ny * o;
        vx(c[k], x, y, e ? z1 : z0, 0, 0, e ? 1 : -1, x * .5f, y * .5f, a->m);
      }
      quad(c);
    }
  }
}

#define FW 5.f    // half width of the floor
#define RW 6.f    // half width between the walls
#define WH 3.2f   // height where the vault starts
#define VH 3.f    // rise of the vault
#define RZ 12.f   // half length

// Walls and vault without the floor: the corridor's shape above the kick plates.
static void upper(int m, int strip) {
  line(RW, strip ? 1.12f : 1, RW, WH, m);
  arc(0, WH, RW, VH, 0, PI * .485f, 12, m, 1);
  arc(0, WH, RW, VH, PI * .485f, PI * .515f, 1, strip ? 7 : m, 1);  // light strip
  arc(0, WH, RW, VH, PI * .515f, PI, 12, m, 1);
  line(-RW, WH, -RW, strip ? 1.12f : 1, m);
}

// Planes of the corridor's (convex) cross-section for the bounce-light bake:
// a point, the inward normal, the material and the segment's length.
static float pl[48][6];
static int npl;

static void lpos(int i, float *L) { L[0] = i & 1 ? 3 : -3; L[1] = 4.38f; L[2] = i & 2 ? 4 : -4; }

// Objects come before the corridor shell: drawn first, they fill the depth
// buffer, and the GPU skips the hidden parts of the shell before running the
// lighting shader on them.
static void build(void) {
  for (int i = -1; i <= 1; i++) {  // ribs on buttresses
    float z = i * 8.f;
    np = 0;
    upper(2, 0);
    sweep(z - .3f, z + .3f, .35f);
    box(FW - .4f, 0, z - .3f, RW, 1.2f, z + .3f, 2, -1, 2, SOLID | REST);
    box(-RW, 0, z - .3f, -FW + .4f, 1.2f, z + .3f, 2, -1, 2, SOLID | REST);
    foot(RW - .35f, 1.2f, z - .3f, RW, 1.2f, z + .3f);  // the rib, on the buttress
    foot(-RW, 1.2f, z - .3f, -RW + .35f, 1.2f, z + .3f);
  }
  for (int i = 0; i < 4; i++) {  // light fixtures, hung from the vault
    float L[3];
    lpos(i, L);
    float x = L[0], z = L[2];
    box(x - .7f, 4.4f, z - .35f, x + .7f, 4.5f, z + .35f, 2, 4, 2, FIT);
    box(x - .6f, 4.5f, z - .03f, x - .54f, 6.3f, z + .03f, 2, -1, -1, 0);
    box(x + .54f, 4.5f, z - .03f, x + .6f, 6.3f, z + .03f, 2, -1, -1, 0);
  }
  static const float pipes[][3] = {
    {5.62f, 2.95f, .2f}, {5.66f, 2.45f, .12f}, {5.55f, 3.5f, .14f},
    {-5.6f, 2.8f, .16f}, {-5.58f, 3.3f, .16f}, {-5.2f, .55f, .18f},
  };
  for (int i = 0; i < 6; i++) {
    const float *p = pipes[i];
    np = 0;
    arc(p[0], p[1], p[2], p[2], PI / 2, PI * 2.5f, 10, 3, -1);  // v = 0 on top
    sweep(-RZ, RZ, 0);
  }
  for (int i = 0; i < 6; i++) {  // pipe brackets, between the ribs
    float z = i * 4 - 10.f;
    box(5.3f, 2.2f, z - .05f, RW, 3.75f, z + .05f, 2, 2, 2, 0);
    box(-RW, 2.55f, z - .05f, -5.3f, 3.55f, z + .05f, 2, 2, 2, 0);
    box(-5.35f, 0, z - .05f, -5.05f, .4f, z + .05f, 2, -1, 2, 0);
  }
  for (int e = -1; e <= 1; e += 2) {  // doors at both ends
    float a = e * RZ;
    box(-1.9f, 0, mn(a, e * (RZ - .15f)), 1.9f, 4.1f, mx(a, e * (RZ - .15f)), 6, -1, 6, REST);
    box(-1.5f, 0, mn(a, e * (RZ - .25f)), 1.5f, 3.7f, mx(a, e * (RZ - .25f)), 2, -1, 2, FIT | REST);
    box(-.7f, 4.25f, mn(a, e * (RZ - .08f)), .7f, 4.4f, mx(a, e * (RZ - .08f)), 7, 7, 7, FIT);
  }
  box(2, 0, -7, 3.2f, 1.2f, -5.8f, 5, -1, 5, FIT | SOLID | REST);  // cargo
  box(-4, 0, 6, -2.8f, 1.2f, 7.2f, 5, -1, 5, FIT | SOLID | REST);
  box(-3.85f, 1.2f, 6.15f, -2.95f, 2.1f, 7.05f, 5, -1, 5, FIT | REST);
  box(3.3f, 0, 8.6f, 4.3f, 1, 9.6f, 5, -1, 5, FIT | SOLID | REST);

  // The corridor shell, counter-clockwise seen from +z, so normals point in.
  np = 0;
  line(-FW, 0, -FW + .5f, 0, 6);
  line(-FW + .5f, 0, FW - .5f, 0, 0);
  line(FW - .5f, 0, FW, 0, 6);
  line(FW, 0, RW, 1, 2);
  line(RW, 1, RW, 1.12f, 7);
  upper(1, 1);
  line(-RW, 1.12f, -RW, 1, 7);
  line(-RW, 1, -FW, 0, 2);
  sweep(-RZ, RZ, 0);
  for (int i = 0; i + 1 < np; i++) {
    Pt *a = pr + i;
    float c[4][VS], dx = a[1].x - a->x, dy = a[1].y - a->y, l = sqr(dx * dx + dy * dy);
    for (int e = -1; e <= 1; e += 2) {  // end walls: a fan around the middle
      for (int k = 0; k < 4; k++) {
        float x = k == 0 ? a->x : k == 1 ? a[1].x : 0, y = k == 0 ? a->y : k == 1 ? a[1].y : 2.5f;
        vx(c[k], x, y, e * RZ, 0, 0, -e, x * .5f, y * .5f, 1);
      }
      if (!a[1].start) quad(c);
    }
    if (a[1].start || l < 1e-3f) continue;
    float *p = pl[npl++];
    p[0] = a->x; p[1] = a->y; p[2] = -dy / l; p[3] = dx / l; p[4] = a->m; p[5] = l;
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

#define CW 256
#define CH 512
static u8 contact[CW * CH * 4];

static void bake_contact(void) {
  for (int i = 0; i < CW * CH; i++) {
    float x = (i % CW + .5f) * .05f - 6.4f, z = (i / CW + .5f) * .05f - 12.8f;
    float d[2] = {mn(FW - ab(x), RZ - ab(z)), 9}, top = 0;  // the walls' bases
    for (int j = 0; j < nfeet; j++) {
      float *f = feet[j], dx = mx(f[0] - x, x - f[3]), dz = mx(f[2] - z, z - f[5]), e = mx(dx, dz);
      int k = f[1] > 0;
      d[k] = mn(d[k], e < 0 ? e : sqr(mx(dx, 0) * mx(dx, 0) + mx(dz, 0) * mx(dz, 0)));
      if (e < 0) top = mx(top, f[4]);
    }
    u8 *c = contact + i * 4;
    for (int k = 0; k < 2; k++) c[k] = (u8)(sat((d[k] + .32f) / .64f) * 255 + .5f);
    c[2] = (u8)(top * 100 + .5f);
    c[3] = 255;
  }
}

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

#define GX 9
#define GY 6
#define GZ 13
#define RAYS 128
static float probe[GZ][GY][3 * GX][4], prev[GZ][GY][3 * GX][4];
static const float org[3] = {-6, .3f, -12}, stp[3] = {1.5f, 1.18f, 2};
static const int cnt[3] = {GX, GY, GZ};
#define LI 12.f  // light intensity, times pi in the shader's units

// Light colours, linear RGB: cool white (#D6E8FF), warm service (#FFD6A3),
// warning amber (#FF8A24), machinery cyan (#42DAD2) and emergency red
// (#FF3020). All four fixtures are cool white for now; the others are kept
// for later lights. frame() and the bake share them through lcol().
static const float lrgb[5][3] = {
  {.672f, .807f, 1}, {1, .672f, .366f}, {1, .254f, .018f}, {.054f, .701f, .644f}, {1, .03f, .014f},
};
static const u8 tint[4] = {0, 0, 0, 0};
static const float *lcol(int i) { return lrgb[tint[i]]; }

// Adds the direct light from the four panels at point h with normal n to out,
// as room.frag computes it, without shadows.
static void direct(const float *h, const float *n, float *out) {
  for (int i = 0; i < 4; i++) {
    float L[3], l[3], d = 0, nl = 0;
    lpos(i, L);
    for (int k = 0; k < 3; k++) l[k] = L[k] - h[k], d += l[k] * l[k];
    float d2 = d, r = d2 / 225;
    d = sqr(d);
    for (int k = 0; k < 3; k++) nl += n[k] * l[k] / d;
    float w = sat(1 - r * r), s = LI * w * w / (d2 + 1) * mx(l[1] / d, 0) * mx(nl, 0);
    for (int j = 0; j < 3; j++) out[j] += s * lcol(i)[j];
  }
}

// Adds the bounce light of the previous pass at point p for normal n.
static void cube(const float *p, const float *n, float *out) {
  float g[3];
  int i0[3];
  for (int k = 0; k < 3; k++) {
    g[k] = mx(0, mn((p[k] - org[k]) / stp[k], cnt[k] - 1.001f));
    i0[k] = (int)g[k];
    g[k] -= i0[k];
  }
  for (int c = 0; c < 8; c++) {
    float w = 1;
    int q[3];
    for (int k = 0; k < 3; k++) {
      int b = c >> k & 1;
      w *= b ? g[k] : 1 - g[k];
      q[k] = i0[k] + b;
    }
    for (int j = 0; j < 3; j++) {
      float *t = prev[q[2]][q[1]][j * GX + q[0]];
      out[j] += w * (t[0] + t[1] * n[0] + t[2] * n[1] + t[3] * n[2]);
    }
  }
}

static void gather(int bounce) {
  for (int iz = 0; iz < GZ; iz++)
    for (int iy = 0; iy < GY; iy++)
      for (int ix = 0; ix < GX; ix++) {
        // The probe, pushed 0.5 m inside the walls if the grid point is not:
        // closer to a wall, a nearby light strip would dominate it.
        float p[3] = {org[0] + ix * stp[0], org[1] + iy * stp[1], org[2] + iz * stp[2]};
        for (int it = 0; it < 2; it++)
          for (int j = 0; j < npl; j++) {
            float *P = pl[j], e = (p[0] - P[0]) * P[2] + (p[1] - P[1]) * P[3];
            if (e < .5f) p[0] += P[2] * (.5f - e), p[1] += P[3] * (.5f - e);
          }
        p[2] = mx(-RZ + .5f, mn(RZ - .5f, p[2]));
        float acc[3][4] = {{0}};
        for (int r = 0; r < RAYS; r++) {  // Fibonacci sphere
          float d[3], y = 1 - (2 * r + 1.f) / RAYS, s = sqr(1 - y * y), ph = r * 2.39996f;
          d[0] = cs(ph) * s; d[1] = y; d[2] = sn(ph) * s;
          float t = d[2] ? (d[2] > 0 ? RZ - p[2] : -RZ - p[2]) / d[2] : 99, n[3] = {0, 0, d[2] > 0 ? -1 : 1};
          int m = 1;
          for (int j = 0; j < npl; j++) {
            float *P = pl[j], dn = d[0] * P[2] + d[1] * P[3];
            if (dn > -1e-6f) continue;
            float tj = ((p[0] - P[0]) * P[2] + (p[1] - P[1]) * P[3]) / -dn;
            // Strips in one plane (floor, wall and light strip) tie: take the
            // one whose segment holds the hit.
            float s = (p[0] + d[0] * tj - P[0]) * P[3] - (p[1] + d[1] * tj - P[1]) * P[2];
            if (tj < t - 1e-4f || (tj < t + 1e-4f && s >= 0 && s <= P[5]))
              t = tj, n[0] = P[2], n[1] = P[3], n[2] = 0, m = (int)P[4];
          }
          float h[3], e[3] = {0, 0, 0};
          for (int k = 0; k < 3; k++) h[k] = p[k] + d[k] * t;
          direct(h, n, e);
          if (bounce) cube(h, n, e);
          for (int j = 0; j < 3; j++) {
            float L = mean[m][j] * e[j] + mean[m][3 + j];
            acc[j][0] += L;
            for (int a = 0; a < 3; a++) acc[j][a + 1] += L * d[a];
          }
        }
        // Mean radiance, and twice the mean of radiance times direction: the
        // cosine lobe's response to the constant and linear terms. The
        // gradient is shortened where it would make a + b.n negative.
        for (int j = 0; j < 3; j++) {
          float *a = acc[j], b = 0;
          for (int k = 1; k < 4; k++) a[k] *= 2, b += a[k] * a[k];
          b = mn(1, a[0] / mx(sqr(b), 1e-9f));
          for (int k = 0; k < 4; k++) probe[iz][iy][j * GX + ix][k] = a[k] * (k ? b : 1) / RAYS;
        }
      }
}

// ---------------------------------------------------------------- player and frame

static float px = 0, pz = 10, yaw, pitch, t;
static float fr[52];  // view-projection, eye + time, 4 x (light position, radius), 4 light colours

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

// Shared detail tile. Reuse a material register as a scratch height field.
// Wrap strokes and differences across both edges so mipmaps tile cleanly.
static u8 detail[256 * 256 * 4];
static int pixel(int x, int y) { return (x & 255) + (y & 255) * 256; }

static void make_detail(void) {
  float *h = reg[0];
  for (int i = 0; i < 65536; i++) h[i] = .45f + .1f * rnd(i, 0, 1);
  for (int i = 0; i < 640; i++) {
    // Short, isolated pits and longer scored lines of varying depth.
    float x = 256 * rnd(i, 1, 1), y = 256 * rnd(i, 2, 1);
    float a = 2 * PI * rnd(i, 3, 1), depth = .12f + .3f * rnd(i, 4, 1);
    int len = i < 48 ? 8 + (int)(48 * rnd(i, 5, 1)) : 1;
    for (int j = 0; j < len; j++) {
      int p = pixel((int)flo(x), (int)flo(y));
      h[p] = mn(h[p], .5f - depth);
      x += cs(a);
      y += sn(a);
    }
  }
  for (int i = 0; i < 65536; i++) {
    int x = i % 256, y = i / 256;
    u8 *d = detail + 4 * i;
    d[0] = 255 * (.5f + h[pixel(x - 1, y)] - h[pixel(x + 1, y)]);
    d[1] = 255 * (.5f + h[pixel(x, y - 1)] - h[pixel(x, y + 1)]);
    d[2] = 255 * h[i];
    d[3] = 255;
  }
}

EXPORT(init) int init(void) {
  const u8 *p = materials;
  for (int m = 0; m < NMAT; m++) {
    run(m, p);
    while (*p != END) p += param_count[*p] + 1;
    p++;
  }
  make_detail();
  build();
  bake_contact();
  for (int b = 0; b < 3; b++) {  // direct light, then two bounces
    __builtin_memcpy(prev, probe, sizeof probe);
    gather(b);
  }
  return nv;
}

// 0: albedo layers, 1: normal layers, 2: vertices, 3: frame data, 4: probes, 5: detail,
// 6: contact map
EXPORT(ptr) void *ptr(int i) {
  void *a[] = {albedo, normals, verts, fr, probe, detail, contact};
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
  move(&px, (cy * strafe + sy * fwd) * k, 0, FW);
  move(&pz, (sy * strafe - cy * fwd) * k, 1, RZ - .25f);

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
    lpos(i, L);
    L[3] = 15;
    // A failing tube: steady for a while, then a burst of flicker in which
    // it goes dark, panel and light together: room.frag also tints and dims
    // the panel's glow with C.
    float b = i == 3 && rnd((int)(t * 1.5f), 1, 5) > .6f && rnd((int)(t * 15), 0, 5) > .5f ? 0 : 1;
    for (int j = 0; j < 3; j++) C[j] = LI * lcol(i)[j] * b;  // includes the factor pi (ADR-0005)
  }
  return fr;
}
