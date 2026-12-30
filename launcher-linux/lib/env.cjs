// Переменные среды для игры. AppImage подставляет себя в пути к программам и библиотекам: игре это ни к чему,
// а чужие библиотеки из неё могут и уронить. Без Electron — чтобы проверять тестами.

const OWN = /^(APPDIR|APPIMAGE|ARGV0|OWD|ELECTRON_.*|CHROME_.*|DREAMLAND_.*)$/;

function ownEnv(env) {
  const inside = (p) => env.APPDIR && (p === env.APPDIR || p.startsWith(`${env.APPDIR}/`));
  const out = {};
  for (const [key, value] of Object.entries(env)) {
    if (OWN.test(key)) continue;
    const parts = value.split(':'), left = parts.filter((p) => !inside(p));
    if (left.length === parts.length) out[key] = value;
    else if (left.some(Boolean)) out[key] = left.join(':');
  }
  return out;
}

module.exports = { ownEnv };
