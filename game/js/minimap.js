// Мини-карта в углу экрана: рельеф сверху, стрелка игрока, стороны света, метки существ и игроков,
// на табличках — биом, время и координаты. Данные считает minimap-logic.js.

import { SKULL } from './grave-markers.js';
import { MapStore, ZOOMS, composeCave, project, clockText } from './minimap-logic.js';

export { ZOOMS };
const SCALE = 4;             // точек холста на блок: рисунок сначала увеличивается ровно, потом сглаживается
const FRAME = 1 / 30;        // с между перерисовками
const SURVEY_MS = 1.2;       // мс на съёмку чанков за кадр
const CAVE_EVERY = 0.4;      // с между пересчётами пещеры
const MOB_RANGE = 40;        // блоков: дальше существ на карте нет
const SIDES = [['С', 0, -1], ['В', 1, 0], ['Ю', 0, 1], ['З', -1, 0]];

const skull = new Path2D(SKULL);
const layer = (size) => Object.assign(document.createElement('canvas'), { width: size, height: size });

export class Minimap {
  // world — мир клиента; read() → { x, y, z, yaw, time, dayLength, light, covered, biome, graves, players, sheep, enemies }
  constructor(world, read) {
    this.world = world;
    this.read = read;
    this.store = new MapStore();
    this.t = this.caveT = 0;
    this.drawn = '';
    this.texts = {};
    this.zoom = 1;
    this.mode = 'north';
    this.visible = true;
    const el = (this.el = document.createElement('div'));
    el.id = 'minimap';
    el.setAttribute('aria-hidden', 'true');
    el.innerHTML = '<div class="mm-title"></div><div class="mm-dial"><canvas></canvas></div><div class="mm-clock"><i></i><span></span></div><div class="mm-pos"></div>';
    [this.title, this.dial, this.clock, this.pos] = el.children;
    this.canvas = this.dial.firstChild;
    this.ctx = this.canvas.getContext('2d');
    document.getElementById('hud').append(el);
  }

  setMode(mode, zoom) {
    this.mode = mode;
    this.zoom = zoom;
    this.drawn = '';
    this.#show();
  }

  setVisible(on) {
    if (this.visible === on) return;
    this.visible = on;
    this.#show();
  }

