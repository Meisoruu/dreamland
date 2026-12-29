// Объёмные иконки инструментов: снимок той же модели, что в руке. Рисуются один раз при загрузке, без видеокарты:
// маленький растеризатор с буфером глубины. Инструмент без модели (ножницы) — выдавленный из плоской иконки.

export const ICON_PX = 128;
const FINE = 2;                          // во столько раз крупнее рисуем, потом усредняем: ровные края
const LIGHT = [-0.42, 0.62, 0.66];       // свет сверху-слева, как у иконок блоков
const icons = new Map();                 // id → canvas
export const toolIcon = (id) => icons.get(id) ?? null;

const turn = (yaw, tilt, roll) => {
  const [a, b, c] = [yaw, tilt, roll].map((v) => [Math.cos(v), Math.sin(v)]);
  // Сначала поворот вокруг рукояти, затем наклон рукояти вправо, затем взгляд чуть сверху
  return ([x, y, z]) => {
    [x, z] = [x * a[0] + z * a[1], z * a[0] - x * a[1]];
    [x, y] = [x * c[0] - y * c[1], x * c[1] + y * c[0]];
    [y, z] = [y * b[0] - z * b[1], y * b[1] + z * b[0]];
    return [x, y, z];
  };
};

// mesh: { position, uv, index } — массивы; texture: { data, width, height } (RGBA, v сверху вниз).
// Возвращает RGBA size×size
export function renderIcon({ position, uv, index }, texture, { yaw = -0.6, tilt = 0.32, roll = -0.8, short = 1 } = {}, size = ICON_PX) {
  const N = size * FINE, spin = turn(yaw, tilt, roll), pts = [];
  const min = [1e9, 1e9], max = [-1e9, -1e9];
  for (let i = 0; i < position.length; i += 3) {
    const p = spin([position[i], position[i + 1] * short, position[i + 2]]);
    pts.push(p);
    for (const k of [0, 1]) { min[k] = Math.min(min[k], p[k]); max[k] = Math.max(max[k], p[k]); }
  }
  const scale = (N * 0.94) / Math.max(max[0] - min[0], max[1] - min[1]);
  const X = pts.map((p) => N / 2 + (p[0] - (min[0] + max[0]) / 2) * scale), Y = pts.map((p) => N / 2 - (p[1] - (min[1] + max[1]) / 2) * scale);
  const depth = new Float32Array(N * N).fill(-1e9), fine = new Float32Array(N * N * 4);
  const count = index ? index.length : pts.length;
  for (let t = 0; t < count; t += 3) {
    const [a, b, c] = [0, 1, 2].map((k) => (index ? index[t + k] : t + k));
    const area = (X[b] - X[a]) * (Y[c] - Y[a]) - (X[c] - X[a]) * (Y[b] - Y[a]);
    if (area >= 0) continue; // задняя сторона (на экране y вниз)
    const P = pts[a], u = [0, 1, 2].map((k) => pts[b][k] - P[k]), v = [0, 1, 2].map((k) => pts[c][k] - P[k]);
    const n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]], len = Math.hypot(...n) || 1;
    const shade = 0.62 + 0.62 * Math.max(0, (n[0] * LIGHT[0] + n[1] * LIGHT[1] + n[2] * LIGHT[2]) / len);
    const x0 = Math.max(0, Math.floor(Math.min(X[a], X[b], X[c]))), x1 = Math.min(N - 1, Math.ceil(Math.max(X[a], X[b], X[c])));
    const y0 = Math.max(0, Math.floor(Math.min(Y[a], Y[b], Y[c]))), y1 = Math.min(N - 1, Math.ceil(Math.max(Y[a], Y[b], Y[c])));
    for (let y = y0; y <= y1; y++) for (let x = x0; x <= x1; x++) {
      const px = x + 0.5, py = y + 0.5;
      const wb = ((px - X[a]) * (Y[c] - Y[a]) - (X[c] - X[a]) * (py - Y[a])) / area;
      const wc = ((X[b] - X[a]) * (py - Y[a]) - (px - X[a]) * (Y[b] - Y[a])) / area, wa = 1 - wb - wc;
      if (wa < -1e-6 || wb < -1e-6 || wc < -1e-6) continue;
      const z = wa * P[2] + wb * pts[b][2] + wc * pts[c][2], i = y * N + x;
      if (z <= depth[i]) continue;
      const tu = wa * uv[a * 2] + wb * uv[b * 2] + wc * uv[c * 2], tv = wa * uv[a * 2 + 1] + wb * uv[b * 2 + 1] + wc * uv[c * 2 + 1];
      const wrap = (q, s) => Math.min(s - 1, Math.floor((q - Math.floor(q)) * s));
      const j = (wrap(tv, texture.height) * texture.width + wrap(tu, texture.width)) * 4;
      if (texture.data[j + 3] < 128) continue;
      depth[i] = z;
      for (let k = 0; k < 3; k++) fine[i * 4 + k] = Math.min(255, texture.data[j + k] * shade);
      fine[i * 4 + 3] = 1;
    }
  }
  const out = new Uint8ClampedArray(size * size * 4);
  for (let y = 0; y < size; y++) for (let x = 0; x < size; x++) {
    const sum = [0, 0, 0, 0];
    for (let q = 0; q < FINE * FINE; q++) {
      const i = ((y * FINE + Math.floor(q / FINE)) * N + x * FINE + (q % FINE)) * 4;
      for (let k = 0; k < 4; k++) sum[k] += fine[i + k];
    }
    const o = (y * size + x) * 4;
    if (sum[3]) for (let k = 0; k < 3; k++) out[o + k] = sum[k] / sum[3];
    out[o + 3] = (sum[3] / (FINE * FINE)) * 255;
  }
  return out;
}

