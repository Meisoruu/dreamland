// Десятки тысяч значений шума, хэшей и случайных чисел → golden/noise.bin (f64, little-endian)
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const { mulberry32, hash2, createPerlin2D, createNoise2D, createNoise3D } = await import(pathToFileURL(path.resolve(process.argv[2], 'game/js/noise.js')).href);
const out = [];
for (const seed of [0, 1, 20, 1234, 2147480001, 4294967295]) { const r = mulberry32(seed); for (let i = 0; i < 2000; i++) out.push(r()); }
for (let i = 0; i < 12000; i++) out.push(hash2((i * 7919) % 60001 - 30000, (i * 104729) % 60001 - 30000, (i * 31337) | 0));
const r = mulberry32(777), p = createPerlin2D(r), s = createNoise2D(r), n = createNoise3D(r);
for (let i = 0; i < 12000; i++) out.push(p((i * 37 % 9001 - 4500) / 7.3, (i * 91 % 7001 - 3500) / 13.7));
for (let i = 0; i < 6000; i++) out.push(s((i * 37 % 9001 - 4500) / 7.3, (i * 91 % 7001 - 3500) / 13.7));
for (let i = 0; i < 12000; i++) out.push(n((i * 37 % 9001 - 4500) / 24, (i % 124) / 14, (i * 91 % 7001 - 3500) / 24));
for (let i = 0; i < 8000; i++) out.push(Math.hypot((i * 37 % 9001 - 4500) / 7.3, (i * 91 % 7001 - 3500) / 13.7));
for (let i = 0; i < 8000; i++) out.push(Math.round((i - 4000) / 8));
for (let i = 0; i < 8000; i++) out.push(Math.sin((i - 4000) * 0.0371), Math.cos((i - 4000) * 0.0371));
for (let i = 0; i < 8000; i++) out.push(Math.pow(i / 8000 * 3, 1.55));
const f = Float64Array.from(out);
fs.writeFileSync(path.join(import.meta.dirname, 'noise.bin'), new Uint8Array(f.buffer));
console.log('чисел', f.length);
