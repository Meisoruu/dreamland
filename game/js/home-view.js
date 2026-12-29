import { HOME, DIR, rotateXZ } from './home-models.js';
import { OPAQUE, GLASS } from './blocks.js';
import { soundPan, distanceGain } from './sound-logic.js';
import { CHUNK } from './config.js';

// Меняются только диапазоны вершин подвижных частей внутри готовой геометрии чанка.
function pose(attr, r, h, t) {
  const { x, y, z, part, a, base } = r;
  const chest = h.item === 'chest',
    gate = h.item === 'gate';
  const right = gate ? part === 2 : h.right;
  const [u, v] = rotateXZ(chest ? 8 : gate ? (right ? 15 : 1) : right ? 14 : 2, chest ? 1 : gate ? 8 : 13.5, h.d);
  const ox = x + u / 16,
    oz = z + v / 16,
    oy = y + 9 / 16;
  const [dx, dz] = DIR[h.d];
  const angle = t * (chest ? 1.43 : (Math.PI / 2) * (right ? 1 : -1));
  const c = Math.cos(angle),
    s = Math.sin(angle);
  for (let j = 0; j < base.length; j += 3) {
    const X = base[j] - ox,
      Y = base[j + 1] - oy,
      Z = base[j + 2] - oz;
    if (chest) {
      const forward = -dx * X - dz * Z,
        off = forward * (c - 1) - Y * s;
      attr.array[a + j] = ox + X - off * dx;
      attr.array[a + j + 1] = oy + Y * c + forward * s;
      attr.array[a + j + 2] = oz + Z - off * dz;
    } else {
      attr.array[a + j] = ox + X * c - Z * s;
      attr.array[a + j + 2] = oz + X * s + Z * c;
    }
  }
  attr.addUpdateRange(a, base.length);
  attr.needsUpdate = true;
}

