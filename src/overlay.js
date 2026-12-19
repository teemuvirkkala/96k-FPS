export function createOverlay(c) {
  const overlay = document.createElement('canvas'), g = overlay.getContext('2d');
  overlay.style.cssText = 'inset:0;pointer-events:none';
  c.after(overlay);
  const cyan = '#52edff', hot = '#ffae36';
  // Local axes: right, up, forward. Both views use the same parts.
  const drawGun = (w, h, {inspect, light, ammo, charge, power}, flash) => {
    if (overlay.width != w || overlay.height != h) overlay.width = w, overlay.height = h;
    g.resetTransform();
    g.clearRect(0, 0, w, h);
    const scale = Math.min(w, h) / 600;
    g.setTransform(scale, 0, 0, scale, w / 2, h / 2);
    const colour = charge || power && flash ? hot : cyan;
    const dark = '#111c27', steel = '#526375', white = '#d4e4e6', black = '#060e16';
    const narrow = navigator.maxTouchPoints && w < h*1.35;
    const yaw = inspect ? 1.91 : .055, a = Math.cos(yaw), b = Math.sin(yaw);
    const project = (x,y,z) => {
      const depth = a*z + b*x, recoil = flash * (.09 + power*.19);
      const k = inspect ? 900/(9+depth) : 440/(4.55+depth-recoil);
      return [k*(a*x-b*z+(inspect ? 0 : narrow ? .72 : 1.54)),
        k*((inspect ? -.23 : 2.03)-y-depth*.28) + (inspect ? 0 : (h/scale-600)/2 - (narrow ? 68 : 0)), depth];
    };
    const faces = [];
    let priority = 0;
    function part(x,y,z,width,height,length,paint) {
      const corners = [];
      for (let i=0;i<8;i++) corners.push(project(x+(i&1?.5:-.5)*width,
        y+(i&2?.5:-.5)*height,z+(i&4?.5:-.5)*length));
      const face = (shade,...ids) => {
        const points = ids.map(i => corners[i]);
        faces.push([priority + points.reduce((d,p) => d+p[2],0), points, paint, shade]);
      };
      face(.32,0,2,6,4);
      if (!inspect) face(.16,0,1,3,2);
      if (inspect) face(.12,4,5,7,6);
      face(0,2,3,7,6);
    }
    // Stock, grip, receiver and ceramic cheek plates.
    part(0,-.17,-1.47,.65,.48,1.42,steel);
    part(0,-.27,-2.14,.72,.91,.26,dark);
    part(0,-.8,-.72,.38,1.08,.41,dark);
    for(let i=0;i<7;i++) part(0,-.64-i*.1,-.72,.41,.035,.43,steel);
    part(0,-.78,-.23,.14,.08,.59,steel);
    part(0,-.57,.04,.14,.46,.08,dark);
    part(0,-.56,-.27,.1,.25,.07,black);
    part(0,0,-.25,.84,.83,1.64,white);
    part(0,-.31,.96,.72,.23,2.4,dark);
    part(0,.01,1.38,.13,.14,2.04,colour);
    for (const sign of [-1,1]) {
      part(.33*sign,.08,1.51,.24,.43,2.15,steel);
      part(.33*sign,.31,1.52,.23,.055,1.84,white);
      part(.23*sign,.35,1.53,.045,.04,2,colour);
      part(.46*sign,.08,1.55,.055,.29,1.78,white);
      priority = inspect && sign < 0 ? -4 : 0;
      for(let j=0;j<6;j++) part(.49*sign,.08,.76+j*.107,.02,.22,.055,dark);
      priority = 0;
      part(.33*sign,.1,2.49,.28,.49,.21,dark);
    }
    part(0,-.48,2,.29,.26,.74,steel);
    part(0,-.48,2.34,.4,.36,.25,black);
    part(0,-.48,2.48,.3,.28,.05,light?'#ffffdd':steel);
    priority = inspect ? 0 : -8;
    part(0,.56,-.85,.88,.47,.45,dark);
    part(0,.56,-1.09,.79,.37,.04,black);
    priority = inspect ? -4 : 0;
    part(-.44,0,-.29,.08,.44,.88,black);
    for (const [,points,paint,shade] of faces.sort((l,r)=>r[0]-l[0])) {
      g.beginPath();
      for (const [x,y] of points) g.lineTo(x,y);
      g.closePath();
      g.fillStyle = paint;
      g.fill();
      g.fillStyle = 'rgba(0,8,18,'+shade+')';
      g.fill();
    }
    // Map the readout into the plane of the rear or side screen.
    const screen = (u,v) => inspect ? project(-.49,.19-v,.11-u) : project(u-.38,.735-v,-1.12);
    const [x,y] = screen(0,0), [r,t] = screen(.76,0), [l,d] = screen(0,.35);
    g.save();
    g.transform((r-x)/100,(t-y)/100,(l-x)/46,(d-y)/46,x,y);
    g.fillStyle = black;
    g.fillRect(0,0,100,46);
    g.fillStyle = ammo ? cyan : hot;
    g.font = 'bold 32px monospace';
    g.fillText(String(ammo).padStart(2,'0'),3,30);
    g.font = 'bold 13px monospace';
    g.fillStyle = colour;
    g.fillText(!ammo ? 'COOL' : charge==1 ? 'READY' : Math.floor(charge*100)+'%',48,25);
    g.fillStyle = steel;
    g.fillRect(4,35,92,6);
    g.fillStyle = hot;
    g.fillRect(4,35,92*charge,6);
    g.restore();
    if (inspect) return;
    if (ammo && charge || flash) {
      const [x,y] = project(0,.45,2.75);
      const radius = 4 + 30*(ammo ? charge : 0) + flash*11;
      g.shadowColor = colour;
      g.shadowBlur = 22*scale;
      for (const k of [1,.68]) {
        g.beginPath();
        g.arc(x,y,radius*k,0,7);
        g.fillStyle = k==1 ? colour : '#fff';
        g.fill();
      }
      g.shadowBlur = 0;
    }
    g.beginPath();
    g.arc(0,0,9,0,7);
    g.strokeStyle = '#fff';
    g.stroke();
    g.fillStyle = '#fff';
    g.fillRect(-1,-1,2,2);
  };
  return {overlay,drawGun,cyan,hot};
}