// Плоская картинка { data, width, height } → объёмная: каждая непустая точка — кубик, без граней между соседями
export function extrude({ data, width, height }, deep = 2) {
  const position = [], uv = [], index = [];
  const full = (x, y) => x >= 0 && y >= 0 && x < width && y < height && data[(y * width + x) * 4 + 3] > 127;
  const quad = (x, y, corners) => {
    const at = position.length / 3;
    for (const [a, b, c] of corners) {
      position.push(x + a - width / 2, height / 2 - y - b, (c - 0.5) * deep);
      uv.push((x + 0.5) / width, (y + 0.5) / height);
    }
    index.push(at, at + 1, at + 2, at, at + 2, at + 3);
  };
  for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) {
    if (!full(x, y)) continue;
    quad(x, y, [[0, 1, 1], [1, 1, 1], [1, 0, 1], [0, 0, 1]]);
    quad(x, y, [[1, 1, 0], [0, 1, 0], [0, 0, 0], [1, 0, 0]]);
    if (!full(x - 1, y)) quad(x, y, [[0, 1, 0], [0, 1, 1], [0, 0, 1], [0, 0, 0]]);
    if (!full(x + 1, y)) quad(x, y, [[1, 1, 1], [1, 1, 0], [1, 0, 0], [1, 0, 1]]);
    if (!full(x, y - 1)) quad(x, y, [[0, 0, 1], [1, 0, 1], [1, 0, 0], [0, 0, 0]]);
    if (!full(x, y + 1)) quad(x, y, [[0, 1, 0], [1, 1, 0], [1, 1, 1], [0, 1, 1]]);
  }
  return { position, uv, index };
}

function pixelsOf(image) {
  const c = document.createElement('canvas');
  c.width = image.width;
  c.height = image.height;
  const ctx = c.getContext('2d', { willReadFrequently: true });
  ctx.drawImage(image, 0, 0);
  return ctx.getImageData(0, 0, c.width, c.height);
}

function keep(id, rgba) {
  const c = document.createElement('canvas');
  c.width = c.height = ICON_PX;
  c.getContext('2d').putImageData(new ImageData(rgba, ICON_PX, ICON_PX), 0, 0);
  icons.set(id, c);
}

// geo — BufferGeometry модели, image — её текстура, view — поворот
export function bakeModel(id, geo, image, view) {
  if (icons.has(id)) return;
  keep(id, renderIcon({ position: geo.attributes.position.array, uv: geo.attributes.uv.array, index: geo.index?.array }, pixelsOf(image), view));
}
export function bakeFlat(id, canvas) {
  if (!icons.has(id)) keep(id, renderIcon(extrude(pixelsOf(canvas)), pixelsOf(canvas), { yaw: 0.45, tilt: 0.3, roll: 0 }));
}
