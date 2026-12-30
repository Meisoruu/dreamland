import { C, SOLID, isWaterSource, isLava, BOX_MODELS } from './blocks.js';
import { biomes, veins } from './caves.js';
const ore = new Set(veins.map((v) => v[0]));
function safe(w, x, y, z) {
  const b = w.getBlock(x, y - 1, z);
  return SOLID[b] && !BOX_MODELS[b] && b !== C.magma && w.getBlock(x, y, z) === 0 && w.getBlock(x, y + 1, z) === 0;
}
export class CaveDebug {
  constructor(g) {
    this.g = g;
    this.mode = 0;
    this.choice = 0;
    this.last = 0;
  }
  key(act) {
    const g = this.g,
      w = g.world;
    if (!g.debug || !w.gen.caves) return;
    if (act === 'caves') {
      this.mode = (this.mode + 1) % (g.host ? 5 : 2);
      this.last = 0;
      return;
    }
    if (!this.mode || !g.host) return;
    if (act === 'caveKind') {
      this.choice = (this.choice + 1) % 8;
      this.found = null;
    }
    if (act === 'caveFind') this.search();
    if (act === 'caveGo' && this.found) {
      const { x, y, z } = this.found;
      if (safe(w, x, y, z)) {
        g.net.send({ type: 'caveVisit', x, y, z });
      }
    }
    this.last = 0;
  }
  search() {
    const { world: w, player: p } = this.g;
    const c = w.gen.caves;
    let best = Infinity;
    this.found = null;
    const mine = this.choice === 7 ? w.gen.locate('mine', p.pos.x, p.pos.z) : null;
    if (this.choice === 7 && !mine) return;
    for (const chunk of w.chunks.values()) {
      if (!chunk.ready) continue;
      for (let i = 0; i < 256; i++) {
        const x = chunk.cx * 16 + (i & 15),
          z = chunk.cz * 16 + (i >> 4);
        const d = (x - p.pos.x) ** 2 + (z - p.pos.z) ** 2;
        if (d >= best || (mine && Math.hypot(x - mine.x, z - mine.z) > 3)) continue;
        const h = w.gen.column(x, z).h;
        if (this.choice === 6 && c.field(x, z, h).type !== 'Каньон') continue;
        for (let y = mine ? mine.y + 1 : 3; y <= (mine ? mine.y + 1 : h - 3); y++) {
          if (chunk.data[i + y * 256] || !safe(w, x, y, z)) continue;
          if (this.choice < 6 && c.climate(x, y, z).id !== this.choice) continue;
          const dist = d + (y - p.pos.y) ** 2;
          if (dist < best) {
            best = dist;
            this.found = { x, y, z };
          }
        }
      }
    }
    if (mine && !this.found) this.hint = 'Шахта вне загруженной области ' + [mine.x, mine.y, mine.z].join(' ');
    else this.hint = this.found ? Object.values(this.found).join(' ') : 'В загруженных чанках нет безопасной точки';
  }
  text() {
    if (performance.now() < this.last) return this.cache;
    this.last = performance.now() + 600;
    const { world: w, player: p, host } = this.g;
    const [x, y, z] = p.pos.toArray().map(Math.floor),
      c = w.gen.caves,
      h = w.gen.column(x, z).h;
    const { name, t, m } = c.climate(x, y, z),
      f = c.field(x, z, h);
    let bytes = 0,
      sources = 0;
    for (const b of w.chunks.values())
      bytes += b.data.byteLength + (b.light?.byteLength || 0) + (b.blockLight?.byteLength || 0);
    const data = w.getChunk(x >> 4, z >> 4)?.data;
    if (data) for (const b of data) if (isWaterSource(b) || b === C.lava) sources++;
    const lines = [
      this.g.binds.label('caves') + ' · Пещеры · ' + ['', 'Сводка', 'Карта', 'Разрез', 'Руды'][this.mode],
      'Глубина ' +
        Math.max(0, h - y) +
        ' · ' +
        name +
        ' · ' +
        (y < 6 ? 'нижний' : y < 10 ? 'глубинный' : h - y < 6 ? 'поверхностный' : 'средний'),
      'Свет ' +
        w.getLight(x, y, z) +
        ' + ' +
        w.getBlockLight(x, y, z) +
        ' · влажность ' +
        m.toFixed(2) +
        ' · температура ' +
        t.toFixed(2),
      (f.type || 'Вне зала') + ' · генерация ' + (w.genMs || 0).toFixed(2) + ' мс',
      w.chunks.size +
        ' цельных чанков · массивы ' +
        (bytes / 1048576).toFixed(1) +
        ' МиБ · источников в чанке ' +
        sources,
    ];
    if (host) {
      lines.push(
        this.g.binds.text('{caveKind}: ') +
          (biomes[this.choice] || ['Каньон', 'Шахта'][this.choice - 6]) +
          this.g.binds.text(' · {caveFind}: поиск · {caveGo}: перейти'),
        this.hint || '',
      );
      if (this.mode > 1)
        for (let j = 12; j >= -12; j--) {
          let s = '';
          for (let i = -24; i <= 24; i++) {
            const b = w.getBlock(x + i, this.mode === 3 ? y + j : y, this.mode === 3 ? z : z - j);
            s +=
              !i && !j
                ? '@'
                : b < 0
                  ? ' '
                  : ore.has(b)
                    ? '*'
                    : this.mode === 4
                      ? '·'
                      : isLava(b)
                        ? '!'
                        : isWaterSource(b)
                          ? '~'
                          : SOLID[b]
                            ? '█'
                            : '·';
          }
          lines.push(s);
        }
    }
    return (this.cache = lines.join('\n'));
  }
}
