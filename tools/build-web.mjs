// Веб-версия (одиночная игра в браузере): собирает dist-web/ — страница index.html, game/, server/, web/.
// three.js — с jsDelivr (точная версия), узловые модули сервера — заглушки web/shim через import map.
// Запуск: node tools/build-web.mjs

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const OUT = path.join(ROOT, 'dist-web');
fs.rmSync(OUT, { recursive: true, force: true });

const copy = (from, filter = () => true) => {
  for (const f of fs.readdirSync(path.join(ROOT, from), { recursive: true })) {
    const src = path.join(ROOT, from, f);
    if (fs.statSync(src).isDirectory() || !filter(f)) continue;
    fs.mkdirSync(path.dirname(path.join(OUT, from, f)), { recursive: true });
    fs.copyFileSync(src, path.join(OUT, from, f));
  }
};
copy('game', (f) => f !== 'index.html' && f !== 'package.json');
copy('server', (f) => f.endsWith('.mjs') && f !== 'host.mjs');
copy('web');

const html = fs.readFileSync(path.join(ROOT, 'game', 'index.html'), 'utf8');
const body = html.slice(html.indexOf('<body>') + 6, html.lastIndexOf('</body>')).replace(/<script[^>]*src="js\/main\.js"[^>]*><\/script>/, '');
const imports = {
  three: 'https://cdn.jsdelivr.net/npm/three@0.160.0/build/three.module.js',
  'node:fs': './web/shim/fs.js', 'node:path': './web/shim/path.js', 'node:crypto': './web/shim/crypto.js',
  'node:http': './web/shim/http.js', ws: './web/shim/ws.js',
};
const page = `<title>dreamland</title>
<link rel="icon" href="game/icon.png">
<link rel="stylesheet" href="game/style.css">
<style>
  /* Веб-версия: только одиночная игра — сервер для друзей и подключение по адресу работают в приложении */
  [data-action="create"], [data-action="connect"] { display: none !important; }
  .web-note { margin: 6px 0 0; font-size: 12px; line-height: 1.4; text-align: center; opacity: 0.7; }
</style>
<script type="importmap">${JSON.stringify({ imports })}</script>
${body}
<script type="module" src="web/boot.js"></script>
`;
fs.writeFileSync(path.join(OUT, 'index.html'), page);
console.log(`dist-web: ${fs.readdirSync(OUT, { recursive: true }).length} файлов`);
