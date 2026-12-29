// Жажда на сервере: убывает и приходит игроку (needs), на нуле — урон до одного сердца (harm), бег и пустыня
// ускоряют; в творчестве и при /thirst выкл не действует; /thirst — только хост и хранится в мире; /locate.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { startServer, sleep, waitUntil } from './helpers.mjs';
import { BIOME, Generator } from '../game/js/worldgen.js';

const FAST = { thirst: { secondsPerUnit: 0.05, damageEvery: 0.2 } }; // вся шкала — за секунду, урон — 5 раз в секунду
const isSystem = (re) => (m) => m.system === true && re.test(m.text);

// Ближайший к точке появления столбец, подходящий под условие (поиск по спирали)
function findColumn(world, ok) {
  const sx = Math.floor(world.spawn.x), sz = Math.floor(world.spawn.z);
  for (let r = 0; r < 3000; r += 8) {
    const steps = Math.max(1, Math.floor(r / 4));
    for (let k = 0; k < steps; k++) {
      const a = (k / steps) * Math.PI * 2;
      const x = Math.round(sx + Math.cos(a) * r), z = Math.round(sz + Math.sin(a) * r);
      const col = world.gen.column(x, z);
      if (ok(col)) return { x, z, col };
    }
  }
  throw new Error('Подходящий столбец не найден — смените TEST_SEED');
}

test('жажда идёт: needs при смене показанного значения; на нуле — harm с порогом 2 (жажда не убивает)', async (t) => {
  const s = await startServer({ mode: 'survival', survival: FAST });
  t.after(() => s.stop());
  const a = await s.join('Жаждущий');
  assert.equal(a.welcome.thirst, true, 'выживание и /thirst вкл — жажда действует');
  assert.deepEqual(a.welcome.needs, { th: 20, ps: 0 });
  assert.equal(a.welcome.hp, 20);
  const first = await a.waitFor('needs');
  assert.equal(first.on, true);
  // Здесь шкала тает на 20 единиц в секунду: под нагрузкой (весь набор тестов) тик сервера опаздывает,
  // и первое значение может уйти на 2–3 единицы — допускаем опоздание до 0.2 с
  assert.ok(first.th < 20 && first.th >= 16, `показанное значение сменилось: ${first.th}`);
  assert.equal(first.ps, 0);
  await a.waitFor('needs', (m) => m.th === 0, 3000);
  a.clearInbox();
  const h = await a.waitFor('harm', () => true, 2000);
  assert.deepEqual(h, { type: 'harm', amount: 1, cause: 'thirst', floor: 2 });
  await a.waitFor('harm', () => true, 1000); // и дальше — каждые damageEvery
  assert.equal(a.inbox.filter((m) => m.type === 'needs').length, 0, 'на нуле показанное значение не меняется — needs не шлётся');
});

test('бег и пустыня: сервер сам замечает их по движению и биому, жажда убывает быстрее', async (t) => {
  const s = await startServer({ mode: 'survival', survival: { thirst: { secondsPerUnit: 1 } } }); // стоя — единица в секунду
  t.after(() => s.stop());
  const a = await s.join('Бегун');
  const ses = s.session(a);
  const rate = async (ms) => {
    const th0 = ses.needs.thirst, t0 = Date.now();
    await sleep(ms);
    return (th0 - ses.needs.thirst) / ((Date.now() - t0) / 1000);
  };
  // Стоя — около 1 в секунду
  const still = await rate(1000);
  assert.ok(still > 0.8 && still < 1.25, `стоя: ${still}`);

  // Бег: сначала вверх над рельефом (сервер не держит игрока у земли), потом вбок ≈ 6.6 блока/с
  const p = { ...s.spawn, yaw: 0, pitch: 0 };
  const move = () => a.send({ type: 'move', x: Math.round(p.x * 100) / 100, y: Math.round(p.y * 100) / 100, z: p.z, yaw: 0, pitch: 0 });
  for (let i = 0; i < 34; i++) { p.y += 0.45; move(); await sleep(50); }
  ses.needs.thirst = 20;
  let running = true;
  const runner = (async () => { while (running) { p.x += 0.33; move(); await sleep(50); } })();
  try {
    await waitUntil(() => ses.sprint === true, 3000, 'бег замечен');
    const fast = await rate(800);
    assert.ok(fast > 1.8, `бегом быстрее (×2.5): ${fast}`);
  } finally {
    running = false;
    await runner;
  }
  // Шагом (≈ 3 блока/с) — уже не бег
  running = true;
  const walker = (async () => { while (running) { p.x += 0.15; move(); await sleep(50); } })();
  try {
    await waitUntil(() => ses.sprint === false, 3000, 'шаг — не бег');
  } finally {
    running = false;
    await walker;
  }
  await a.expectNone('correct', () => true, 50);

  // Пустыня: переносим игрока туда — биом под ногами проверяется раз в секунду
  const d = findColumn(s.world, (c) => c.biome === BIOME.DESERT);
  Object.assign(ses, { x: d.x + 0.5, y: d.col.h + 1, z: d.z + 0.5, sprint: false, runDist: 0 });
  ses.needs.thirst = 20;
  await waitUntil(() => ses.desert === true, 2500, 'пустыня замечена');
  const hot = await rate(1000);
  assert.ok(hot > 1.25 && hot < 1.8, `в пустыне ×1.5: ${hot}`);
});

