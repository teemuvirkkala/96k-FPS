#version 300 es
precision highp float;
in vec2 uv;
uniform float W;
out vec4 o;
void main(){
  float r = length(uv);
  if (r > 1.) discard;
  vec3 c = W > .5 ? vec3(1.,.35,.03) : vec3(.03,.78,1.);
  o = vec4((c * 2. + vec3(1. - smoothstep(.08,.27,r))) * (1. - smoothstep(.2,1.,r)),1.);
}
