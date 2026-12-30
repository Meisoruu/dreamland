// Переписать THIRD-PARTY.md по `cargo metadata`: что попадает в программу для Windows и для Linux и под какой лицензией,
// и собрать тексты лицензий в crates/app/data/licenses.txt — он вшит в программу.
//   node tools/licenses.mjs
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
const meta = JSON.parse(execFileSync('cargo', ['metadata', '--format-version', '1', '--filter-platform', 'x86_64-pc-windows-msvc', '--filter-platform', 'x86_64-unknown-linux-gnu'], { maxBuffer: 1 << 28 }));
const packages = new Map(meta.packages.map((p) => [p.id, p]));
const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
const ours = new Set(meta.workspace_members);
// Только то, что вшивается в программу: без зависимостей проверок и сборочных скриптов
const seen = new Set(), queue = [...ours].filter((id) => packages.get(id).name === 'dreamland');
while (queue.length) {
  const id = queue.pop();
  if (seen.has(id)) continue;
  seen.add(id);
  for (const d of nodes.get(id).deps) if (d.dep_kinds.some((k) => k.kind === null)) queue.push(d.pkg);
}
const list = [...seen].filter((id) => !ours.has(id)).map((id) => packages.get(id)).sort((a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version));
// Разрешающие лицензии; из «OR» хватает одной такой, из «AND» нужны все
const free = new Set(['MIT', 'Apache-2.0', 'Apache-2.0 WITH LLVM-exception', 'BSD-2-Clause', 'BSD-3-Clause', 'Zlib', 'ISC', 'Unicode-3.0', 'Unicode-DFS-2016', 'CC0-1.0', '0BSD', 'BSL-1.0', 'Unlicense', 'MIT-0']);
const fine = (text) => text.replaceAll('/', ' OR ').split(/\s+AND\s+/).every((part) => part.replace(/[()]/g, '').split(/\s+OR\s+/).some((l) => free.has(l.trim())));
const bad = list.filter((p) => !p.license || !fine(p.license));
const rows = list.map((p) => `| ${p.name} | ${p.version} | ${p.license ?? 'не указана'} | ${p.repository ?? ''} |`);
fs.writeFileSync('THIRD-PARTY.md', `# Чужие библиотеки

Составлено командой \`node tools/licenses.mjs\` по \`cargo metadata\`: всё, что вшивается в программу для Windows и для Linux. Лицензии с выбором («OR») берём по разрешающей: MIT, Apache-2.0, BSD, Zlib и подобные. Кода под GPL и LGPL нет.

Кроме библиотек из таблицы в программу для Windows вшит компилятор шейдеров DirectX Shader Compiler (Microsoft, лицензия University of Illinois / NCSA, https://github.com/microsoft/DirectXShaderCompiler): его готовую сборку приносит \`mach-dxcompiler-rs\`. Этот пакет взят в папку \`vendor\` с одной правкой: архив скачивается один раз и сверяется по отпечатку. Шрифт Segoe UI не вшит: программа читает его из Windows. В программу для Linux вшиты свободные шрифты Noto Sans, Noto Sans Mono (SIL Open Font License 1.1) и DejaVu Sans (своя свободная лицензия): \`crates/client/fonts\`.

Лаунчер для Linux — это Electron (MIT) с Chromium внутри: их лицензии лежат в самом лаунчере, файлы \`LICENSE\` и \`LICENSES.chromium.html\`.

Тексты лицензий вшиты в программу (\`crates/app/data/licenses.txt\`): \`dreamland.exe --licenses файл.txt\` запишет их, тот же файл лежит рядом с готовой сборкой.

| Библиотека | Версия | Лицензия | Откуда |
|---|---|---|---|
${rows.join('\n')}
`);
console.log(`библиотек ${list.length}, с непонятной лицензией ${bad.length}`, bad.map((p) => `${p.name}: ${p.license}`).join('; '));

// --- Тексты ---
const read = (f) => fs.readFileSync(f, 'utf8').replace(/^\uFEFF/, '').replace(/\r\n?/g, '\n').replace(/[ \t]+$/gm, '').trim();
const texts = new Map(), silent = [];
const add = (text, who) => { const key = text.replace(/\s+/g, ' '); if (!texts.has(key)) texts.set(key, { text, who: [] }); texts.get(key).who.push(who); };
for (const p of list) {
  const dir = path.dirname(p.manifest_path), files = fs.readdirSync(dir).filter((f) => /^(licen[cs]e|copying|notice|copyright|unlicense)/i.test(f) && !/gpl/i.test(f) && fs.statSync(path.join(dir, f)).isFile()); // из выбора лицензий GPL не берём
  const who = `${p.name} ${p.version}`;
  if (!files.length) silent.push(p);
  for (const f of files) add(read(path.join(dir, f)), who);
}
// В пакете текста нет: пишем, кто автор и под какой лицензией, а сами тексты MIT и Apache есть в этом же файле
const plain = silent.map((p) => `${p.name} ${p.version} — ${p.license}; ${p.authors.map((a) => a.replace(/\s*<[^>]*>/, '')).join(', ') || 'авторы проекта'}; ${p.repository ?? ''}`);
const extra = [['dreamland', 'reference/LICENSE'], ['three.js (клиент для телефона)', 'reference/node_modules/three/LICENSE'], ['Звуки и музыка', 'crates/audio/data/CREDITS.md'], ['DirectX Shader Compiler (игра для Windows)', 'vendor/dxc/LICENSE.TXT'],
  ['Шрифты Noto Sans и Noto Sans Mono (игра для Linux)', 'crates/client/fonts/Noto-OFL.txt'], ['Шрифт DejaVu Sans (игра для Linux)', 'crates/client/fonts/DejaVu-LICENSE.txt']];
const line = '='.repeat(100);
const parts = [
  'dreamland: лицензии игры и всего, что в неё вшито.\n',
  ...extra.map(([who, f]) => `${line}\n${who}\n${line}\n\n${read(f)}\n`),
  ...[...texts.values()].map(({ text, who }) => `${line}\n${who.join(', ')}\n${line}\n\n${text}\n`),
  `${line}\nБез своего файла лицензии в пакете (тексты MIT, Apache-2.0 и других — выше)\n${line}\n\n${plain.join('\n')}\n`,
];
fs.mkdirSync('crates/app/data', { recursive: true });
fs.writeFileSync('crates/app/data/licenses.txt', parts.join('\n'));
console.log(`текстов ${texts.size}, без текста ${silent.length}: ${silent.map((p) => p.name).join(' ')}; ${(parts.join('').length / 1024).toFixed(0)} КБ`);
