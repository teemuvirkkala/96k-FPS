#version 300 es
// Depth of the room seen from one light, looking straight down: the panels
// face down. 152 degrees wide (tan 76 = 4), near plane 0.1 m, no far plane.
// room.frag repeats this projection to look the depth up.
layout(location=0) in vec3 p;
uniform vec3 Q;  // light position
void main() {
  vec3 s = p - Q;
  gl_Position = vec4(s.xz * .25, -s.y - .2, -s.y);
}
