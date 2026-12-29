// Текст для кнопки «Скопировать лог»: конец общего лога и то, что случилось в окне игры.
// Имя пользователя Windows из путей убираем: лог отправляют другим людям.

const os = require('node:os');

const TAIL = 300; // последних строк лога

// log — содержимое kubomir.log, start — метка запуска (строки до неё — от прошлых запусков), report — текст из окна
// specs — характеристики компьютера (pcSpecs), строки «название: значение»
function buildReport({ log, report, version, specs = [], home = os.homedir() }) {
  const lines = String(log).split(/\r?\n/).filter(Boolean);
  const from = lines.findLastIndex((l) => l.includes('] Запуск dreamland'));
  const text = [
    `dreamland ${version}, Windows ${os.release()}`,
    ...(specs.length ? ['', '--- компьютер ---', ...specs, ''] : []),
    String(report ?? '').slice(0, 20000),
    '',
    '--- лог игры ---',
    ...lines.slice(Math.max(0, from)).slice(-TAIL),
  ].join('\n');
  if (!home) return text;
  const user = home.split(/[\\/]/).pop();
  const esc = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  // C:\Users\имя, C:/Users/имя и C:%5CUsers… в адресах файлов
  return user ? text.replace(new RegExp(`(Users(?:\\\\{1,2}|/|%5C))${esc(user)}(?=[\\\\/%\\s"':)]|$)`, 'gi'), '$1***') : text;
}

// Характеристики компьютера. Имя компьютера и пользователя сюда не попадают. displays — screen.getAllDisplays() из Electron
function pcSpecs(displays = []) {
  const cpus = os.cpus(), gb = (n) => (n / 2 ** 30).toFixed(1);
  return [
    `Система: ${os.version()} (${os.release()}, ${os.arch()})`,
    `Процессор: ${cpus[0]?.model.trim() ?? '?'}, потоков ${cpus.length}`,
    `Память: ${gb(os.totalmem())} ГБ, свободно ${gb(os.freemem())} ГБ`,
    ...displays.map((d, i) => `Экран${displays.length > 1 ? ` ${i + 1}` : ''}: ${Math.round(d.size.width * d.scaleFactor)}×${Math.round(d.size.height * d.scaleFactor)}, ${Math.round(d.displayFrequency) || '?'} Гц, масштаб ${Math.round(d.scaleFactor * 100)}%`),
  ];
}

module.exports = { buildReport, pcSpecs, TAIL };
