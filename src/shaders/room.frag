#version 300 es
precision highp float;
precision highp sampler2DArray;
in vec3 P, N;
in vec2 U;
flat in float M;
uniform sampler2DArray A;  // albedo (sRGB) + gloss
uniform sampler2DArray B;  // tangent-space normal + emission
uniform vec4 E;            // eye position, time
uniform vec4 L[8];         // 4 x (light position, radius), 4 x light colour
out vec4 o;
void main() {
  vec3 q = vec3(U, M);
  vec4 a = texture(A, q), b = texture(B, q);

  // Tangent frame from screen-space derivatives: no tangents in the vertices.
  vec3 n = normalize(N), d1 = dFdx(P), d2 = dFdy(P);
  vec2 t1 = dFdx(U), t2 = dFdy(U);
  vec3 c2 = cross(d2, n), c1 = cross(n, d1);
  vec3 t = c2 * t1.x + c1 * t2.x, s = c2 * t1.y + c1 * t2.y;
  float k = inversesqrt(max(dot(t, t), dot(s, s)));
  n = normalize(mat3(t * k, s * k, n) * (b.xyz * 2. - 1.));

  vec3 v = normalize(E.xyz - P);
  vec3 c = a.rgb * mix(vec3(.006, .006, .009), vec3(.016, .014, .012), n.y * .5 + .5);
  for (int i = 0; i < 4; i++) {
    vec3 l = L[i].xyz - P;
    float r = length(l);
    l /= r;
    float f = pow(clamp(1. - pow(r / L[i].w, 4.), 0., 1.), 2.) / (r * r + 1.);
    float e = 8. + a.a * 120.;  // gloss sharpens and brightens the highlight
    float spec = a.a * (e + 8.) / 25. * pow(max(dot(n, normalize(l + v)), 0.), e);
    c += L[i + 4].rgb * f * max(dot(n, l), 0.) * (a.rgb + spec);
  }
  c += a.rgb * b.a * 4.;
  c = c / (1. + c);  // Reinhard tone mapping
  o = vec4(pow(c, vec3(1. / 2.2)), 1);
}
