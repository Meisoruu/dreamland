// Ветер, с которым выезжают панели меню: мягкий шум, без записей → crates/audio/data/panel.wav
//   node tools/make-panel-wind.mjs
// Места дублей в банке — `panel` в crates/audio/src/palette.rs: файл идёт сразу за snow.wav.
import fs from 'node:fs';

const RATE = 24000, LONG = 0.62, GAP = 0.02, LOUD = 1500;
const n = Math.round(LONG * RATE), out = [];
let seed = 20261231;
const dice = () => { // всегда один и тот же шум
  seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 2 ** 31 - 1;
};
for (const [peak, low, high] of [[0.34, 260, 950], [0.38, 230, 850], [0.31, 290, 1050]]) {
  const x = new Float64Array(n);
  let a = 0, b = 0, c = 0, body = 0;
  for (let i = 0; i < n; i++) {
    const t = i / n;
    // Порыв: плавно нарастает и дольше стихает; вместе с силой ветер светлеет
    const gust = t < peak ? Math.sin((t / peak) * Math.PI / 2) ** 2 : Math.cos(((t - peak) / (1 - peak)) * Math.PI / 2) ** 2;
    const k = 1 - Math.exp((-2 * Math.PI * (low + (high - low) * gust)) / RATE);
    a += k * (dice() - a); b += k * (a - b); c += k * (b - c);
    body += (1 - Math.exp((-2 * Math.PI * 110) / RATE)) * (c - body); // без гула
    x[i] = (c - body) * gust;
  }
  const rms = Math.sqrt(x.reduce((s, v) => s + v * v, 0) / n);
  out.push(...x.map((v) => (v * LOUD) / rms), ...new Array(Math.round(GAP * RATE)).fill(0));
}
const file = Buffer.alloc(44 + out.length * 2);
file.write('RIFF', 0); file.writeUInt32LE(file.length - 8, 4); file.write('WAVEfmt ', 8); file.writeUInt32LE(16, 16);
file.writeUInt16LE(1, 20); file.writeUInt16LE(1, 22); file.writeUInt32LE(RATE, 24); file.writeUInt32LE(RATE * 2, 28);
file.writeUInt16LE(2, 32); file.writeUInt16LE(16, 34); file.write('data', 36); file.writeUInt32LE(out.length * 2, 40);
out.forEach((v, i) => file.writeInt16LE(Math.round(Math.max(-32768, Math.min(32767, v))), 44 + i * 2));
fs.writeFileSync('crates/audio/data/panel.wav', file);
const len = (f) => (fs.statSync(`crates/audio/data/${f}`).size - 44) / 2 / RATE;
const from = len('effects.wav') + len('snow.wav');
console.log('начала дублей:', [0, 1, 2].map((i) => (from + i * (LONG + GAP)).toFixed(4)).join(', '), 'пик', Math.round(out.reduce((m, v) => Math.max(m, Math.abs(v)), 0)));
