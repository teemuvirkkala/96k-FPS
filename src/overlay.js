export function createOverlay(c) {
  const overlay = document.createElement('canvas'), g = overlay.getContext('2d');
  overlay.style.cssText = 'inset:0;pointer-events:none';
  c.after(overlay);
  const cyan = '#52edff', hot = '#ffae36';
  const drawGun = (w, h, charge, flash, power) => {
    if (overlay.width != w || overlay.height != h) overlay.width = w, overlay.height = h;
    g.resetTransform();
    g.clearRect(0, 0, w, h);
    const scale = Math.min(w, h) / 600;
    g.setTransform(scale, 0, 0, scale, w / 2, h / 2);
    const colour = charge || power && flash ? hot : cyan;
    const ring = (x, y, radius, width, paint, fraction = 1) => {
      g.beginPath();
      g.arc(x, y, radius, -Math.PI / 2, (2 * fraction - .5) * Math.PI);
      g.strokeStyle = paint;
      g.lineWidth = width;
      g.stroke();
    };
    ring(0, 0, 10, 3, '#00151faa');
    ring(0, 0, 10, 1, '#fff');
    ring(0, 0, 1, 2, '#fff');
    if (charge) ring(0, 0, 13, 3, colour, charge);
    // Two tapered rails around an exposed plasma channel.
    const recoil = flash * (8 + 14 * power);
    const x = 119 + recoil, y = h / scale / 2 - 169 + recoil;
    if (flash) {
      g.globalAlpha = flash;
      g.strokeStyle = colour;
      g.lineWidth = 6 + 13 * power;
      g.beginPath();
      g.moveTo(x, y);
      g.lineTo(0, 0);
      g.stroke();
      g.strokeStyle = 'white';
      g.lineWidth /= 3;
      g.stroke();
      ring(0, 0, 6 + (1 - flash) * (18 + 34 * power), 3, colour);
      g.globalAlpha = 1;
    }
    g.translate(x, y);
    g.transform(1, -.14, .68, 1, 0, 0);
    const plate = (paint, ...points) => {
      g.beginPath();
      for (let i = 0; i < points.length; i += 2) g.lineTo(points[i], points[i+1]);
      g.fillStyle = paint;
      g.fill();
    };
    plate('#081017', -32, 3, 32, 3, 86, 230, -86, 230);
    plate(colour, -8, 0, 8, 0, 22, 104, -22, 104);
    plate('#efffff', -3, 0, 3, 0, 9, 104, -9, 104);
    for (let i = 0; i < 2; i++) {
      g.scale(-1, 1);
      plate('#17212b', 9, 11, 16, -12, 31, -12, 42, 0, 76, 158, 26, 111);
      plate('#637587', 16, -12, 31, -12, 51, 85, 25, 85);
      plate('#a8bbc6', 16, -12, 20, -12, 30, 85, 25, 85);
      plate('#293944', 31, -12, 42, 0, 64, 99, 51, 85);
      for (let j = 0; j < 5; j++) {
        const a = 12 + j * 13, b = 20 + j * 1.6;
        plate(j < charge * 5 ? hot : '#101923', b, a, b+14, a, b+16, a+6, b+1, a+6);
      }
    }
    plate('#394956', -72, 111, -51, 84, 51, 84, 72, 111, 95, 220, -95, 220);
    plate('#101820', -72, 111, -47, 94, 47, 94, 72, 111, 88, 220, -88, 220);
    ring(0, 146, 39, 8, '#45596b');
    ring(0, 146, 31, 3, cyan);
    ring(0, 146, 31, 6, hot, charge);
    g.shadowColor = colour;
    g.shadowBlur = 16 * scale;
    ring(0, 146, 12, 10, colour);
    if (charge || flash) ring(0, 0, 3 + 12 * charge, 6 + 14 * charge, colour);
    g.shadowBlur = 0;
  };
  return {overlay, drawGun, cyan, hot};
}
