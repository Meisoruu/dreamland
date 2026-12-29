// Какой файл отдать окну игры по адресу app://game/… (используется в main.js). Отдельный модуль —
// чтобы проверять без Electron. null — такого файла нет (битый адрес, выход за папку игры).

const path = require('node:path');

function resolveAppFile(pathname, gameDir, threePath) {
  if (pathname === '/vendor/three.module.js') return threePath;
  let rel;
  try {
    rel = decodeURIComponent(pathname);
  } catch {
    return null; // битая %-последовательность в адресе
  }
  if (rel.includes('\0')) return null;
  const file = path.normalize(path.join(gameDir, rel));
  return file.startsWith(gameDir + path.sep) ? file : null;
}

module.exports = { resolveAppFile };
