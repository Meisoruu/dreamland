// Снимки прежней игры — те же «замороженные» виды, что делает `dreamland --play` командой `scenes`.
//   node golden/snapshot.mjs <папка прежней игры> <пустая папка данных> <scenes.json> <куда класть> [уровень] [вид,вид…]
// GAME_TOOLS — папка с playwright и electron. Окно — за краем экрана. Место, время, ветер и облака заданы, интерфейса и
// существ нет, поэтому картинки можно сравнивать точка в точку.
import { createRequire } from 'node:module';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
const [, , rootArg, data, note, out, level = 'high', only] = process.argv, root = path.resolve(rootArg);
const tools = createRequire(path.resolve(process.env.GAME_TOOLS ?? root, 'package.json'));
const { _electron } = tools('playwright'), set = JSON.parse(fs.readFileSync(note, 'utf8'));
if (only) set.scenes = set.scenes.filter((v) => only.split(',').includes(v.name));
fs.mkdirSync(out, { recursive: true });
fs.mkdirSync(data, { recursive: true });
const app = await _electron.launch({
  executablePath: tools('electron'),
  args: [path.join(path.dirname(fileURLToPath(import.meta.url)), 'port/quiet.cjs'), '--mute-audio', '--force-device-scale-factor=1'],
  env: { ...process.env, DREAMLAND_OLD: root, KUBOMIR_DATA_DIR: path.resolve(data), KUBOMIR_NICK: 'Проверка', KUBOMIR_BIND: '127.0.0.1' },
});
try {
  const page = await app.firstWindow();
  page.setDefaultTimeout(60_000);
  await page.locator('[data-action="single"]').waitFor();
  const [w, h] = set.size;
  for (let i = 0, ask = [w, h]; i < 3; i++) {
    await app.evaluate((_, s) => globalThis.quietWindow.setContentSize(...s), ask);
    await page.waitForTimeout(300);
    const got = await page.evaluate(() => [innerWidth, innerHeight]);
    ask = [ask[0] + w - got[0], ask[1] + h - got[1]];
  }
  await page.click('[data-panel=main] [data-action=bench]');
  await page.waitForFunction(() => document.getElementById('bench-bar').textContent.includes('осталось'));
  await page.keyboard.press('F3');
  await page.waitForFunction(() => window.kubomir?.game);
  await page.evaluate(({ level }) => {
    const g = window.kubomir.game, gr = g.graphics;
    window.requestAnimationFrame = () => 0; // мир стоит, дальше кадры рисуем сами
    gr.setMode(level);
    const keep = new Set([g.world.group, gr.skyMesh, gr.stars, g.clouds.mesh, g.clouds.depthMesh]);
    for (const o of g.scene.children) if (!keep.has(o)) o.visible = false;
  }, { level });
  for (const v of set.scenes) {
    const r = await page.evaluate(async ({ v, set }) => {
      const g = window.kubomir.game, gr = g.graphics, cam = g.camera, canvas = document.getElementById('game');
      const [x, y, z] = v.at, wait = (ms) => new Promise((r) => setTimeout(r, ms));
      // У края мира части чанков нет совсем: ждём, пока готовых не перестанет прибавляться
      const ready = () => g.world.progressAround(x, z, g.world.renderRadius);
      for (let was = -1, since = performance.now(); ready() < 1 && performance.now() - since < 1500;) {
        if (ready() !== was) { was = ready(); since = performance.now(); }
        g.world.update(x, z, 40);
        await wait(2);
      }
      for (const [bx, by, bz, id] of v.blocks ?? []) g.world.setBlock(bx, by, bz, id);
      for (let i = 0; i < (v.blocks ? 60 : 4); i++) { g.world.update(x, z, 40); await wait(5); }
      cam.position.set(x, y, z);
      cam.rotation.set(v.pitch, v.yaw, 0, 'YXZ');
      cam.fov = set.fov;
      cam.updateProjectionMatrix();
      cam.updateMatrixWorld();
      gr.time = set.time;
      gr.swayT = set.sway;
      const light = gr.update({ dt: 0, phase: v.phase, cover: set.cover, wind: set.wind, under: !!v.under, fogFar: g.fogFar });
      g.world.setLight(light);
      gr.setHeldLights([]);
      g.clouds.grid.ready = false;
      g.clouds.update({ t: (set.day + v.phase) * g.dayLength, sky: g.skyState, phase: v.phase, camera: cam, fog: g.scene.fog, players: [], useSky: true });
      for (let i = 0; i < 4; i++) gr.render(); // тени и отражение обновляются по очереди
      return { loaded: g.world.progressAround(x, z, g.world.renderRadius), seed: g.world.gen.seed, radius: g.world.renderRadius, fogFar: g.fogFar, size: [canvas.width, canvas.height], sky: g.skyState, png: canvas.toDataURL('image/png').split(',')[1] };
    }, { v, set });
    const { png, ...about } = r;
    fs.writeFileSync(path.join(out, `${v.name.replaceAll(' ', '-')}.png`), Buffer.from(png, 'base64'));
    console.log(v.name, JSON.stringify(about));
  }
} finally {
  await app.close();
}