  #show() {
    this.el.hidden = this.mode === 'off' || !this.visible;
  }

  // Снять ближние новые и изменившиеся чанки, не дольше SURVEY_MS
  #survey(x, z) {
    const start = performance.now(), pcx = Math.floor(x / 16), pcz = Math.floor(z / 16);
    for (const [dx, dz] of this.world.offsets) {
      const c = this.world.getChunk(pcx + dx, pcz + dz);
      if (!c?.ready) continue;
      const old = this.store.get(c.cx, c.cz);
      if (old?.chunk === c.data && old.version === c.version) continue;
      this.store.update(c);
      if (performance.now() - start > SURVEY_MS) return;
    }
  }

  update(dt) {
    if (this.el.hidden) return;
    this.t += dt;
    this.caveT += dt;
    if (this.t < FRAME) return;
    this.t = 0;
    const s = this.read();
    this.#survey(s.x, s.z);
    if ((this.tick = (this.tick ?? 0) + 1) % 300 === 0) this.store.release((key) => this.world.chunks.has(key));
    const range = s.covered ? ZOOMS[0] : ZOOMS[this.zoom];
    this.#base(s, range);
    this.#draw(s, range);
    this.#labels(s);
  }

  // Рисунок местности; меняется, только когда игрок перешёл на другой блок или изменилась карта
  #base(s, range) {
    const bx = Math.floor(s.x), by = Math.floor(s.y), bz = Math.floor(s.z), size = range * 2 + 4;
    if (s.covered && this.wasCovered && this.caveT < CAVE_EVERY) return;
    const id = s.covered ? `cave${this.caveT}` : `${bx},${bz},${range},${this.store.revision}`;
    if (id === this.drawn) return;
    this.drawn = id;
    this.wasCovered = s.covered;
    this.caveT = 0;
    if (this.small?.width !== size) {
      this.small = layer(size);
      this.big = layer(size * SCALE);
      this.pixels = new ImageData(size, size);
    }
    this.x0 = bx - size / 2;
    this.z0 = bz - size / 2;
    if (s.covered) composeCave((x, y, z) => this.world.getBlock(x, y, z), bx, by, bz, size, this.pixels.data);
    else this.store.compose(this.x0, this.z0, size, this.pixels.data);
    this.small.getContext('2d').putImageData(this.pixels, 0, 0);
    const g = this.big.getContext('2d');
    g.imageSmoothingEnabled = false;
    g.clearRect(0, 0, this.big.width, this.big.height);
    g.drawImage(this.small, 0, 0, this.big.width, this.big.height);
  }

  #draw(s, range) {
    const css = this.dial.clientWidth, dpr = Math.min(2, window.devicePixelRatio || 1), px = Math.round(css * dpr);
    if (!px) return;
    if (this.canvas.width !== px) this.canvas.width = this.canvas.height = px;
    const g = this.ctx, R = px / 2, u = px / 176, turn = this.mode === 'rotate' ? s.yaw : 0;
    g.setTransform(1, 0, 0, 1, 0, 0);
    g.globalAlpha = 1;
    // Неизведанное — тёмный лесной камень с редкой сеткой
    g.fillStyle = s.covered ? '#101614' : '#1c2f29';
    g.fillRect(0, 0, px, px);
    g.save();
    g.translate(R, R);
    g.rotate(turn);
    const k = R / range;
    g.imageSmoothingEnabled = true;
    g.imageSmoothingQuality = 'high';
    const w = this.small.width * k;
    g.drawImage(this.big, (this.x0 - s.x) * k, (this.z0 - s.z) * k, w, w);
    g.restore();
    // Ночью карта темнеет вместе с миром, но остаётся читаемой
    const night = s.covered ? 0 : (1 - Math.min(1, s.light)) * 0.42;
    if (night > 0.01) { g.fillStyle = `rgba(13,22,52,${night.toFixed(3)})`; g.fillRect(0, 0, px, px); }
    const rim = g.createRadialGradient(R, R, R * 0.68, R, R, R);
    rim.addColorStop(0, 'rgba(8,16,13,0)');
    rim.addColorStop(1, 'rgba(8,16,13,0.62)');
    g.fillStyle = rim;
    g.fillRect(0, 0, px, px);

    const dot = (p, color, size, far) => {
      const m = project(p.x - s.x, p.z - s.z, range, turn);
      if (m.edge && !far) return;
      g.beginPath();
      g.arc(R + m.x * R, R + m.y * R, (m.edge ? size * 0.75 : size) * u, 0, Math.PI * 2);
      g.fillStyle = color;
      g.strokeStyle = '#101b17';
      g.lineWidth = 1.6 * u;
      g.stroke();
      g.fill();
    };
    const near = (p) => Math.hypot(p.x - s.x, p.z - s.z) < MOB_RANGE && Math.abs(p.y - s.y) < 10;
    for (const p of s.sheep) if (near(p)) dot(p, '#f5f1e2', 2.4);
    for (const p of s.enemies) if (near(p)) dot(p, '#e8483c', 3);
    for (const p of s.players) dot(p, '#59c8ff', 3.6, true);
    // Места смерти: череп; далёкое — у обода, в той стороне, куда идти
    for (const p of s.graves) {
      const m = project(p.x - s.x, p.z - s.z, range, turn), k = (m.edge ? 0.95 : 1.1) * u;
      g.save();
      g.translate(R + m.x * R * (m.edge ? 0.93 : 1), R + m.y * R * (m.edge ? 0.93 : 1));
      g.scale(k, k);
      g.translate(-8, -7.5);
      g.lineWidth = 3.6;
      g.lineJoin = 'round';
      g.strokeStyle = '#3a160c';
      g.stroke(skull);
      g.fillStyle = '#ffb14a';
      g.fill(skull);
      g.fillStyle = '#3a160c';
      for (const ex of [5.7, 10.3]) { g.beginPath(); g.arc(ex, 7, 1.6, 0, Math.PI * 2); g.fill(); }
      g.restore();
    }

    // Буквы сторон света у обода
    g.textAlign = 'center';
    g.textBaseline = 'middle';
    g.font = `800 ${13 * u}px system-ui, "Segoe UI", sans-serif`;
    g.lineWidth = 3.4 * u;
    g.lineJoin = 'round';
    g.strokeStyle = '#14231e';
    for (const [name, x, z] of SIDES) {
      const c = Math.cos(turn), n = Math.sin(turn), r = R - 23 * u;
      const lx = R + (x * c - z * n) * r, ly = R + (x * n + z * c) * r + u * 0.5;
      g.strokeText(name, lx, ly);
      g.fillStyle = name === 'С' ? '#ffcf70' : '#f6ecd2';
      g.fillText(name, lx, ly);
    }

    // Стрелка игрока
    g.translate(R, R);
    g.rotate(turn - s.yaw);
    g.beginPath();
    g.moveTo(0, -8.5 * u);
    g.lineTo(6.2 * u, 6.8 * u);
    g.lineTo(0, 3.4 * u);
    g.lineTo(-6.2 * u, 6.8 * u);
    g.closePath();
    g.lineWidth = 3 * u;
    g.strokeStyle = '#14231e';
    g.stroke();
    g.fillStyle = '#fff6dc';
    g.fill();
    g.beginPath();
    g.moveTo(0, -8.5 * u);
    g.lineTo(6.2 * u, 6.8 * u);
    g.lineTo(0, 3.4 * u);
    g.closePath();
    g.fillStyle = '#efc05f';
    g.fill();
  }

  #text(key, el, value) {
    if (this.texts[key] === value) return;
    this.texts[key] = value;
    el.textContent = value;
  }

  #labels(s) {
    this.#text('title', this.title, s.covered ? 'Подземелье' : s.biome);
    this.#text('clock', this.clock.lastChild, clockText(s.time, s.dayLength));
    this.clock.classList.toggle('night', s.time / s.dayLength >= 0.5);
    this.#text('pos', this.pos, `${Math.floor(s.x)}  ${Math.floor(s.z)}  ↕${Math.floor(s.y - this.world.gen.offset)}`);
  }

  dispose() {
    this.el.remove();
  }
}
