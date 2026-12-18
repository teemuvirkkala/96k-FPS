#version 300 es
// Bloom (ADR-0012), three modes picked by K.z:
//   0 extract: one quarter-size pixel per 4 x 4 block of the linear scene T,
//     keeping only the light above the threshold, pixel by pixel so narrow
//     strips survive;
//   1 blur: five taps [1 4 6 4 1] / 16 along K.xy, edges clamped;
//   2 composite: scene T plus the glow B, then exposure, ACES and gamma once.
precision highp float;
in vec2 U;
uniform sampler2D T, B;
uniform vec3 K;
out vec4 o;
void main() {
  vec3 c = vec3(0);
  ivec2 p = ivec2(gl_FragCoord.xy);
  if (K.z < .5) {
    for (int i = 0; i < 16; i++) {
      vec3 s = texelFetch(T, p * 4 + ivec2(i & 3, i >> 2), 0).rgb;
      float m = max(s.r, max(s.g, s.b));
      c += s * max(m - 1.2, 0.) / max(m, 1e-4) / 16.;
    }
  } else if (K.z < 1.5) {
    for (int i = -2; i < 3; i++)
      c += texture(T, U + float(i) * K.xy / vec2(textureSize(T, 0))).rgb * float[](1., 4., 6., 4., 1.)[i + 2] / 16.;
  } else {
    c = (texelFetch(T, p, 0).rgb + .08 * texture(B, U).rgb) * 1.8;  // exposure as in room.frag
    c = pow(clamp(c * (2.51 * c + .03) / (c * (2.43 * c + .59) + .14), 0., 1.), vec3(1. / 2.2));
  }
  o = vec4(c, 1);
}
