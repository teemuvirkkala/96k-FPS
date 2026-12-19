#version 300 es
// Vertex: position, normal, uv, material layer (see cuboid() in lib.rs).
layout(location=0) in vec3 p;
layout(location=1) in vec3 n;
layout(location=2) in vec2 u;
layout(location=3) in float m;
uniform float H;
uniform mat4 V;  // view-projection
out vec3 P, N;
out vec2 U;
flat out float M;
void main() {
  P = p; N = n; U = u; M = m;
  if (m == 6.) { P.y += H; M = 2.; }
  gl_Position = V * vec4(P, 1);
}
