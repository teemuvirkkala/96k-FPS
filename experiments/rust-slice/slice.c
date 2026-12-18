// Texture slice of src/main.c, for the Rust comparison in this folder: maths
// helpers, material programs and the detail tile, copied unchanged, with an init
// that makes only the textures. rust/src/lib.rs must produce the same bytes.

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

// ---------------------------------------------------------------- slice exports

EXPORT(init) int init(void) {
  const u8 *p = materials;
  for (int m = 0; m < NMAT; m++) {
    run(m, p);
    while (*p != END) p += param_count[*p] + 1;
    p++;
  }
  make_detail();
  return 0;
}

// 0: albedo layers, 1: normal layers, 2: detail, 3: material means
EXPORT(ptr) void *ptr(int i) {
  void *a[] = {albedo, normals, detail, mean};
  return a[i];
}