test('творчество: жажды нет (thirst: false в welcome, шкала стоит); /mode выживание — снова идёт', async (t) => {
  const s = await startServer({ mode: 'creative', survival: FAST });
  t.after(() => s.stop());
  const host = await s.join('Хост', { token: s.server.hostToken });
  const a = await s.join('Строитель');
  assert.equal(a.welcome.thirst, false);
  assert.deepEqual(a.welcome.needs, { th: 20, ps: 0 });
  await a.expectNone('harm', () => true, 1200);
  await a.expectNone('needs', () => true, 0);
  assert.equal(s.session(a).needs.thirst, 20);
  host.send({ type: 'chat', text: '/mode выживание' });
  const on = await a.waitFor('needs', (m) => m.on === true);
  assert.equal(on.th, 20);
  await a.waitFor('harm', (m) => m.cause === 'thirst', 3000);
});

test('/thirst: только хост; выкл — шкала стоит, отравление снято, on: false; флаг хранится в мире', async (t) => {
  const s = await startServer({ mode: 'survival', survival: FAST });
  t.after(() => s.stop()); // если проверка упадёт раньше перезапуска
  const host = await s.join('Хост', { token: s.server.hostToken });
  const guest = await s.join('Гость');
  guest.send({ type: 'chat', text: '/thirst выкл' });
  await guest.waitFor('chat', isSystem(/только хост/));
  assert.equal(s.world.thirst, true);

  s.session(guest).needs.poison = 10; // отравлен — остальные видят
  assert.equal((await host.waitFor('fx', (m) => m.id === guest.id)).poison, true);
  host.send({ type: 'chat', text: '/thirst выкл' });
  const off = await guest.waitFor('needs', (m) => m.on === false);
  assert.equal(off.ps, 0, 'отравление снято');
  assert.equal((await host.waitFor('fx', (m) => m.id === guest.id)).poison, false);
  await guest.waitFor('chat', isSystem(/жажда выключена/));
  const th = s.session(guest).needs.thirst;
  guest.clearInbox();
  await guest.expectNone('harm', () => true, 600);
  assert.equal(s.session(guest).needs.thirst, th, 'не убывает');

  await s.stop({ keepDir: true });
  assert.equal(JSON.parse(fs.readFileSync(s.levelFile, 'utf8')).thirst, false);
  const s2 = await startServer({ dir: s.dir, mode: 'survival', survival: FAST });
  t.after(() => s2.stop({ keepDir: false }));
  const host2 = await s2.join('Хост', { token: s2.server.hostToken });
  assert.equal(host2.welcome.thirst, false, 'выключенная жажда сохранилась с миром');
  host2.send({ type: 'chat', text: '/thirst' });
  await host2.waitFor('chat', isSystem(/Сейчас: выключена/));
  await sleep(1100); // чат — не чаще раза в секунду
  host2.send({ type: 'chat', text: '/thirst вкл' });
  assert.equal((await host2.waitFor('needs', (m) => m.on === true)).on, true);
  await host2.waitFor('harm', () => true, 3000);
});

test('/locate: только хост; поиск генератора — координаты и расстояние; нет поиска — «недоступен»', async (t) => {
  const s = await startServer();
  t.after(() => s.stop());
  const host = await s.join('Хост', { token: s.server.hostToken });
  const guest = await s.join('Гость');
  guest.send({ type: 'chat', text: '/locate родник' });
  await guest.waitFor('chat', isSystem(/только хост/));

  const gen = s.world.gen;
  const calls = [];
  gen.locate = (kind, x, z) => {
    calls.push([kind, x, z]);
    return kind === 'spring' ? { x: x + 30, y: 41, z: z - 40 } : null;
  };
  host.send({ type: 'chat', text: '/locate родник' });
  const found = await host.waitFor('chat', isSystem(/родник/i));
  const fx = Math.floor(s.spawn.x) + 30, fz = Math.floor(s.spawn.z) - 40;
  const d = Math.round(Math.hypot(fx - s.spawn.x, fz - s.spawn.z));
  assert.match(found.text, new RegExp(`^Ближайший родник: x ${fx}, y 41, z ${fz} — ${d} блок`));
  assert.deepEqual(calls, [['spring', Math.floor(s.spawn.x), Math.floor(s.spawn.z)]]);
  await sleep(1100);
  host.send({ type: 'chat', text: '/locate mine' });
  assert.match((await host.waitFor('chat', isSystem(/шахт/i))).text, /не найдена/);
  await sleep(1100);
  host.send({ type: 'chat', text: '/locate клад' });
  assert.match((await host.waitFor('chat', isSystem(/locate/))).text, /родник \| шахта/);
  await sleep(1100);
  gen.locate = undefined; // своё поле закрывает поиск генератора (если он есть)
  host.send({ type: 'chat', text: '/locate шахта' });
  await host.waitFor('chat', isSystem(/недоступен/));
});

test('/locate с настоящим поиском генератора (если он уже есть)', async (t) => {
  if (typeof Generator.prototype.locate !== 'function') return t.skip('в worldgen.js пока нет gen.locate');
  const s = await startServer();
  t.after(() => s.stop());
  const host = await s.join('Хост', { token: s.server.hostToken });
  host.send({ type: 'chat', text: '/locate родник' });
  const m = await host.waitFor('chat', isSystem(/родник/i), 10_000);
  assert.match(m.text, /x -?\d+.*z -?\d+|не найден/);
});
