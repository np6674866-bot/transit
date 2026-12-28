'use strict';
// Die gezeichneten Hintergründe. Feste Startwerte, damit jeder immer gleich aussieht.
const SCENES = (() => {
  const perm = new Uint8Array(512);
  const dice = seed => () => (seed = (seed * 16807) % 2147483647) / 2147483647;
  const rand = dice(20);
  const order = Array.from({ length: 256 }, (_, i) => i);
  for (let i = 255; i > 0; i--) { const j = Math.floor(rand() * (i + 1)); [order[i], order[j]] = [order[j], order[i]]; }
  for (let i = 0; i < 512; i++) perm[i] = order[i & 255];
  const fade = t => t * t * t * (t * (t * 6 - 15) + 10);
  const lerp = (a, b, t) => a + (b - a) * t;
  const grad = (h, x, y) => ((h & 1) ? -x : x) * ((h & 4) ? 1 : .5) + ((h & 2) ? -y : y) * ((h & 4) ? .5 : 1);
  const noise = (x, y) => {
    const X = Math.floor(x) & 255, Y = Math.floor(y) & 255;
    x -= Math.floor(x); y -= Math.floor(y);
    const u = fade(x), v = fade(y), a = perm[X] + Y, b = perm[X + 1] + Y;
    return lerp(lerp(grad(perm[a], x, y), grad(perm[b], x - 1, y), u), lerp(grad(perm[a + 1], x, y - 1), grad(perm[b + 1], x - 1, y - 1), u), v);
  };
  const fbm = (x, y) => noise(x, y) + noise(x * 2.1, y * 2.1) * .5 + noise(x * 4.3, y * 4.3) * .25;
  const fill = (c, W, H, ...stops) => {
    const g = c.createLinearGradient(0, 0, 0, H);
    stops.forEach(([at, color]) => g.addColorStop(at, color));
    c.fillStyle = g;
    c.fillRect(0, 0, W, H);
  };
  const glow = (c, x, y, r, ...stops) => {
    const g = c.createRadialGradient(x, y, 0, x, y, r);
    stops.forEach(([at, color]) => g.addColorStop(at, color));
    c.fillStyle = g;
    c.fillRect(x - r, y - r, 2 * r, 2 * r);
  };
  const skyline = (c, W, H, height, color, step = 3) => {
    c.beginPath();
    c.moveTo(-5, H + 5);
    for (let x = -5; x <= W + 5; x += step) c.lineTo(x, height(x));
    c.lineTo(W + 5, H + 5);
    c.closePath();
    c.fillStyle = color;
    c.fill();
  };
  const stars = (c, W, H, count, seed, dense) => {
    const r = dice(seed);
    for (let i = 0; i < count; i++) {
      const x = r() * W, y = r() * H, bright = Math.pow(r(), 6), pick = r();
      if (dense && pick > dense(x, y)) continue;
      c.globalAlpha = .25 + bright * .75;
      c.fillStyle = pick < .2 ? '#ffd9b8' : pick < .45 ? '#c3d5ff' : '#fff';
      c.beginPath();
      c.arc(x, y, .45 + bright * 1.2, 0, 7);
      c.fill();
    }
    c.globalAlpha = 1;
  };

  // Die Wurzel rundet den Grat ab, der bei |noise| = 0 sonst ein Knick wäre.
  const ridge = (x, y) => Math.pow(1 - Math.min(1, Math.sqrt(noise(x, y) ** 2 + .006) * 1.7), 2.6) * 1.35;
  const height = (x, z) => ridge(x * .85, z * .8) * .95 + ridge(x * 1.9 + 7, z * 1.7) * .3 + noise(x * 3.4, z * 3) * .16;

  const waves = (sky, ground, line) => (c, W, H) => {
    fill(c, W, H, ...sky);
    const rows = 60, step = 3;
    for (let r = 0; r < rows; r++) {
      const near = r / (rows - 1);                     // 0 = hinten, 1 = vorne
      const depth = 1 / (.32 + near);                  // Perspektive
      const base = H * (.1 + 1.2 * Math.pow(near, 1.12));
      const z = depth * 2.6;
      const points = [];
      for (let x = -20; x <= W + 20; x += step) {
        const wx = (x - W / 2) / H * (1.05 + depth * .55) + 40;
        const valley = .5 + .75 * Math.min(1, Math.abs(x / W - .47) * 2.1);
        points.push([x, base - height(wx, z + 3) * H * .3 * valley * (.5 + near * .75)]);
      }
      const path = new Path2D();
      points.forEach(([x, y], i) => (i ? path.lineTo(x, y) : path.moveTo(x, y)));
      const body = new Path2D(path);
      body.lineTo(W + 20, H + 400); body.lineTo(-20, H + 400); body.closePath();
      const shade = Math.round(24 - near * 8);
      c.fillStyle = `rgb(${ground.map(g => g + shade)})`;
      c.fill(body);
      // Schärfe liegt in der Bildmitte; vorne und hinten verschwimmen die Linien.
      const blur = near < .3 ? (.3 - near) / .3 : near > .86 ? (near - .86) / .14 : 0;
      const alpha = near < .3 ? .16 + near * 1.6 : .9 - blur * .35;
      for (const [width, a] of [[1.4 + blur * 5, alpha * .22], [1.25 + near * .5 + blur * 1.2, alpha * (1 - blur * .45)]]) {
        c.strokeStyle = `rgba(${line(near)},${a})`;
        c.lineWidth = width;
        c.stroke(path);
      }
    }
    const top = c.createLinearGradient(0, 0, 0, H * .32);
    top.addColorStop(0, '#0b0d13b0'); top.addColorStop(1, '#0b0d1300');
    c.fillStyle = top; c.fillRect(0, 0, W, H * .32);
  };
  const mix = (a, b) => t => a.map((v, i) => Math.round(v + (b[i] - v) * t));

  // Höhenlinien von oben, wie auf einer Wanderkarte.
  const map = (c, W, H) => {
    fill(c, W, H, [0, '#101a19'], [1, '#0b1112']);
    const cell = 6, k = 1 / Math.max(420, H * .62);
    const cols = Math.ceil(W / cell) + 1, rows = Math.ceil(H / cell) + 1;
    const field = new Float32Array(cols * rows);
    for (let j = 0; j < rows; j++) for (let i = 0; i < cols; i++) field[j * cols + i] = fbm(i * cell * k + 3.3, j * cell * k + 8.1);
    for (let n = -17; n <= 17; n++) {
      const level = n * .055, major = n % 5 === 0;
      c.beginPath();
      for (let j = 0; j < rows - 1; j++) for (let i = 0; i < cols - 1; i++) {
        const a = field[j * cols + i] - level, b = field[j * cols + i + 1] - level;
        const d = field[(j + 1) * cols + i] - level, e = field[(j + 1) * cols + i + 1] - level;
        const cut = [];
        if (a * b < 0) cut.push([i + a / (a - b), j]);
        if (b * e < 0) cut.push([i + 1, j + b / (b - e)]);
        if (d * e < 0) cut.push([i + d / (d - e), j + 1]);
        if (a * d < 0) cut.push([i, j + a / (a - d)]);
        for (let q = 0; q + 1 < cut.length; q += 2) {
          c.moveTo(cut[q][0] * cell, cut[q][1] * cell);
          c.lineTo(cut[q + 1][0] * cell, cut[q + 1][1] * cell);
        }
      }
      c.lineWidth = major ? 1.7 : .9;
      c.strokeStyle = major ? '#8fc7a9b8' : '#8fc7a955';
      c.stroke();
    }
  };

  const aurora = (c, W, H) => {
    fill(c, W, H, [0, '#050a1c'], [.6, '#0c2437'], [1, '#10343f']);
    stars(c, W, H * .7, 420, 77);
    c.globalCompositeOperation = 'lighter';
    for (const [seed, y, hue, power] of [[1.7, .5, 150, .075], [6.2, .4, 168, .06], [11.4, .58, 128, .05], [15.9, .34, 285, .045]]) {
      for (let x = 0; x < W; x += 3) {
        const t = x / H;
        const foot = H * (y + noise(t * 1.1 + seed, seed) * .3);
        const tall = H * (.2 + .24 * (noise(t * 2.3, seed * 2) + .5) + .08 * noise(t * 19, seed));
        const strength = Math.max(0, power * (1 + noise(t * 1.6 + 5, seed) * 1.6) * (.8 + .5 * noise(t * 26, seed * 3)));
        const g = c.createLinearGradient(0, foot - tall, 0, foot + H * .035);
        g.addColorStop(0, `hsla(${hue + 45},90%,60%,0)`);
        g.addColorStop(.72, `hsla(${hue + 8},85%,58%,${strength * 1.6})`);
        g.addColorStop(.93, `hsla(${hue},90%,66%,${strength * 3.4})`);
        g.addColorStop(1, `hsla(${hue},90%,60%,0)`);
        c.fillStyle = g;
        c.fillRect(x - 3, foot - tall, 9, tall + H * .035);
      }
    }
    c.globalCompositeOperation = 'source-over';
    skyline(c, W, H, x => H * (.8 - ridge(x / H * 1.3 + 2, 1.4) * .13 + noise(x / H * 9, 2) * .02), '#0a1a24');
    skyline(c, W, H, x => H * (.9 - ridge(x / H * 1.7 + 8, 5.2) * .13 + noise(x / H * 14, 7) * .015), '#050d14');
  };

  const night = (c, W, H) => {
    fill(c, W, H, [0, '#070a18'], [.65, '#141a37'], [1, '#3a2f4d']);
    const band = (x, y) => Math.exp(-Math.pow((y - H * (.78 - x / W * .72) + noise(x / H * 2, 3) * H * .1) / (H * .15), 2));
    const r = dice(5);
    for (let i = 0; i < 900; i++) {
      const x = r() * W, y = r() * H, b = band(x, y) * (.55 + fbm(x / H * 3, y / H * 3));
      if (b > .12) glow(c, x, y, H * (.03 + r() * .06), [0, `rgba(${r() < .4 ? '205,165,190' : '140,160,225'},${b * .055})`], [1, 'rgba(120,140,220,0)']);
    }
    stars(c, W, H, 1500, 31);
    stars(c, W, H, 5200, 90, (x, y) => band(x, y) * .75);
    skyline(c, W, H, x => H * (.86 - ridge(x / H * 1.1 + 5, 2.7) * .12 + noise(x / H * 10, 1) * .018), '#0c0e1e');
    const t = dice(12);
    let edge = 0;
    const trees = [];
    while (edge < W + 30) { trees.push([edge, H * (.035 + t() * .06)]); edge += H * (.008 + t() * .02); }
    c.fillStyle = '#04050c';
    c.fillRect(0, H * .955, W, H * .05);
    for (const [x, h] of trees) for (let k = 0; k < 4; k++) {
      const y = H * .965 - h * (k * .22), w = h * (.27 - k * .055);
      c.beginPath(); c.moveTo(x - w, y); c.lineTo(x, y - h * .42); c.lineTo(x + w, y); c.fill();
    }
  };

  // Wald im Morgennebel: Reihen von Tannen, nach vorn dunkler.
  const forest = (c, W, H) => {
    fill(c, W, H, [0, '#7d95a1'], [.45, '#b9c4c0'], [1, '#d9d6c6']);
    glow(c, W * .32, H * .36, H * .55, [0, '#fff6dcb0'], [1, '#fff6dc00']);
    const tones = [[150, 169, 170], [112, 137, 141], [74, 101, 108], [40, 63, 72], [15, 29, 36]];
    tones.forEach((tone, i) => {
      const r = dice(40 + i), base = x => H * (.5 + i * .115) - noise(x / H * (1.3 - i * .1) + i * 7, i) * H * .14;
      const grow = H * (.05 + i * .035);
      c.fillStyle = `rgb(${tone})`;
      for (let x = -grow; x < W + grow; x += grow * (.16 + r() * .22)) {
        const h = grow * (.7 + r() * .9), foot = base(x) + grow * .2;
        c.fillRect(x - h * .24, foot - 1, h * .48, H);
        for (let k = 0; k < 5; k++) {
          const y = foot - h * k * .19, w = h * (.24 - k * .042);
          c.beginPath(); c.moveTo(x - w, y); c.lineTo(x, y - h * .34); c.lineTo(x + w, y); c.fill();
        }
      }
      skyline(c, W, H, base, `rgb(${tone})`);
      if (i < 4) {
        const mist = c.createLinearGradient(0, H * (.5 + i * .115), 0, H * (.72 + i * .115));
        mist.addColorStop(0, '#d3d8d200'); mist.addColorStop(1, '#d3d8d28c');
        c.fillStyle = mist; c.fillRect(0, H * (.5 + i * .115), W, H);
      }
    });
    const top = c.createLinearGradient(0, 0, 0, H * .5);
    top.addColorStop(0, '#1c2d38b0'); top.addColorStop(1, '#1c2d3800');
    c.fillStyle = top; c.fillRect(0, 0, W, H * .5);
  };

  // Linien, die einem gedachten Wind folgen.
  const flow = (c, W, H) => {
    fill(c, W, H, [0, '#17121f'], [1, '#0d0c14']);
    const r = dice(23), k = 1.15 / H, count = Math.round(W * H / 620);
    const tint = mix([240, 92, 104], [250, 196, 120]);
    c.lineWidth = 1.1;
    for (let i = 0; i < count; i++) {
      let x = r() * W * 1.1 - W * .05, y = r() * H * 1.1 - H * .05;
      const shade = noise(x * k * 1.4 + 9, y * k * 1.4) + .5;
      c.beginPath(); c.moveTo(x, y);
      for (let n = 0; n < 26; n++) {
        const angle = fbm(x * k, y * k) * 4.2;
        x += Math.cos(angle) * 5; y += Math.sin(angle) * 5;
        c.lineTo(x, y);
      }
      c.strokeStyle = `rgba(${tint(Math.max(0, Math.min(1, shade)))},${.1 + r() * .34})`;
      c.stroke();
    }
  };

  // --- Schlicht ---------------------------------------------------------------
  const plain = (...stops) => (c, W, H) => fill(c, W, H, ...stops);
  const softLight = (ground, ...lights) => (c, W, H) => {
    fill(c, W, H, [0, ground], [1, ground]);
    for (const [x, y, r, color] of lights) glow(c, W * x, H * y, Math.max(W, H) * r, [0, color], [1, color.slice(0, 7) + '00']);
  };
  const dots = (c, W, H) => {
    fill(c, W, H, [0, '#15171d'], [1, '#0e1015']);
    for (let y = 14; y < H; y += 28) for (let x = 14; x < W; x += 28) {
      const near = Math.exp(-(Math.pow(x / W - .5, 2) * 5 + Math.pow(y / H - .62, 2) * 7));
      c.fillStyle = `rgba(233,227,211,${.07 + near * .3})`;
      c.beginPath(); c.arc(x, y, 1.3, 0, 7); c.fill();
    }
  };
  const rings = (c, W, H) => {
    fill(c, W, H, [0, '#12181f'], [1, '#0c1015']);
    const reach = Math.hypot(W, H);
    for (let r = H * .08, i = 0; r < reach; r += H * .055, i++) {
      c.strokeStyle = `rgba(150,190,215,${Math.max(.03, .3 - i * .012)})`;
      c.lineWidth = 1.2;
      c.beginPath(); c.arc(W * .5, H * 1.06, r, 0, 7); c.stroke();
    }
  };
  const slats = (c, W, H) => {
    fill(c, W, H, [0, '#17191e'], [1, '#17191e']);
    const w = Math.max(60, W / 16);
    c.save();
    c.transform(1, 0, -.35, 1, 0, 0);
    for (let x = 0; x < W + H * .4; x += w) {
      const g = c.createLinearGradient(x, 0, x + w, 0);
      g.addColorStop(0, '#ffffff12'); g.addColorStop(1, '#0000004d');
      c.fillStyle = g;
      c.fillRect(x, 0, w, H);
    }
    c.restore();
  };

  return {
    waves: ['Wellen', waves([[0, '#1b1e25'], [.35, '#14161c'], [1, '#0c0d12']], [1, 2, 7], mix([233, 227, 211], [233, 227, 211]))],
    ember: ['Glut', waves([[0, '#2a1420'], [.4, '#1c0f17'], [1, '#12090e']], [9, 0, 4], mix([150, 70, 130], [255, 158, 92]))],
    tide: ['Gezeiten', waves([[0, '#0c1f33'], [.4, '#0a1626'], [1, '#070d18']], [0, 5, 16], mix([92, 110, 235], [110, 232, 214]))],
    map: ['Höhenkarte', map],
    aurora: ['Polarlicht', aurora],
    night: ['Sternennacht', night],
    forest: ['Nebelwald', forest],
    flow: ['Strömung', flow],
    black: ['Schwarz', plain([0, '#000'], [1, '#000']), true],
    graphite: ['Graphit', plain([0, '#2a2c31'], [1, '#141519']), true],
    dusk: ['Dämmerung', plain([0, '#1a2140'], [.55, '#463a63'], [1, '#8d5a6c']), true],
    haze: ['Schimmer', softLight('#0d1118', [.15, .1, .5, '#2f5d8a80'], [.9, .95, .55, '#6b3f7a80']), true],
    dots: ['Punkte', dots, true],
    rings: ['Ringe', rings, true],
    slats: ['Lamellen', slats, true],
  };
})();

/** Malt eine Szene und gibt sie als fertiges Bild zurück; die große Zeichenfläche wird gleich wieder frei. */
const paintScene = async (name, width, height, scale) => {
  const canvas = document.createElement('canvas');
  canvas.width = Math.round(width * scale);
  canvas.height = Math.round(height * scale);
  const c = canvas.getContext('2d');
  c.scale(scale, scale);
  SCENES[name][1](c, width, height);
  const blob = await new Promise(done => canvas.toBlob(done, 'image/jpeg', .92));
  canvas.width = canvas.height = 0;
  return blob;
};

/** Echte Fotos: Name, Fotograf. Herkunft und Lizenzen stehen in der LIESMICH. */
const PHOTOS = {
  halfdome: ['Half Dome', 'Pexels'],
  valley: ['Yosemite-Tal', 'Aniket Deole'],
  dolomites: ['Dolomiten', 'Unsplash'],
  canyon: ['Schlucht', 'Ashim D’Silva'],
  pier: ['Steg', 'Unsplash'],
  surf: ['Brandung', 'Nattu Adnan'],
  fern: ['Farn', 'Unsplash'],
  bloom: ['Blüte', 'TJ Holowaychuk'],
  earth: ['Erde', 'SpaceX'],
};
