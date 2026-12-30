// Проверка FPS новой игры без рук и таблица средних.
//   node golden/measure.mjs run <exe> <файл отчётов> <пустая папка для данных> vulkan dx12 …   — по прогону на каждый интерфейс, отчёты дописать в файл
//   node golden/measure.mjs table <файл отчётов>                                             — средние по каждому интерфейсу
// Окно занимает весь экран и отбирает клавиатуру: перед запуском посмотреть, не играет ли автор.
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
const [, , what, ...rest] = process.argv;
if (what === 'run') {
  const [exe, file, data, ...apis] = rest;
  for (const api of apis) {
    const r = spawnSync(exe, ['--check', `--${api}`, '--full'], { encoding: 'utf8', timeout: 60_000, env: { ...process.env, KUBOMIR_DATA_DIR: data } });
    // журнал, который игра пишет рядом с отчётом, не нужен: в нём папки этого компьютера; долгие кадры — нужны
    const slow = `${r.stdout}\n${r.stderr}`.split('\n').filter((l) => l.includes('Долгий кадр'));
    const report = r.stdout.split('\n').filter((l) => !/^\[\d{4}-/.test(l)).join('\n');
    fs.appendFileSync(file, `=== ${api}, ${new Date().toLocaleString('ru')}\n${report}${slow.join('\n')}\n`);
    console.log(`${api}: код ${r.status}`, r.stdout.match(/^Всего: .*/m)?.[0] ?? r.stdout.slice(0, 300));
  }
} else {
  const runs = {};
  for (const part of fs.readFileSync(rest[0], 'utf8').split('=== ').slice(1)) {
    const api = part.split(',')[0], n = (re) => Number(part.match(re)?.[1]);
    const line = (name) => {
      const of = (re) => n(new RegExp(`^${name}: .*?${re}`, 'm'));
      return [of('средний (\\d+) FPS'), of('кадров (\\d+) FPS'), of('долгий кадр ([\\d.]+)'), of('готовит кадр ([\\d.]+)'), of('худший ([\\d.]+)\\)')];
    };
    const passes = [...(part.match(/^Время (?:видео)?карты: (.*)$/m)?.[1] ?? '').matchAll(/([\d.]+) мс \(худший/g)].map((m) => Number(m[1]));
    (runs[api] ??= []).push({
      всего: line('Всего'), осмотр: line('Осмотр на месте'), полёт: line('Полёт, мир достраивается'),
      карта: [passes.reduce((a, b) => a + b, 0)], рисование: [n(/draw calls (\d+)/), n(/треугольников (\d+)/)],
      память: [n(/занято ([\d.]+) МБ/), n(/(?:выделено|под грани) ([\d.]+) МБ/)],
    });
  }
  for (const [api, list] of Object.entries(runs)) {
    console.log(`${api}, прогонов ${list.length}`);
    for (const key of Object.keys(list[0])) console.log(`  ${key}: ${list[0][key].map((_, i) => +(list.reduce((a, r) => a + r[key][i], 0) / list.length).toFixed(2)).join(' / ')}`);
  }
}
