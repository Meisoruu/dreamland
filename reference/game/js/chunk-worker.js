// Воркер чанков: генерация по seed и сборка модели. Без three.js (в воркере нет importmap).
// Сообщения:
//   { id, op: 'gen', seed, cx, cz }  → { id, data, maxY }        (data — Uint16Array, передаётся без копирования)
//   { id, op: 'mesh', area, top }    → { id, out }               (area — чанк и соседи, 3×3; out — модель и свет)
// Ошибка задачи → { id, error }.

import { Generator } from './worldgen.js';
import { BIG_SIZE, fillBig, buildChunk, arraysTransfer } from './mesh-core.js';

let gen = null;
const big = new Uint16Array(BIG_SIZE);

self.onmessage = (e) => {
  const m = e.data;
  try {
    if (m.op === 'gen') {
      if (!gen || gen.seed !== (m.seed | 0)||gen.version!==m.caves||gen.flora!==!!m.flora||gen.trees!==!!m.trees||gen.land!==m.land) gen = new Generator(m.seed,!!m.flora,m.caves,!!m.trees,m.land);
      const start=performance.now(); const { data, maxY } = gen.generateChunk(m.cx, m.cz);
      self.postMessage({ id: m.id, ms:performance.now()-start, data, maxY }, [data.buffer]);
    } else if (m.op === 'mesh') {
      const out = buildChunk(big, m.top, fillBig(big, (x, z) => m.area[z * 3 + x], { cx: 1, cz: 1 }), m.cx, m.cz);
      self.postMessage({ id: m.id, out }, arraysTransfer(out));
    }
  } catch (err) {
    self.postMessage({ id: m.id, error: String(err?.message ?? err) });
  }
};

self.postMessage({ ready: true });
