// Снаряжение на персонаже: отпечаток общей картинки и вершины всех частей.  node golden/gear.mjs reference
import { createHash } from 'node:crypto';
import { saveJson, use } from './lib.mjs';
let pixels;
globalThis.document = {
  createElement: () => {
    const c = { width: 0, height: 0 };
    const ctx = {
      fillStyle: '',
      fillRect(x, y) {
        pixels ??= new Uint8Array(c.width * c.height * 4);
        const v = parseInt(this.fillStyle.slice(1), 16);
        pixels.set([v >> 16, (v >> 8) & 255, v & 255, 255], (y * c.width + x) * 4);
      },
    };
    return Object.assign(c, { getContext: () => ctx });
  },
};
const { gearParts, gearTexture, GEAR_SHEET } = await use('gear-models.js');
gearTexture();
const parts = {};
for (const id of Object.keys(GEAR_SHEET.models)) for (const slim of [false, true]) {
  parts[`${id}${slim ? ':slim' : ''}`] = gearParts(id, slim).map(({ part, glow, geometry: { attributes: a, index } }) => ({
    part, glow: Boolean(glow), at: [...a.position.array], uv: [...a.uv.array], color: [...a.color.array], index: [...index.array],
  }));
}
saveJson('gear.json.gz', { sheet: createHash('sha256').update(pixels).digest('hex'), parts });
