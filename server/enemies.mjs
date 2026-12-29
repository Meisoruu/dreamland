import { hash2 } from '../game/js/noise.js';
import { swordsman, species, difficulty, skeletons, rules as R } from '../game/js/enemy-config.js';
import { HEIGHT, DAY_LENGTH, eyeHeight } from '../game/js/config.js';
import { gearOf } from '../game/js/inventory.js';
import { BIOMES } from '../game/js/biomes.js';
import { skyLevel } from '../game/js/sky-model.js';
import { LIQUID, SOLID, LEAF_KIND, LOG_KIND } from '../game/js/blocks.js';
import { scare } from '../game/js/sheep-logic.js';
import { distance, visible, skyColumn, lit, stand, free, settle, clear, path, move } from './enemy-terrain.mjs';
import { Skeletons } from './skeletons.mjs';
const point = ({ x, y, z }) => ({ x, y, z });
const round = (n) => Math.round(n * 100) / 100;
const floor = Math.floor;
function state(m, name) {
  if (m.state === name) return;
  m.state = name;
  m.age = 0;
  m.route = [];
  m.plan = 0;
}
function around(p, angle, r) {
  return { x: p.x + Math.sin(angle) * r, y: p.y, z: p.z + Math.cos(angle) * r };
}
const wrap = (a) => Math.atan2(Math.sin(a), Math.cos(a));
const heading = (a, b) => Math.atan2(b.x - a.x, b.z - a.z);
const CALM = ['Idle', 'Wander', 'Investigate'];
// Груда костей лежит (Bones), собирается в скелет и встаёт (Rise)
const inert = (m) => m.state === 'Bones' || m.state === 'Rise';
const STILL = { x: 0, z: 0 };
// Во сколько раз ближе враги замечают p (игрока или овцу): крадётся, в плаще из шкур
const hidden = (p) => (p.sneak ? R.sneak : 1) * gearOf(p.inv).sight;
function inView(p, q) {
  const dx = q.x - p.x,
    dz = q.z - p.z;
  return -Math.sin(p.yaw) * dx - Math.cos(p.yaw) * dz > Math.hypot(dx, dz) * 0.2;
}
import { isLava } from '../game/js/blocks.js';
import { landing } from '../game/js/fall.js';
export class Enemies {
  constructor(world, sheep, fires, io, random = Math.random) {
    Object.assign(this, {
      world,
      sheep,
      fires,
      io,
      random,
      list: new Map(),
      tracks: new Map(),
      next: 1,
      spawn: 0,
      time: 0,
      aggressive: true,
      ms: 0,
      bones: new Skeletons(world),
      laid: 0,
      players: [],
    });
    if (!Object.hasOwn(difficulty, world.difficulty)) world.difficulty = 'normal';
    this.level = difficulty[world.difficulty];
  }
  setLevel(key) {
    if (typeof key !== 'string' || !Object.hasOwn(difficulty, key)) return false;
    this.world.difficulty = key;
    this.world.levelDirty = true;
    if (key === 'peaceful') this.list.clear();
    return true;
  }
  // Скелеты шахт считаются отдельно и места у остальных врагов не занимают
  full(kind) {
    const bones = kind === 'skeleton';
    let n = 0;
    for (const m of this.list.values()) if ((m.kind === 'skeleton') === bones) n++;
    return n >= (bones ? skeletons.limit : R.limit);
  }
  // unarmed — всегда без меча (скелеты обычных пещер)
  add(kind, p, unarmed = false) {
    if (!Object.hasOwn(species, kind) || this.full(kind) || this.world.difficulty === 'peaceful') return;
    // Привязка к месту груды сохраняет оружие при выгрузке шахты и перезапуске.
    const armed = kind === 'skeleton' && !unarmed && hash2(floor(p.x), floor(p.z), (this.world.seed ?? 0) + 773) < skeletons.swordChance;
    const c = armed ? swordsman : species[kind];
    if (!stand(this.world, c, p.x, p.y, p.z) || [...this.list.values()].some((m) => distance(p, m) < c.r + m.c.r))
      return;
    const m = {
      ...point(p),
      kind,
      armed,
      c,
      id: this.next++,
      hp: c.hp,
      state: c.pile ? 'Bones' : 'Idle',
      age: 0,
      yaw: 0,
      route: [],
      plan: 0,
      vx: 0,
      vy: 0,
      vz: 0,
      side: this.random() < 0.5 ? 1 : -1,
      turnAt: 0,
      sealed: 0,
      scare: 0,
      poise: 0,
      kx: 0,
      kz: 0,
      ground: true,
      until: 0,
      immune: 0,
      far: 0,
      skip: 0,
      fire: false,
      burn: 0,
      target: 0,
      serial: 0,
    };
    this.list.set(m.id, m);
    return m;
  }
  summon(p, kind) {
    for (const r of [4, 5, 3])
      for (const a of [0, 0.5, -0.5])
        for (const dy of [0, 1, -1, 2, -2]) {
          const q = around(p, p.yaw + a, -r);
          const m = this.add(kind, { x: floor(q.x) + 0.5, y: floor(p.y) + dy, z: floor(q.z) + 0.5 });
          if (m) {
            m.yaw = p.yaw;
            m.until = this.time + 3;
            return true;
          }
        }
    return false;
  }
  // Груды костей в шахтах поблизости. Рядом с точкой появления и вплотную к игроку не возникают
  lay(players) {
    const w = this.world,
      lying = new Set(Array.from(this.list.values(), (m) => m.pile)),
      spawns = this.io.spawns?.() ?? [];
    const close = (list, q, r) => list.some((p) => distance(p, q) < r);
    for (const p of players)
      for (const q of this.bones.near(p, R.fadeAt - 4)) {
        if (lying.has(q.key) || !w.isChunkLoaded(floor(q.x) >> 4, floor(q.z) >> 4)) continue;
        if (close(spawns, q, skeletons.spawn) || close(players, q, skeletons.near)) continue;
        const at = settle(w, species.skeleton, q),
          m = at && this.add('skeleton', at);
        if (!m) continue;
        lying.add(q.key);
        Object.assign(m, { pile: q.key, home: point(m), yaw: q.yaw });
      }
  }
  // Пора ли скелету появиться в пещере рядом с игроком p
  caveTurn(p) {
    const S = skeletons.cave;
    if (this.time < (this.caveAt ?? 0) || this.full('skeleton') || this.random() >= S.chance) return false;
    let n = 0;
    for (const m of this.list.values()) if (m.cave && distance(p, m) <= R.fadeAt) n++;
    return n < S.count;
  }
  // Груда костей в обычной пещере; череп смотрит туда, где просторнее
  bury(at) {
    if ((this.io.spawns?.() ?? []).some((p) => distance(p, at) < skeletons.spawn)) return;
    const m = this.add('skeleton', at, true);
    if (!m) return;
    this.caveAt = this.time + skeletons.cave.every;
    let best = 0;
    for (let i = 0; i < 4; i++) {
      const a = (i * Math.PI) / 2;
      let n = 1;
      while (n < 7 && !SOLID[this.world.get(floor(at.x + Math.sin(a) * n), at.y, floor(at.z + Math.cos(a) * n))]) n++;
      if (n + this.random() > best) {
        best = n + this.random();
        m.yaw = a;
      }
    }
    return Object.assign(m, { cave: true, home: point(m) });
  }
  populate(players) {
    const w = this.world,
      cap = Math.ceil(R.perPlayer * (w.day ? 1 : R.first)),
      wild = [...this.list.values()].filter((m) => m.kind !== 'skeleton');
    const counts = players.map((p) => wild.filter((m) => distance(p, m) <= R.max).length);
    for (let i = 0; i < R.attempts; i++) {
      const p = players[floor(this.random() * players.length)];
      if (counts[players.indexOf(p)] >= cap) continue;
      let q = around(p, this.random() * Math.PI * 2, R.min + this.random() * (R.max - R.min));
      // Sample tunnel centres as well as arbitrary dark rooms. The actual blocks
      // (including player changes), light and visibility still decide eligibility.
      const mine = this.random() < R.rare ? w.gen.planAt?.('mine', p.x, p.z) : null;
      if (mine) {
        const { dir, frame, end } = mine.info;
        const k = frame + floor(this.random() * (end - frame + 1));
        q = { x: mine.x + dir[0] * k, z: mine.z + dir[1] * k };
      }
      const x = floor(q.x),
        z = floor(q.z);
      if (Math.hypot(x + 0.5 - p.x, z + 0.5 - p.z) > R.max || !w.isChunkLoaded(x >> 4, z >> 4)) continue;
      const { h, biome } = w.gen.column(x, z);
      const underground = !!mine || this.sky > R.darkness || this.random() < R.rare;
      if (!mine && underground && this.sky > R.darkness && this.random() > R.rare && p.y >= h) continue;
      const bones = underground && !mine && this.caveTurn(p);
      let forest = !!BIOMES[biome].woods;
      for (let y = underground ? h - 3 : Math.min(HEIGHT - 3, h + 5); y >= (underground ? 2 : h - 3); y--) {
        const b = w.get(x, y - 1, z);
        if (LEAF_KIND[b] || LOG_KIND[b]) {
          forest = true;
          continue;
        }
        if (!b) continue;
        const kind = bones ? 'skeleton' : underground ? 'crag' : this.random() < (forest ? R.forest : R.plain) ? 'rustle' : 'dusk';
        const at = { x: x + 0.5, y, z: z + 0.5 };
        if (!stand(w, species[kind], at.x, y, at.z)) continue;
        if (
          players.some(
            (s, j) =>
              distance(s, at) < R.min ||
              (distance(s, at) <= R.max && counts[j] >= cap) ||
              (inView(s, at) &&
                distance(s, at) < R.fadeAt &&
                visible(w, s, at, eyeHeight(s.crouch), species[kind].h * 0.8)),
          ) ||
          distance(p, at) > R.max
        )
          continue;
        if ((underground && skyColumn(w, x, y, z) > 0) || lit(w, at, this.sky, this.fires.values())) continue;
        if (bones ? this.bury(at) : this.add(kind, at)) return;
      }
    }
  }
  noise(p, r) {
    if (!this.aggressive || this.world.mode === 'creative') return;
    for (const m of this.list.values())
      if (CALM.includes(m.state) && distance(p, m) < r) {
        state(m, 'Investigate');
        m.goal = point(p);
        m.until = this.time + R.investigate;
      }
  }
  hit(m, amount, from) {
    if (!m.hp || m.immune > this.time) return false;
    m.hp = Math.max(0, m.hp - amount);
    m.immune = this.time + R.immune;
    m.serial++;
    // Первый удар ошеломляет, следующие подряд — уже нет: бесконечными щелчками существо не удержать.
    // Замах Камнеспина не сбить вовсе.
    const firm = this.time < m.poise,
      power = m.c.kick * (firm && m.hp ? R.firm : 1);
    if (from && !inert(m)) {
      const d = Math.hypot(m.x - from.x, m.z - from.z) || 1;
      m.kx = ((m.x - from.x) / d) * power;
      m.kz = ((m.z - from.z) / d) * power;
      m.vy = Math.max(m.vy, power * 0.55);
    }
    const busy = m.state === 'PrepareAttack' || m.state === 'Attack';
    if (!m.hp) {
      state(m, 'Death');
      if (m.pile) this.bones.kill(m.pile);
    } else if (inert(m)) this.wake(m, from);
    else if (!firm && !(busy && m.kind === 'crag')) {
      m.poise = this.time + R.poise;
      state(m, 'Hurt');
    }
    if (from && m.hp) {
      if (from.id) m.foe = from.id;
      // Бьют оттуда, куда не достать, или Шорох ранен: отбежать и зайти снова
      const weak = m.kind === 'rustle' && m.hp <= m.c.hp / 3 && !m.scared;
      if (weak || m.sealed > this.time) {
        m.scared ||= weak;
        m.scare = this.time + R.scare;
        m.away = this.spot(m, m, heading(from, m), 8);
      }
    }
    if (!m.hp) {
      m.fire = false;
      m.target = 0;
    }
    if (!m.hp)
      this.io.drop(
        m,
        m.c.loot
          .filter(([, chance]) => this.random() < chance)
          .map(([id, , max]) => ({ id, n: 1 + floor(this.random() * max) })),
      );
    return true;
  }
  step(dt, players, natural = true) {
    const start = performance.now(),
      w = this.world,
      level = difficulty[w.difficulty];
    this.time += dt;
    this.level = level;
    this.paths = R.paths;
    this.sun = Math.sin((w.time / DAY_LENGTH) * Math.PI * 2);
    this.sky = skyLevel(this.sun);
    if (
      natural &&
      players.length &&
      level.rate &&
      !this.full() &&
      (this.spawn -= dt * level.rate * (w.day ? 1 : R.first)) <= 0
    ) {
      this.spawn = R.interval / Math.min(players.length, 4);
      this.populate(players);
    }
    if (natural && level.rate && (this.laid -= dt) <= 0) {
      this.laid = 1;
      this.lay(players);
    }
    this.players = w.mode === 'creative' || !this.aggressive ? [] : players;
    this.follow(players, dt);
    for (const m of this.list.values()) {
      const d = players.reduce((v, p) => Math.min(v, distance(p, m)), Infinity);
      m.far = d > R.fadeAt ? m.far + dt : 0;
      if (m.far > R.expire + R.fade || (!m.hp && m.age > (m.c.death ?? R.death))) {
        this.list.delete(m.id);
        continue;
      }
      m.skip += dt;
      if (
        d > R.close &&
        m.skip < R.slowTick &&
        m.hp &&
        !['PrepareAttack', 'Attack', 'Recovery', 'Hurt'].includes(m.state)
      )
        continue;
      const elapsed = m.skip;
      m.skip = 0;
      m.age += elapsed;
      m.plan -= elapsed;
      if (d <= R.fadeAt && m.hp) this.think(m, elapsed);
    }
    this.ms = round(performance.now() - start);
  }
  // Скорость игроков по их шагам: для упреждения и поиска
  follow(players, step) {
    // Игрок присылает место 20 раз в секунду: на более коротком отрезке скорость прыгала бы от нуля до двойной
    this.followed = (this.followed ?? 0) + step;
    if (this.followed < 0.099) return;
    const dt = this.followed;
    this.followed = 0;
    for (const id of this.tracks.keys()) if (!players.some((p) => p.id === id)) this.tracks.delete(id);
    for (const p of players) {
      const t = this.tracks.get(p.id);
      if (!t) {
        this.tracks.set(p.id, { px: p.x, pz: p.z, x: 0, z: 0 });
        continue;
      }
      const x = (p.x - t.px) / dt,
        z = (p.z - t.pz) / dt,
        far = Math.hypot(x, z) > 12; // телепорт
      t.x += ((far ? 0 : x) - t.x) * 0.5;
      t.z += ((far ? 0 : z) - t.z) * 0.5;
      t.px = p.x;
      t.pz = p.z;
    }
  }
  // Место, где можно стоять, примерно в стороне angle
  spot(m, p, angle, r) {
    for (let i = 0; i < 7; i++) {
      const at = around(p, angle + (i % 2 ? 1 : -1) * i * 0.35, r * (1 - i * 0.09));
      const q = settle(this.world, m.c, at) ?? settle(this.world, m.c, { ...at, y: m.y });
      if (q) return q;
    }
    return { ...around(p, angle, r), y: m.y };
  }
  // В какую сторону раздвинуться, чтобы свои не стояли кучей с одного бока цели
  crowd(m, p) {
    const a = heading(p, m);
    let turn = 0;
    for (const o of this.list.values()) {
      if (o === m || !o.hp || o.target !== m.target || distance(o, p) > R.flank) continue;
      const gap = wrap(a - heading(p, o));
      if (Math.abs(gap) < R.spread) turn += (gap || m.id - o.id) < 0 ? -(R.spread + gap) : R.spread - gap;
    }
    return turn;
  }
  // Куда идти: наперерез бегущему, а стаей с разных сторон
  approach(m, t) {
    const c = m.c,
      v = this.tracks.get(t.id) ?? STILL;
    if (t.d < R.flank) {
      const a = heading(t.p, m),
        turn = this.crowd(m, t.p);
      if (turn) {
        const q = settle(
          this.world,
          c,
          around(
            t.p,
            a + Math.max(-1, Math.min(1, turn * 0.7)),
            Math.max(c.r + 0.6, Math.min(t.d * 0.8, c.range * 0.75)),
          ),
        );
        if (q) return q;
      }
    }
    if (t.d > 1.2 && Math.hypot(v.x, v.z) > 1) {
      const k = Math.min(1.2, t.d / c.run) * R.lead;
      const q = settle(this.world, c, { x: t.p.x + v.x * k, y: t.p.y, z: t.p.z + v.z * k });
      if (q && visible(this.world, t.p, q, 1, 1)) return q;
    }
    return settle(this.world, c, t.p) ?? point(t.p);
  }
  // Долетит ли прыжок до бегущей цели
  reaches(m, t) {
    const v = this.tracks.get(t.id) ?? STILL,
      k = m.c.wind + m.c.contact;
    return Math.hypot(t.p.x + v.x * k - m.x, t.p.z + v.z * k - m.z) < m.c.pounce;
  }
  // Кружить вокруг цели между ударами
  orbit(m, p) {
    if (this.time >= m.turnAt || m.stuck > 0.2) {
      if (m.turnAt) m.side = -m.side;
      m.turnAt = this.time + 0.9 + this.random() * 1.6;
    }
    const turn = this.crowd(m, p);
    if (Math.abs(turn) > 0.2 && !(m.stuck > 0.2)) m.side = Math.sign(turn);
    const q = settle(this.world, m.c, around(p, heading(p, m) + m.side * 0.55, m.c.orbit));
    if (!q) m.side = -m.side;
    return q ?? point(m);
  }
  // Позвать своих, кто рядом и ещё не заметил
  call(m) {
    for (const o of this.list.values())
      if (o !== m && o.hp && o.kind === m.kind && CALM.includes(o.state) && distance(o, m) < R.call) {
        state(o, 'Investigate');
        o.goal = point(m.goal);
        o.until = this.time + R.investigate;
      }
  }
  // Видит ли груда костей игрока: не дальше detect, внутри угла обзора и без стен между ними
  notices(m, p) {
    if (distance(m, p) > skeletons.detect * hidden(p)) return false;
    if (Math.abs(wrap(heading(m, p) - m.yaw)) > (skeletons.fov * Math.PI) / 360) return false;
    return visible(this.world, m, p, 0.35, eyeHeight(p.crouch));
  }
  // Груда костей собирается в скелет. from — кого она увидела или кто её ударил
  wake(m, from) {
    const p = this.players.find((s) => s.id === from?.id);
    if (p) {
      m.target = p.id;
      m.seen = { ...point(p), vx: 0, vz: 0 };
      m.memory = this.time + m.c.rise + this.level.memory;
    }
    state(m, 'Rise');
  }
  // Пока не встал, лежит на месте и не атакует; вставая, поворачивается к игроку
  rise(m, dt) {
    if (m.state === 'Bones') {
      const seen = this.players.filter((p) => this.notices(m, p)).sort((a, b) => distance(m, a) - distance(m, b))[0];
      if (seen) this.wake(m, seen);
    } else if (m.age + 1e-6 >= m.c.rise) {
      state(m, 'Alert');
      m.delay = R.reaction;
    } else if (m.age > m.c.rise * 0.5) m.face = this.prey(m) ?? null;
    this.travel(m, dt, 0);
  }
  threat(m) {
    const w = this.world,
      c = m.c;
    const wet = LIQUID[w.get(floor(m.x), floor(m.y + 0.1), floor(m.z))];
    m.fire =
      isLava(w.get(floor(m.x), floor(m.y + 0.1), floor(m.z))) ||
      !!(m.kind === 'dusk' && !wet && this.sun > R.sun && skyColumn(w, m.x, m.y, m.z) === 14);
    if (m.fire && this.time >= m.burn) {
      m.burn = this.time + R.burnEvery;
      this.hit(m, R.burn, null);
    }
    if (this.time < m.scare) return m.away;
    if (m.kind === 'rustle')
      for (const f of this.fires.values())
        if (distance(f, m) < R.fireAvoid) {
          return around(m, Math.atan2(m.x - f.x - 0.5, m.z - f.z - 0.5), 5);
        }
    const check = m.kind === 'crag' && this.time >= (m.checkLight ?? 0);
    if (check) m.checkLight = this.time + R.shadeCooldown;
    if (m.fire || (check && lit(w, m, this.sky, this.fires.values()))) {
      if (m.state === 'Flee' && this.time < (m.newShade ?? 0)) return m.goal;
      m.newShade = this.time + R.shadePlan;
      for (let i = 0; i < R.shadeSamples; i++) {
        const q = around(m, i * 2.4, 2 + i * 0.5);
        for (const dy of [0, 1, -1]) {
          q.y = Math.round(m.y) + dy;
          if (
            stand(w, c, q.x, q.y, q.z) &&
            skyColumn(w, q.x, q.y, q.z) < 14 &&
            (m.fire || !lit(w, q, this.sky, this.fires.values()))
          )
            return q;
        }
      }
      return around(m, this.random() * 6.28, 6);
    }
    return null;
  }
  target(m) {
    let best = null,
      score = Infinity;
    const consider = (p, id, h, bias) => {
      const d = distance(m, p),
        rank = d * bias * (id === m.target ? R.targetBias : 1) * (id === m.foe ? R.foeBias : 1);
      if (rank >= score || d > m.c.sight * hidden(p) || !visible(this.world, m, p, m.c.h * 0.76, h))
        return;
      score = rank;
      best = { p, id, d };
    };
    for (const s of this.players) consider(s, s.id, eyeHeight(s.crouch), 1);
    if (m.kind === 'rustle' && this.aggressive)
      for (const sh of this.sheep.list.values())
        if (!sh.kind) {
          consider(sh, -sh.id, 0.54, R.sheepBias);
          if (sh.state !== 'flee' && distance(sh, m) < R.sheepFear && visible(this.world, m, sh, 0.55, 0.54))
            scare(sh, m.x, m.z, 3, this.sheep.clock);
        }
    return best;
  }
  strike(m) {
    const c = m.c;
    const apply = (p, id, h) => {
      const dx = p.x - m.x,
        dz = p.z - m.z,
        d = Math.hypot(dx, dz) || 0.001;
      const wave = m.kind === 'crag';
      if (
        (!wave && m.target !== id) ||
        d > c.range ||
        p.y - m.y > c.h ||
        m.y - p.y > h + 0.45 ||
        !visible(this.world, m, p, c.h * 0.6, h)
      )
        return;
      if (!wave && d > 0.55 && (dx * Math.sin(m.yaw) + dz * Math.cos(m.yaw)) / d < R.arc) return;
      const dmg = Math.max(1, Math.round(c.damage * this.level.damage));
      if (id < 0) this.io.sheep(m, p, dmg);
      else this.io.hurt(m, p, dmg, dx / d, dz / d, wave ? R.wave : 1);
    };
    for (const p of this.players) apply(p, p.id, eyeHeight(p.crouch) * 0.75);
    if (m.target < 0 && this.aggressive) {
      const sh = this.sheep.list.get(-m.target);
      if (sh) apply(sh, -sh.id, 0.5);
    }
  }
  think(m, dt) {
    const c = m.c,
      flee = this.threat(m);
    if (
      (m.target > 0 && !this.players.some((p) => p.id === m.target)) ||
      (m.target < 0 && !this.sheep.list.has(-m.target))
    ) {
      m.target = 0;
      if (!['Death', 'Hurt', 'Recovery', 'Rise'].includes(m.state)) state(m, 'Idle');
    }
    if (!m.hp) return;
    let speed = 0;
    m.face = null;
    if (inert(m)) return this.rise(m, dt);
    if (!this.aggressive && ['Chase', 'PrepareAttack', 'Attack', 'Alert', 'Search', 'Investigate'].includes(m.state)) {
      state(m, 'Idle');
      m.target = 0;
    }
    if (m.state === 'Hurt' && m.age < R.hurt) return this.travel(m, dt, 0);
    if (flee) {
      state(m, 'Flee');
      m.target = 0;
      m.goal = flee;
      m.until = this.time + R.fleeTime;
    }
    if (m.state === 'Flee' && this.time < m.until) speed = c.run;
    else if (m.state === 'PrepareAttack' || m.state === 'Attack') {
      const prey = this.prey(m);
      if (m.state === 'PrepareAttack' && prey) {
        // Во время замаха поворачивается за целью и поджимает её
        m.face = prey;
        m.goal = point(prey);
        const d = Math.hypot(prey.x - m.x, prey.z - m.z);
        if (c.leap) {
          const v = this.tracks.get(m.target) ?? STILL;
          if (d > 2 && Math.hypot(v.x, v.z) > 2.5) speed = c.run * R.press;
        } else if (d > c.r + 0.75) speed = c.run * (d > c.range * 0.75 ? R.press : R.advance);
      }
      if (m.state === 'PrepareAttack' && m.age + 1e-6 >= c.wind) {
        state(m, 'Attack');
        m.struck = false;
        m.cooldown = this.time + c.attack + c.recover;
        speed = 0;
        if (c.leap) {
          // Прыжок туда, где цель окажется к приземлению
          const k = c.contact + 0.1;
          const v = this.tracks.get(m.target) ?? STILL;
          m.goal = { x: m.goal.x + v.x * k, y: m.goal.y, z: m.goal.z + v.z * k };
          m.yaw = heading(m, m.goal);
          m.face = null;
          m.vy = R.leapUp;
          m.ground = false;
        }
      }
      if (m.state === 'Attack') {
        if (!m.struck && m.age + 1e-6 >= c.contact) {
          m.struck = true;
          this.strike(m);
        }
        if (m.age + 1e-6 >= c.attack) {
          state(m, 'Recovery');
          if (c.leap) {
            m.kx = -Math.sin(m.yaw) * R.retreat;
            m.kz = -Math.cos(m.yaw) * R.retreat;
            m.vy = R.backJump;
          }
        } else if (c.leap && m.age + 1e-6 < c.contact)
          speed = Math.min(c.leap, Math.max(0, (distance(m, m.goal) - 0.45) / Math.max(dt, c.contact - m.age)));
      }
    } else if (m.state === 'Recovery' && m.age + 1e-6 < c.recover) {
      // Отдышаться, не стоя столбом: сместиться вбок, лицом к цели
      const prey = c.orbit && this.prey(m);
      if (prey) {
        m.face = prey;
        if (m.ground) {
          m.goal = this.orbit(m, prey);
          speed = c.run * 0.55;
        }
      }
    } else {
      const t = this.target(m),
        near = c.pounce ?? c.range * R.windRange;
      if (t) {
        const v = this.tracks.get(t.id) ?? STILL;
        m.seen = { ...point(t.p), vx: v.x, vz: v.z };
        m.memory = this.time + this.level.memory;
        m.lost = 0;
        if (t.id !== m.target) {
          m.target = t.id;
          state(m, 'Alert');
          m.delay = R.reaction + this.random() * R.jitter;
          m.goal = point(t.p);
          if (t.id > 0) this.call(m);
        }
        if (m.state === 'Alert' && m.age + 1e-6 < m.delay) m.face = t.p;
        else if (
          t.d <= near &&
          m.ground &&
          t.p.y - m.y <= c.h + (c.leap ? 0.3 : 0) &&
          (!c.leap || this.reaches(m, t))
        ) {
          m.face = t.p;
          if (this.time + 1e-6 >= (m.cooldown ?? 0)) {
            state(m, 'PrepareAttack');
            m.goal = point(t.p);
          } else {
            state(m, 'Chase');
            m.goal = c.orbit ? this.orbit(m, t.p) : point(m);
            speed = c.run * 0.55;
          }
        } else {
          state(m, 'Chase');
          speed = c.run;
          if (this.time < m.sealed) {
            // Не достать: не топтаться под столбом, а ходить поодаль и ждать
            if (!m.pace || distance(m, m.pace) < 0.8 || m.stuck > 0.4)
              m.pace = this.spot(m, t.p, heading(t.p, m) + m.side * (0.6 + this.random()), 5 + this.random() * 2);
            m.goal = m.pace;
            speed = c.walk * 1.5;
          } else {
            m.pace = null;
            m.goal = this.approach(m, t);
            // Шорох крадётся, пока на него смотрят, но за бегущим или отвернувшимся мчится во весь дух
            if (c.leap && t.d < R.stalk && Math.hypot(v.x, v.z) < 2.5 && (t.id < 0 || inView(t.p, m)))
              speed *= R.stalkSpeed;
          }
        }
      } else if (m.target && this.time < m.memory) {
        if (m.state !== 'Search') {
          state(m, 'Search');
          m.goal = settle(this.world, c, m.seen) ?? point(m.seen);
        }
        speed = c.run * R.searchSpeed;
        const out = this.time < m.sealed && Math.hypot(m.x - m.seen.x, m.z - m.seen.z) < 3 && !m.lost;
        if (out || distance(m, m.goal) < 0.8 || m.stuck > 0.6) {
          // Сначала туда, куда цель бежала, потом осмотреть всё вокруг
          const s = m.seen,
            ran = !m.lost && Math.hypot(s.vx, s.vz) > 0.5;
          m.lost++;
          m.goal = this.spot(
            m,
            s,
            ran && !out ? Math.atan2(s.vx, s.vz) : this.random() * 6.28,
            ran || out ? 6 : R.searchRadius * (0.5 + this.random()),
          );
          m.stuck = 0;
        }
      } else {
        m.target = 0;
        m.foe = 0;
        if (
          !CALM.includes(m.state) ||
          m.until <= this.time ||
          (m.goal && distance(m, m.goal) < 0.6 && m.state !== 'Idle')
        ) {
          if (m.state === 'Idle') {
            state(m, 'Wander');
            // Скелет, потеряв игрока, бродит там, где лежал
            const from = m.home ?? m;
            m.goal = this.spot(m, from, this.random() * 6.28, R.roamMin + this.random() * (R.roamMax - R.roamMin));
          } else state(m, 'Idle');
          m.until = this.time + 1 + this.random() * R.roamTime;
        }
        if (m.state !== 'Idle') speed = c.walk * (m.state === 'Investigate' ? R.investigateSpeed : 1);
      }
    }
    this.travel(m, dt, speed);
  }
  prey(m) {
    return m.target < 0 ? this.sheep.list.get(-m.target) : this.players.find((p) => p.id === m.target);
  }
  // Прямая дорога, если она свободна; иначе обход
  steer(m) {
    const w = this.world,
      c = m.c;
    if (m.ground && m.plan <= 0) {
      m.plan = R.look;
      const flat = Math.hypot(m.goal.x - m.x, m.goal.z - m.z);
      if (flat < R.direct && clear(w, c, m, m.goal)) {
        m.route = [point(m.goal)];
        m.planned = m.goal;
      } else if (
        this.paths > 0 &&
        this.time >= (m.replan ?? 0) &&
        (!m.route.length || !m.planned || distance(m.planned, m.goal) > 1 || m.stuck > 0.4)
      ) {
        this.paths--;
        m.route = path(w, m, m.goal);
        m.planned = m.goal;
        m.replan = this.time + R.repath;
        if (['Chase', 'Search'].includes(m.state) && !m.pace && !m.route.reached && !m.route.length)
          m.sealed = this.time + R.sealed;
      }
    }
    const r = m.route;
    while (r.length) {
      // Срезать к следующей точке, как только к ней открылась прямая
      if (r.length > 1 && m.ground && clear(w, c, m, r[1])) r.shift();
      else if (
        Math.hypot(r[0].x - m.x, r[0].z - m.z) < (r[1]?.y === r[0].y ? 0.35 : 0.19) &&
        Math.abs(r[0].y - m.y) < 0.6
      )
        r.shift();
      else break;
    }
    return r[0] ?? m.goal;
  }
  travel(m, dt, speed) {
    const c = m.c;
    let vx = 0,
      vz = 0;
    if (speed && m.state === 'Attack') {
      vx = m.vx = Math.sin(m.yaw) * speed;
      vz = m.vz = Math.cos(m.yaw) * speed;
    } else {
      if (speed) {
        const q = this.steer(m);
        const dx = q.x - m.x,
          dz = q.z - m.z,
          d = Math.hypot(dx, dz);
        if (d > 0.05) {
          const k = m.route.length > 1 ? speed / d : Math.min(speed / d, 1 / dt);
          vx = dx * k;
          vz = dz * k;
          const step = q.y > m.y + 0.45 && d < (c.r > 0.5 ? 1.45 : 1.2) && m.route.length;
          // Упёрся в невысокое препятствие, которого не было в пути
          const hop =
            m.stuck > 0.25 &&
            free(this.world, c, m.x, m.y + 1.05, m.z) &&
            free(this.world, c, m.x + (dx / d) * 0.5, m.y + 1.05, m.z + (dz / d) * 0.5);
          if (m.ground && (step || hop)) {
            m.vy = R.jump;
            m.ground = false;
          }
        }
      }
      // Разгон и торможение вместо мгновенной смены скорости
      const ax = vx - m.vx,
        az = vz - m.vz,
        k = Math.min(1, (c.accel * dt) / (Math.hypot(ax, az) || 1));
      vx = m.vx += ax * k;
      vz = m.vz += az * k;
      const look = m.face ? heading(m, m.face) : Math.hypot(vx, vz) > 0.25 ? Math.atan2(vx, vz) : m.yaw;
      const turn = wrap(look - m.yaw),
        most = c.turn * dt;
      m.yaw = wrap(m.yaw + Math.max(-most, Math.min(most, turn)));
    }
    for (const o of inert(m) ? [] : this.list.values()) {
      if (o === m || !o.hp || o.state === 'Bones' || Math.abs(o.y - m.y) > 1.5) continue;
      const dx = m.x - o.x,
        dz = m.z - o.z,
        d = Math.hypot(dx, dz),
        gap = c.r + o.c.r + R.separation - d;
      if (gap > 0) {
        vx += gap * R.repel * (d ? dx / d : Math.sign(m.id - o.id));
        vz += gap * R.repel * (d ? dz / d : 0);
      }
    }
    // Не влезать в самого игрока: оттуда не видно ни врага, ни замаха
    if (!(c.leap && m.state === 'Attack') && !inert(m))
      for (const p of this.players) {
        const dx = m.x - p.x,
          dz = m.z - p.z,
          d = Math.hypot(dx, dz),
          gap = c.r + R.personal - d;
        if (gap <= 0 || p.y > m.y + c.h || m.y > p.y + 1.8) continue;
        vx += gap * R.repel * 2 * (d ? dx / d : 1);
        vz += gap * R.repel * 2 * (d ? dz / d : 0);
      }
    const old = point(m);
    m.top ??= m.y;
    const steps = Math.ceil(dt / R.maxStep - 1e-6);
    for (let i = 0; i < steps; i++) {
      move(this.world, m, dt / steps, vx + m.kx, vz + m.kz);
      this.fall(m);
    }
    if (!m.hp) return;
    if (speed && distance(old, m) < 0.03) m.stuck = (m.stuck || 0) + dt;
    else m.stuck = 0;
    m.kx *= Math.exp(-R.stagger * dt);
    m.kz *= Math.exp(-R.stagger * dt);
  }
  // Падение — как у игрока: с 4 блоков больно, вода и сено спасают
  fall(m) {
    const n = landing(this.world, m, m.ground);
    if (!n || !m.hp || inert(m)) return;
    m.immune = 0; // столкнули ударом — падение считается отдельно
    this.hit(m, n, null);
  }
  packet(p, debug) {
    const list = [], armed = [];
    for (const m of this.list.values())
      if (distance(m, p) < R.fadeAt + 4) {
        if (m.armed) armed.push(m.id);
        list.push([
          m.id,
          m.kind,
          round(m.x),
          round(m.y),
          round(m.z),
          round(m.yaw),
          m.state,
          round(m.age),
          m.hp,
          m.target,
          m.fire,
          m.serial,
          round(Math.max(0, m.far - R.expire) / R.fade),
          debug ? m.route.slice(0, 24) : undefined,
        ]);
      }
    return {
      type: 'enemies',
      t: Math.round(this.time * 1000) / 1000, // момент снимка: по нему игра ведёт существ ровно
      list,
      armed,
      count: this.list.size,
      ms: this.ms,
      aggressive: this.aggressive,
      difficulty: this.world.difficulty,
    };
  }
}
