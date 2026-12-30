// Прежняя игра по той же записке, что и `dreamland --play`: снимки рядом с новыми.
//   node golden/port/old-play.mjs <папка прежней игры> <пустая папка данных> <записка.txt> <куда класть снимки>
// GAME_TOOLS — папка, где стоят playwright и electron (сама игра с её node_modules).
// Окно — за краем экрана. Команды — в crates/app/src/play.rs; чего прежняя игра не умеет, пропускается.
import { createRequire } from 'node:module';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
const [, , rootArg, data, note, out] = process.argv, root = path.resolve(rootArg);
const tools = createRequire(path.resolve(process.env.GAME_TOOLS ?? root, 'package.json'));
const { _electron } = tools('playwright');
const lines = fs.readFileSync(note, 'utf8').split(/\r?\n/).map((l) => l.trim()).filter((l) => l && !l.startsWith('#'));
let [w, h, k] = (lines.find((l) => l.startsWith('size '))?.split(/\s+/).slice(1) ?? [1280, 800, 1]).map(Number);
fs.mkdirSync(out, { recursive: true });
fs.mkdirSync(data, { recursive: true });
const app = await _electron.launch({
  executablePath: tools('electron'),
  args: [path.join(path.dirname(fileURLToPath(import.meta.url)), 'quiet.cjs'), '--mute-audio', `--force-device-scale-factor=${k}`],
  env: { ...process.env, DREAMLAND_OLD: root, KUBOMIR_DATA_DIR: path.resolve(data), KUBOMIR_NICK: process.env.KUBOMIR_NICK ?? 'Проверка', KUBOMIR_BIND: '127.0.0.1' },
});
const code = { Mouse0: 'left', Mouse1: 'middle', Mouse2: 'right' };
let failed = false;
try {
  const page = await app.firstWindow();
  page.setDefaultTimeout(30_000);
  page.on('pageerror', (e) => console.log(`ошибка страницы: ${e.message}`));
  await page.locator('[data-action="single"]').waitFor();
  const resize = async () => {
    await app.evaluate((_, s) => globalThis.quietWindow.setContentSize(...s), [Math.round(w / k), Math.round(h / k)]);
    await page.waitForTimeout(300);
    const [iw, ih] = await page.evaluate(() => [innerWidth, innerHeight]), [tw, th] = [Math.round(w / k), Math.round(h / k)];
    if (iw === tw && ih === th) return;
    await app.evaluate((_, s) => globalThis.quietWindow.setContentSize(...s), [2 * tw - iw, 2 * th - ih]);
    await page.waitForTimeout(300);
  };
  await resize();
  const game = (run, arg) => page.evaluate(`(${run})(window.__game, ${JSON.stringify(arg ?? null)})`);
  const hook = async () => {
    // Игра видна снаружи, только пока открыт отладочный экран
    await page.keyboard.press('F3');
    await page.waitForFunction(() => window.kubomir?.game);
    await page.evaluate(() => { window.__game = window.kubomir.game; });
    await page.keyboard.press('F3');
  };
  for (const whole of lines) {
    const line = whole.replace(/^old /, ''); // команда только для прежней игры
    const cut = line.indexOf(' '), what = cut < 0 ? line : line.slice(0, cut), rest = cut < 0 ? '' : line.slice(cut + 1).trim();
    const n = rest.split(/\s+/).map(Number);
    try {
      if (what === 'size') { [w, h] = n; await resize(); }
      else if (what === 'wait') await page.waitForTimeout(n[0] * 1000);
      else if (what === 'ready') {
        await page.waitForFunction(() => document.getElementById('menu').hidden);
        await hook();
        await page.waitForFunction(() => { const g = window.__game, p = g.player.pos; return g.world.progressAround(p.x, p.z, g.world.renderRadius) >= 1; });
        await page.waitForTimeout(500);
      } else if (what === 'menu') await page.waitForFunction(() => !document.getElementById('menu').hidden && document.querySelector('[data-panel=status]').hidden);
      else if (what === 'key') { if (code[rest]) await page.mouse.click(0, 0, { button: code[rest] }); else await page.keyboard.press(rest); }
      else if (what === 'down') await (code[rest] ? page.mouse.down({ button: code[rest] }) : page.keyboard.down(rest));
      else if (what === 'up') await (code[rest] ? page.mouse.up({ button: code[rest] }) : page.keyboard.up(rest));
      else if (what === 'type') await page.keyboard.insertText(rest);
      else if (what === 'at') await page.mouse.move(n[0] / k, n[1] / k);
      else if (what === 'click') await page.mouse.click(n[0] / k, n[1] / k);
      else if (what === 'press') await page.locator('button:visible, .world-item:visible, label:visible', { hasText: rest }).last().click();
      else if (what === 'right') await page.mouse.click(n[0] / k, n[1] / k, { button: 'right' });
      else if (what === 'wheel') await page.mouse.wheel(0, -100 * n[0]);
      else if (what === 'look') await game('(g, [y, p]) => { g.player.yaw = y; g.player.pitch = p; }', n);
      else if (what === 'turn') await game('(g, [x, y]) => { g.input.onLook?.(x, y); }', n);
      else if (what === 'chat') await game("(g, text) => g.net.send({ type: 'chat', text })", rest);
      else if (what === 'js') console.log(await page.evaluate(rest));
      else if (what === 'radius') await page.evaluate((r) => { document.getElementById('set-radius').value = r; document.getElementById('set-radius').dispatchEvent(new Event('input', { bubbles: true })); document.getElementById('set-radius').dispatchEvent(new Event('change', { bubbles: true })); }, n[0]);
      else if (what === 'map') await page.evaluate((v) => { const e = document.getElementById('set-minimap'); e.value = v; for (const t of ['input', 'change']) e.dispatchEvent(new Event(t, { bubbles: true })); }, rest);
      else if (what === 'world') {
        const [name, seed, mode] = rest.split(/\s+/);
        await page.evaluate((o) => window.desktop.createWorld(o), { name, seed, mode: mode === 'творческий' ? 'creative' : 'survival', difficulty: 'peaceful' });
        await page.click('[data-panel=main] [data-action=single]');
        await page.locator('.world-item', { hasText: name }).first().click();
        await page.click('#world-play');
      } else if (what === 'shot') { await page.screenshot({ path: path.join(out, rest) }); console.log(`${rest}: снято`); }
      else if (what === 'film') {
        // Часы сценки ровные, вместо сервера — сообщения из файла
        const set = JSON.parse(fs.readFileSync(path.join(path.dirname(note), rest), 'utf8')), name = rest.replace('.json', '');
        await game(`async (g, set) => {
          const { sanitize } = await import(new URL('js/net.js', location.href).href);
          const film = window.__film ??= { sanitize, on: g.net.handler, send: g.net.send, update: g.update.bind(g), render: g.render.bind(g) };
          // Пока грузится место, сервер отвечает: без его слов о чанке тот не соберётся
          g.net.handler = (m) => { if (m.type === 'chunk') film.on(m); }; g.update = () => {}; g.render = () => {}; g.net.send = film.send;
          g.graphics.setMode('high');
          film.place = () => { const p = g.player; p.pos.set(...set.at); p.vel.set(0, 0, 0); p.flyAllowed = p.fly = set.fly !== false; p.yaw = set.yaw; p.pitch = set.pitch; };
          film.place();
          for (const [x0, y0, z0, x1, y1, z1, id] of set.blocks) for (let x = x0; x <= x1; x++) for (let y = y0; y <= y1; y++) for (let z = z0; z <= z1; z++) g.world.setBlock(x, y, z, id);
          for (let i = 0; i < 200 || (i < 3000 && g.world.progressAround(set.at[0], set.at[2], g.world.renderRadius) < 1); i++) { g.world.update(set.at[0], set.at[2], 40); await new Promise((r) => setTimeout(r, 5)); }
          g.net.handler = () => {}; g.net.send = () => {};
          film.place();
          g.day = set.day; g.time = set.time; g.clockFix = 0;
          film.left = set.events.filter(([, e]) => !String(e).startsWith('real '));
          film.heard = [];
          if (!film.ear) {
            film.ear = true;
            const s = g.sounds, note = (how, tell) => { const own = s[how].bind(s); s[how] = (...a) => { film.heard.push([film.k, ...tell(...a)]); return own(...a); }; };
            note('play', (name, gain = 1, pan = 0) => [name ?? null, gain, pan]);
            note('playSwordSpin', (t) => ['меч крутится', t, 0]);
            note('playMusic', (url) => [url.split('/').pop().replace('.mp3', ''), 1, 0]);
            note('ring', (t) => ['звон', t, 0]);
          }
        }`, set);
        // Окно за краем экрана не держит курсор: говорим игре, что он пойман, иначе мышь работает по-браузерному
        if (set.events.some(([, e]) => String(e).startsWith('real '))) await game('(g) => { g.input.locked = true; }');
        const real = set.events.filter(([, e]) => String(e).startsWith('real '));
        const dt = 1 / set.fps, count = Math.floor(set.fps * set.seconds);
        for (let i = 0; i < count; i++) {
          while (real.length && real[0][0] <= i * dt) {
            const [, act, key] = real.shift()[1].split(' '), mouse = code[key];
            if (act !== 'up') await (mouse ? page.mouse.down({ button: mouse }) : page.keyboard.down(key));
            if (act !== 'down') await (mouse ? page.mouse.up({ button: mouse }) : page.keyboard.up(key));
          }
          const png = await game(`async (g, [now, dt, k, silent]) => {
            const film = window.__film;
            film.k = k;
            while (film.left.length && film.left[0][0] <= now) {
              const e = film.left.shift()[1];
              if (typeof e !== 'string') { const m = film.sanitize(e); if (!m) throw new Error('не понимаю сообщение ' + JSON.stringify(e)); film.on(m); continue; }
              const [what, a, b] = e.split(' ');
              if (what === 'wake') { const { WakeUp } = await import(new URL('js/wake-up.js', location.href).href); g.waking = new WakeUp({ blockAt: g.blockAt, sounds: g.sounds, hp: g.hp }); }
              if (what === 'down' || what === 'up') { const on = what === 'down'; if (a === 'Mouse0') { g.input.attack = on; if (on) g.input.actions.push('hit'); } }
              else if (what === 'look') { g.player.yaw = +a; g.player.pitch = +b; }
              else if (what === 'key') g.input.actions.push(a.replace('Digit', 'slot:').replace(/\\d$/, (d) => d - 1));
            }
            film.update(dt);
            film.render();
            if (silent) return '';
            return document.getElementById('game').toDataURL('image/png').split(',')[1];
          }`, [i * dt, dt, i, !!set.silent]);
          if (!set.silent) fs.writeFileSync(path.join(out, `${name}-${String(i).padStart(3, '0')}.png`), set.page ? await page.screenshot() : Buffer.from(png, 'base64'));
        }
        fs.writeFileSync(path.join(out, `${name}-слух.json`), JSON.stringify(await game('() => window.__film.heard')));
        console.log(`${rest}: кадров ${count}`);
      }
      else if (what !== 'say' && what !== 'new') throw new Error('неизвестная команда');
    } catch (e) { throw new Error(`«${line}»: ${e.message}`); }
  }
} catch (e) { failed = true; console.log(`не вышло: ${e.message}`); } finally { await app.close(); }
process.exit(failed ? 1 : 0);