export class HomeView {
  constructor(game, signal) {
    this.g = game;
    this.lids = new Set();
    this.turn = new Map();
    this.timer = 0;
    const el = document.createElement('div');
    el.id = 'sleep-panel';
    el.innerHTML = '<span></span><button type="button">Встать</button>';
    this.el = el;
    document.body.append(el);
    const wake = () => game.net.send({ type: 'wake' });
    el.lastElementChild.addEventListener('click', wake, { signal });
    game.binds.listen(
      window,
      (acts, e) => {
        if (this.sleeping && acts.some((a) => ['jump', 'pause', 'inventory'].includes(a))) {
          e.preventDefault();
          wake();
        }
      },
      { signal },
    );
    signal.addEventListener('abort', () => {
      el.remove();
      if (game.sounds) game.sounds.indoor = false;
    });
  }
  sleep({ list, total }) {
    const g = this.g,
      mine = list.find((a) => a[0] === g.myId);
    this.el.firstElementChild.textContent =
      total === 1 && mine
        ? 'Скоро рассвет…'
        : list.length
          ? (list.length === 1 ? 'Спит ' : 'Спят ') + list.length + ' из ' + total + ' игроков'
          : '';
    this.el.classList.toggle('night', !!mine);
    this.el.classList.toggle('visible', !!list.length);
    for (const [id, p] of g.remote.list) p.bed = list.find((a) => a[0] === id);
    if (!!mine === !!this.sleeping) return;
    this.sleeping = !!mine;
    if (mine) {
      this.lastBed = mine;
      g.input.enabled = false;
      g.input.release();
      g.input.unlock();
      g.dom.touch.hidden = true;
    } else if (!g.paused && !g.invUI.open) {
      g.input.enabled = true;
      g.dom.touch.hidden = !g.isTouch;
      g.input.lock();
    }
  }
  effect({ name, p }) {
    const k = p.join(',');
    if (name === 'open') this.lids.add(k);
    if (name === 'close') this.lids.delete(k);
    const v = this.g.camera.position;
    const gain = distanceGain(Math.hypot(p[0] + 0.5 - v.x, p[1] + 0.5 - v.y, p[2] + 0.5 - v.z));
    if (gain > 0) this.g.sounds?.play(name, gain, soundPan(this.g.camera, p[0]+.5, p[1]+.5, p[2]+.5));
  }
  changed(x, y, z, before, after) {
    const a = HOME[before],
      b = HOME[after],
      k = [x, y, z].join(',');
    if (a?.item === 'chest' && !b) this.lids.delete(k);
    if (a && a.item === b?.item && a.open !== b.open) this.turn.set(k, { before, after, age: 0 });
    if (a && !b) this.burst(x, y, z);
  }
  burst(x, y, z) {
    this.g.campfx.emit('dust', x + 0.5, y + 0.5, z + 0.5, 9);
  }
  update(dt) {
    const g = this.g,
      c = g.camera.position;
    this.timer -= dt;
    if (this.timer <= 0) {
      this.timer = 0.35;
      for (const k of this.lids)
        if (
          !g.world.getChunk(
            ...k
              .split(',')
              .filter((_, i) => i !== 1)
              .map((x) => Math.floor(+x / CHUNK)),
          )
        )
          this.lids.delete(k);
      if (g.sounds)
        g.sounds.indoor = [[0, 1, 0], ...DIR.map(([x, z]) => [x, 0, z])].every(([dx, dy, dz]) => {
          for (let i = 1; i <= 8; i++) {
            const id = g.world.getBlock(Math.floor(c.x) + i * dx, Math.floor(c.y) + i * dy, Math.floor(c.z) + i * dz);
            if (
              OPAQUE[id] ||
              id === GLASS ||
              HOME[id]?.slab ||
              HOME[id]?.stairs ||
              (HOME[id]?.item === 'door' && !HOME[id].open)
            )
              return true;
          }
          return false;
        });
    }
    for (const [k, m] of this.turn) if ((m.age += dt) > 0.8) this.turn.delete(k);
    const cx = Math.floor(c.x / CHUNK),
      cz = Math.floor(c.z / CHUNK);
    let flames = 0;
    for (let i = cx - 2; i <= cx + 2; i++)
      for (let j = cz - 2; j <= cz + 2; j++) {
        const geo = g.world.getChunk(i, j)?.cutout?.geometry;
        if (!geo?.userData.motion) continue;
        for (const r of geo.userData.motion) {
          const x = i * CHUNK + r.x,
            y = r.y,
            z = j * CHUNK + r.z,
            h = HOME[r.id];
          if (h.torch) {
            if (
              r.part !== 1 ||
              r.y === undefined ||
              r.base.length === 0 ||
              flames >= 64 ||
              Math.hypot(x - c.x, y - c.y, z - c.z) > 17
            )
              continue;
            const f = g.camera.matrixWorld.elements;
            if ((x - c.x) * f[8] + (y - c.y) * f[9] + (z - c.z) * f[10] > 2) continue;
            const [dx, dz] = DIR[h.d],
              w = h.wall ? 3 / 16 : 0;
            flames++;
            if (Math.random() < dt * 6) g.campfx.emit('flame', x + 0.5 + dx * w, y + 0.89, z + 0.5 + dz * w);
            if (Math.random() < dt * 0.9)
              g.campfx.emit(Math.random() < 0.5 ? 'spark' : 'smoke', x + 0.5 + dx * w, y + 0.98, z + 0.5 + dz * w);
            continue;
          }
          const k = [x, y, z].join(',');
          let t = 0;
          if (h.item === 'chest') {
            const target = this.lids.has(k) ? 1 : 0;
            t = (r.t || 0) + (target - (r.t || 0)) * (1 - Math.exp(-dt * 12));
            if (Math.abs(target - t) < 0.002) t = target;
          } else {
            const m = this.turn.get(k);
            if (m?.after === r.id) {
              const f = Math.min(1, m.age / 0.32),
                prev = HOME[m.before];
              t =
                (h.open ? -1 : 1) *
                (1 - f * f * (3 - 2 * f)) *
                (h.item === 'gate' && (h.state || prev.state) === 2 ? -1 : 1);
            }
          }
          if (t !== (r.t || 0)) {
            r.t = t;
            pose(geo.attributes.position, r, h, t);
          }
        }
      }
  }
}
