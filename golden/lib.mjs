// Общее для снятия эталонов: модули прежней игры, случайные числа по зерну, запись таблиц чисел.
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { pathToFileURL } from 'node:url';
const root = process.argv[2];
export const use = (f, dir = 'game/js') => import(pathToFileURL(path.resolve(root, dir, f)).href);
export const useServer = (f) => use(f, 'server');
export const here = (f) => path.join(import.meta.dirname, f);
export const { mulberry32 } = await use('noise.js');

// Синус и косинус, как в новой игре (формулы FreeBSD msun, как в библиотеке libm). У движка прежней игры они в 3 %
// случаев отличаются последним знаком, и там, где два существа ровно на одном расстоянии, спор решал этот знак.
// Для эталонов поведения обе стороны считают одинаково: иначе сравнивались бы не решения, а округления.
export function sameTrig() {
  const kSin = (x, y) => {
    const z = x * x, w = z * z, v = z * x;
    const r = 8.33333333332248946124e-3 + z * (-1.98412698298579493134e-4 + z * 2.75573137070700676789e-6)
      + z * w * (-2.50507602534068634195e-8 + z * 1.58969099521155010221e-10);
    return y === null ? x + v * (-1.66666666666666324348e-1 + z * r) : x - ((z * (0.5 * y - v * r) - y) - v * -1.66666666666666324348e-1);
  };
  const kCos = (x, y) => {
    const z = x * x, w = z * z, hz = 0.5 * z, a = 1 - hz;
    const r = z * (4.16666666666666019037e-2 + z * (-1.38888888888741095749e-3 + z * 2.48015872894767294178e-5))
      + w * w * (-2.75573143513906633035e-7 + z * (2.08757232129817482790e-9 + z * -1.13596475577881948265e-11));
    return a + (((1 - a) - hz) + (z * r - x * y));
  };
  const bits = new DataView(new ArrayBuffer(8));
  const power = (v) => (bits.setFloat64(0, v), (bits.getUint32(0) >>> 20) & 0x7ff);
  const reduce = (x) => {
    const t = x * 6.36619772367581382433e-1 + 6755399441055744, n = t - 6755399441055744, ex = power(x);
    let r = x - n * 1.57079632673412561417, w = n * 6.07710050650619224932e-11, y = r - w;
    if (ex - power(y) > 16) {
      let was = r;
      w = n * 6.07710050630396597660e-11;
      r = was - w;
      w = n * 2.02226624879595063154e-21 - ((was - r) - w);
      y = r - w;
      if (ex - power(y) > 49) {
        was = r;
        w = n * 2.02226624871116645580e-21;
        r = was - w;
        w = n * 8.47842766036889956997e-32 - ((was - r) - w);
        y = r - w;
      }
    }
    return [n & 3, y, (r - y) - w];
  };
  const wave = (shift) => (x) => {
    if (!(Math.abs(x) < 1e5)) return x - x || (Number.isFinite(x) && x ? NaN : shift ? 1 : x);
    bits.setFloat64(0, x);
    if ((bits.getUint32(0) & 0x7fffffff) <= 0x3fe921fb) return shift ? kCos(x, 0) : kSin(x, null);
    const [n, y0, y1] = reduce(x), q = (n + shift) & 3, v = q & 1 ? kCos(y0, y1) : kSin(y0, y1);
    return q & 2 ? -v : v;
  };
  Math.sin = wave(0);
  Math.cos = wave(1);
}

// Math.random по зерну; ответ — функция «какое число будет следующим»: по нему видно, что случайностей потрачено поровну
export function seedRandom(seed) {
  let used = 0;
  const r = mulberry32(seed);
  Math.random = () => (used++, r());
  return () => { const same = mulberry32((seed + Math.imul(used, 0x6d2b79f5)) >>> 0); return same(); };
}

// Числа f64 подряд, сжато
/** Кристаллы из новой игры убраны: эталоны снимаются без них */
export const GONE = ['crystal', 'amethyst'];
/** Лёд в новой игре прозрачный: где сверяются свет и грани, вместо него снег */
export const CLEAR = ['ice', 'snow'];

export class Numbers {
  constructor() { this.list = []; }
  push(...v) { for (const x of v) this.list.push(x === true ? 1 : x === false || x === null || x === undefined ? 0 : x); }
  save(file) {
    fs.writeFileSync(here(file), zlib.gzipSync(Buffer.from(new Float64Array(this.list).buffer), { level: 9 }));
    console.log(file, this.list.length, 'чисел,', (fs.statSync(here(file)).size / 1024).toFixed(0), 'КиБ');
  }
}
export const saveJson = (file, v) => {
  fs.writeFileSync(here(file), zlib.gzipSync(JSON.stringify(v), { level: 9 }));
  console.log(file, (fs.statSync(here(file)).size / 1024).toFixed(0), 'КиБ');
};
