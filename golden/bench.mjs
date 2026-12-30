// Проверка FPS старой игры без рук: печатает её отчёт и время видеокарты по проходам.
//   node bench.mjs <папка игры> <пустая папка для данных> [full] [shot] [plain]
//   full — на весь экран; shot — снимок look.png (сам снимок даёт рывок, для чисел запускай без него)
import { createRequire } from 'node:module';
import path from 'node:path';
const [, , root, data, ...flags] = process.argv, dir = path.resolve(data);
const { _electron } = createRequire(path.resolve(root, 'package.json'))('playwright');
const app = await _electron.launch({
  cwd: path.resolve(root), args: ['.', '--mute-audio'],
  env: { ...process.env, KUBOMIR_DATA_DIR: dir, KUBOMIR_NICK: 'Проверка', KUBOMIR_BIND: '127.0.0.1' },
});
try {
  const page = await app.firstWindow();
  page.setDefaultTimeout(60_000);
  await page.locator('[data-action="single"]').waitFor();
  await app.evaluate(({ clipboard }) => { clipboard.writeText = (text) => { globalThis.copied = text; }; }); // буфер обмена не трогаем
  await page.evaluate(() => { // таймеры видеокарты: каждый 7-й кадр, отдельно на каждый буфер
    const gl = document.getElementById('game').getContext('webgl2'), ext = gl.getExtension('EXT_disjoint_timer_query_webgl2');
    const sums = {}, wait = [];
    let frames = 0, frame = 0, on = false, now = null, buffer = null, size = '';
    const stop = () => { if (now) { gl.endQuery(ext.TIME_ELAPSED_EXT); wait.push(now); now = null; } };
    const wrap = (name, before) => { const old = gl[name].bind(gl); gl[name] = (...a) => { before(...a); return old(...a); }; };
    const draw = () => {
      if (!on) return;
      if (!now) { now = { query: gl.createQuery(), pass: `${buffer ? 'буфер' : 'экран'} ${size}`, calls: 0 }; gl.beginQuery(ext.TIME_ELAPSED_EXT, now.query); }
      now.calls++;
    };
    wrap('bindFramebuffer', (target, f) => { if (target !== gl.READ_FRAMEBUFFER) { stop(); buffer = f; } });
    wrap('viewport', (x, y, w, h) => { size = `${w}×${h}`; });
    for (const name of ['drawElements', 'drawArrays', 'drawElementsInstanced']) wrap(name, draw);
    const tick = () => {
      stop();
      on = !!ext && ++frame % 7 === 0;
      if (on) frames++;
      for (let i = wait.length - 1; i >= 0; i--) {
        const { query, pass, calls } = wait[i];
        if (!gl.getQueryParameter(query, gl.QUERY_RESULT_AVAILABLE)) continue;
        const s = (sums[pass] ??= { ms: 0, passes: 0, calls: 0 });
        s.ms += gl.getQueryParameter(query, gl.QUERY_RESULT) / 1e6; s.passes++; s.calls = Math.max(s.calls, calls);
        gl.deleteQuery(query); wait.splice(i, 1);
      }
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
    window.passes = () => Object.entries(sums).map(([pass, s]) => `${pass}: ${(s.ms / frames).toFixed(2)} мс на кадр, проход ${(s.ms / s.passes).toFixed(2)} мс, вызовов до ${s.calls}`).join('\n');
  });
  if (flags.includes('plain')) { // низкая графика без облаков: примерно то, что новая игра рисует на этапе 1
    await page.evaluate(() => {
      for (const [id, value] of [['set-graphics', 'low'], ['set-clouds', 'off']]) {
        const field = document.getElementById(id);
        field.value = value;
        field.dispatchEvent(new Event('change'));
      }
    });
  }
  if (flags.includes('full')) await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0].setFullScreen(true));
  await page.waitForTimeout(1200);
  await page.click('[data-panel=main] [data-action=bench]');
  const left = (s) => page.waitForFunction((text) => document.getElementById('bench-bar').textContent.includes(text), `осталось ${s} с`);
  if (flags.includes('shot')) {
    await left(15);
    await page.screenshot({ path: path.join(dir, 'look.png') });
  }
  await left(3);
  console.log(await page.evaluate(() => window.passes()));
  await page.locator('[data-panel=bench]').waitFor();
  await page.click('#bench-log');
  await page.waitForTimeout(400);
  console.log(await app.evaluate(() => globalThis.copied));
} finally {
  await app.close();
}
