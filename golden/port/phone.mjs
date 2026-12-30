// Игра с телефона: мобильный браузер (Edge без окна, касания вместо мыши) заходит на адрес, который открыла новая игра.
//   GAME_TOOLS=<папка игры> node golden/port/phone.mjs <порт> <куда снимки>
import { createRequire } from 'node:module';
import path from 'node:path';
const [, , port, out] = process.argv;
const { chromium } = createRequire(path.resolve(process.env.GAME_TOOLS, 'package.json'))('playwright');
const browser = await chromium.launch({ channel: 'msedge', args: ['--use-angle=d3d11', '--ignore-gpu-blocklist'] });
try {
  const page = await (await browser.newContext({ viewport: { width: 844, height: 390 }, hasTouch: true, isMobile: true, deviceScaleFactor: 1 })).newPage();
  const bad = [];
  page.on('pageerror', (e) => bad.push(e.message));
  page.on('requestfailed', (r) => bad.push(`${r.url()}: ${r.failure()?.errorText}`));
  page.setDefaultTimeout(40_000);
  await page.goto(`http://127.0.0.1:${port}/`);
  await page.locator('#nick').fill('Телефон');
  await page.locator('button', { hasText: 'Играть на этом сервере' }).tap();
  await page.waitForFunction(() => document.getElementById('menu').hidden);
  await page.waitForTimeout(1500);
  await page.screenshot({ path: path.join(out, 'phone-1.png') });
  const spot = () => page.evaluate(() => document.getElementById('info')?.textContent ?? document.body.innerText.slice(0, 80));
  const was = await spot();
  const cdp = await page.context().newCDPSession(page), touch = (type, points) => cdp.send('Input.dispatchTouchEvent', { type, touchPoints: points });
  // Джойстик: палец вперёд полторы секунды
  const [x, y] = [140, 260]; // появляется под пальцем
  await touch('touchStart', [{ x, y }]);
  await touch('touchMove', [{ x, y: y - 45 }]);
  await page.waitForTimeout(1500);
  await touch('touchEnd', []);
  console.log(`было: ${was}\nстало: ${await spot()}`);
  await page.screenshot({ path: path.join(out, 'phone-2.png') });
  console.log(bad.length ? `ошибки страницы: ${bad.join('; ')}` : 'ошибок страницы нет');
  await page.waitForTimeout(4000);
} finally { await browser.close(); }
