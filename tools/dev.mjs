// Отдельный профиль и панели диагностики только для запуска через Playwright.
import { _electron as electron } from 'playwright';
import { mkdir, mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
const smoke = process.argv.includes('--smoke');
const profile = smoke ? await mkdtemp(join(tmpdir(), 'kubomir-check-')) : join(root, '.tmp', 'dev');
await mkdir(profile, { recursive: true });

async function addTools(page) {
  for (const file of [
    'stats.js/build/stats.min.js',
    'lil-gui/dist/lil-gui.umd.min.js',
    'spectorjs/dist/spector.bundle.js',
  ]) {
    await page.addScriptTag({ path: join(root, 'node_modules', file) });
  }
  await page.evaluate(() => {
    const { window, document } = globalThis;
    const stats = new window.Stats();
    document.body.append(stats.dom);
    // Stats измеряет частоту обновления окна. Для FPS игрового цикла есть F3.
    function tick() {
      stats.update();
      window.requestAnimationFrame(tick);
    }
    tick();
    const gui = new window.lil.GUI({ title: 'dreamland · разработка' });
    const tools = {
      stats: true,
      inspect() {
        const spector = new window.SPECTOR.Spector();
        spector.spyCanvas(document.getElementById('game'));
        spector.displayUI();
        inspect.disable();
      },
    };
    gui
      .add(tools, 'stats')
      .name('Частота окна')
      .onChange((show) => {
        stats.dom.style.display = show ? 'block' : 'none';
      });
    const inspect = gui.add(tools, 'inspect').name('Открыть Spector.js');
  });
}

let app;
try {
  app = await electron.launch({
    cwd: root,
    args: ['.'],
    env: { ...process.env, KUBOMIR_DATA_DIR: profile, KUBOMIR_NO_UPNP: '1', KUBOMIR_BIND: '127.0.0.1' },
    timeout: 120000,
  });
  const page = await app.firstWindow({ timeout: 120000 });
  page.setDefaultTimeout(60000);
  const errors = [];
  page.on('pageerror', (err) => {
    console.error(err);
    errors.push(err);
  });
  await page.locator('[data-action="single"]').waitFor();
  console.log('Открыто главное меню.');
  await addTools(page);
  if (smoke) {
    await page.locator('#nick').fill('Test');
    await page.locator('[data-action="single"]').click();
    await page.locator('[data-action="worldNew"]').click();
    await page.locator('#world-name').fill('Проверка');
    await page.locator('#world-seed').fill('1234');
    await page.locator('#world-create').click();
    console.log('Создаётся временный мир.');
    await page.locator('#hud').waitFor({ timeout: 90000 });
    await page.getByText('Открыть Spector.js', { exact: true }).click();
    if (errors.length) throw errors[0];
    console.log('Мир загружен, панели диагностики открыты.');
  } else {
    await app.waitForEvent('close', { timeout: 0 });
    app = null;
  }
} finally {
  await app?.close();
  if (smoke) await rm(profile, { recursive: true, force: true, maxRetries: 4 });
}
