// Шаги по снегу: режет запись ходьбы на отдельные шаги и ровняет громкость → crates/audio/data/snow.wav
//   node tools/make-snow-steps.mjs <Deep-Snow-Brisk.mp3>      нужен ffmpeg
// Места дублей в банке — `step:snow` в crates/audio/src/palette.rs: файл идёт сразу за effects.wav.
import fs from 'node:fs';
import { execFileSync } from 'node:child_process';

const RATE = 24000, LONG = 0.42, GAP = 0.02, LEAD = 0.025;
const LOUD = 1300, PEAK = 11500; // как у остальных шагов
const TAIL = 0.17, CLICK = 3200; // одиночный щелчок после хруста слышался бы вторым шагом
const STARTS = [0.305, 1.035, 1.765, 3.43, 5.275, 6.28]; // дальше запись повторяется
const raw = execFileSync('ffmpeg', ['-v', 'error', '-i', process.argv[2], '-af', `pan=mono|c0=.5*c0+.5*c1,highpass=f=70,aresample=${RATE}`, '-f', 'f32le', '-'], { maxBuffer: 1 << 26 });
const pcm = new Float32Array(raw.buffer.slice(raw.byteOffset, raw.byteOffset + raw.length));
const n = Math.round(LONG * RATE), hold = 72; // 3 мс

/** Громче в `gain` раз; щелчки прижаты плавно, без искажений */
const press = (x, gain) => {
  const need = x.map((v, i) => Math.min(1, (i < TAIL * RATE ? PEAK : CLICK) / Math.max(1, Math.abs(v * gain))));
  const low = need.map((_, i) => Math.min(...need.subarray(Math.max(0, i - hold), i + hold + 1)));
  return x.map((v, i) => {
    const w = low.subarray(Math.max(0, i - hold), i + hold + 1);
    return v * gain * (w.reduce((a, b) => a + b, 0) / w.length);
  });
};
const rms = (x) => Math.sqrt(x.reduce((a, v) => a + v * v, 0) / x.length);

const out = [new Float32Array(Math.round(LEAD * RATE))];
for (const start of STARTS) {
  const x = pcm.slice(Math.round(start * RATE), Math.round(start * RATE) + n);
  for (let i = 0; i < n; i++) x[i] *= Math.min(1, i / (0.004 * RATE), (n - i) / (0.09 * RATE));
  let gain = LOUD / rms(x), y = press(x, gain);
  for (let k = 0; k < 8; k++) y = press(x, (gain *= LOUD / rms(y)));
  console.log(`${start} с: громкость ${Math.round(rms(y))}, пик ${Math.round(y.reduce((a, v) => Math.max(a, Math.abs(v)), 0))}`);
  out.push(y, new Float32Array(Math.round(GAP * RATE)));
}
const all = out.flatMap((a) => [...a]), b = Buffer.alloc(44 + all.length * 2);
b.write('RIFF', 0); b.writeUInt32LE(b.length - 8, 4); b.write('WAVEfmt ', 8); b.writeUInt32LE(16, 16);
b.writeUInt16LE(1, 20); b.writeUInt16LE(1, 22); b.writeUInt32LE(RATE, 24); b.writeUInt32LE(RATE * 2, 28);
b.writeUInt16LE(2, 32); b.writeUInt16LE(16, 34); b.write('data', 36); b.writeUInt32LE(all.length * 2, 40);
all.forEach((v, i) => b.writeInt16LE(Math.round(v), 44 + i * 2));
fs.writeFileSync('crates/audio/data/snow.wav', b);
