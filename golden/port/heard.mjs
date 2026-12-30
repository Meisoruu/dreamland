// Сравнить списки звуков, которые пишет `film`: node golden/port/heard.mjs <старая> <новая> [сценка]
// Пара — тот же звук не дальше 2 кадров, громкость и сторона почти те же. Случайные по времени — по числу и громкости.
import fs from 'node:fs';
import path from 'node:path';
const [, , a, b, only] = process.argv, seen = new Set();
const chance = /^(wind|rain|rainWood|bird|cricket|thunder|crackle|sizzle|cavern|cascade|water|boil|timber|airPop|break:stone|меч крутится|toss|catch|bleat|moo|cluck|lamb|calf|chick)$|_idle$/;
const bank = fs.readFileSync(new URL('../../crates/audio/src/palette.rs', import.meta.url), 'utf8');
const real = (name) => bank.includes(`"${name}"`) || /^(звон|меч крутится|start)$/.test(name); // чего нет в записи, то и не звучит
const read = (dir, f) => JSON.parse(fs.readFileSync(path.join(dir, f), 'utf8')).filter((s) => s[1] && s[2] > 0.01 && real(s[1]));
// Громкость врагов случайна (0,8–1,15), голоса животных звучат в случайную минуту
const loose = /^(crag|dusk|rustle|skeleton)_/;
let bad = 0;
for (const f of fs.readdirSync(a).filter((f) => f.endsWith('-слух.json') && (!only || f.startsWith(`${only}-слух`)))) {
  const old = read(a, f), now = read(b, f), rest = [...now], lost = [];
  for (const s of old) {
    seen.add(s[1]);
    const k = rest.findIndex((n) => n[1] === s[1] && Math.abs(n[0] - s[0]) <= 2 && (loose.test(s[1]) ? n[2] / s[2] < 1.45 && s[2] / n[2] < 1.45 : Math.abs(n[2] - s[2]) <= 0.02 + 0.05 * s[2]) && Math.abs(n[3] - s[3]) <= 0.05);
    if (k < 0) lost.push(s); else rest.splice(k, 1);
  }
  const show = (l) => l.map((s) => `${s[0]} ${s[1]} ${s[2].toFixed(2)} ${s[3].toFixed(2)}`).join('; ');
  const sums = (l) => { const m = {}; for (const s of l) (m[s[1]] ??= []).push(s[2]); return Object.entries(m).map(([n, g]) => `${n}×${g.length} (${Math.min(...g).toFixed(2)}–${Math.max(...g).toFixed(2)})`).join(', '); };
  const [l1, r1] = [lost, rest].map((l) => l.filter((s) => !chance.test(s[1]))), [l2, r2] = [old, now].map((l) => l.filter((s) => chance.test(s[1])));
  if (l1.length || r1.length) bad++;
  console.log(`${f.replace('-слух.json', '')}: старая ${old.length}, новая ${now.length}${l1.length ? `\n   нет в новой: ${show(l1)}` : ''}${r1.length ? `\n   лишние в новой: ${show(r1)}` : ''}${l2.length + r2.length ? `\n   случайные: старая ${sums(l2)} | новая ${sums(r2)}` : ''}`);
}
console.log(`сценок с отличиями: ${bad}; разных звуков: ${seen.size}`);
