#version 300 es
uniform mat4 V;
uniform vec4 G; // world position and radius
uniform vec2 R; // clip scale
out vec2 uv;
void main(){
  uv = vec2(gl_VertexID == 1 ? 3. : -1., gl_VertexID == 2 ? 3. : -1.);
  gl_Position = V * vec4(G.xyz, 1.);
  gl_Position.xy += R * uv * G.w;
}
