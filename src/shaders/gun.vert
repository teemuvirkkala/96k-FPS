#version 300 es
layout(location=0) in vec3 p;
layout(location=1) in vec3 n;
layout(location=2) in float m;
uniform vec4 K,J;
uniform float q;
out vec3 P,N;
flat out float M;
void main(){
 P=p;N=n;M=m;
 // The tens digit selects spreading rails, rising fins or both.
 if(M>9.){
  float k=floor(M/10.);
  M=mod(M,10.);
  if(k==1.)P.z+=sign(P.z)*q*.148;
  if(k==2.)P.y+=q*.155;
  if(k==3.)P+=vec3(.07,.145,sign(P.z)*.148)*q;
 }

 float d=dot(P.xz,K.xy);
 gl_Position=vec4((vec2(dot(P.xz,vec2(-K.y,K.x)),P.y-.29*d)+J.xy)*J.zw, -d,K.w-d);
}
