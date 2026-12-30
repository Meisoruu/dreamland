// Звучание прежней игры отсчётами: её SoundSystem играет в OfflineAudioContext, случайные числа — всегда 0,5.
//   GAME_TOOLS=<папка с playwright и electron> node golden/audio.mjs reference <пустая папка данных>
// Пишет golden/audio.json.gz: случай → левый и правый каналы, 16 бит. Сверка — crates/audio/src/mixer.rs.
import { createRequire } from 'node:module';
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { fileURLToPath } from 'node:url';
const [, , rootArg, data] = process.argv, root = path.resolve(rootArg);
const tools = createRequire(path.resolve(process.env.GAME_TOOLS ?? root, 'package.json'));
const { _electron } = tools('playwright');
fs.mkdirSync(data, { recursive: true });
const app = await _electron.launch({
  executablePath: tools('electron'),
  args: [path.join(path.dirname(fileURLToPath(import.meta.url)), 'port/quiet.cjs'), '--mute-audio'],
  env: { ...process.env, DREAMLAND_OLD: root, KUBOMIR_DATA_DIR: path.resolve(data), KUBOMIR_NICK: 'Проверка', KUBOMIR_BIND: '127.0.0.1' },
});
// Что играть: [имя, частота, секунд, начальная громкость, действия [когда, что, …]]. Время действий кратно 128 отсчётам
const cases = [
  ['step', 48000, 0.35, 0.7, [[0, 'play', 'step:stone', 0.7, 0]]],
  ['side', 48000, 0.35, 1, [[0, 'play', 'hit:wood', 0.8, -0.4]]],
  ['cave', 48000, 1, 1, [[0, 'cave', 0.8, 0.5], [0, 'play', 'break:stone', 1, 0.3], [0, 'play', 'moo', 1, 0]]],
  ['spin', 48000, 0.75, 1, [[0, 'spin', 1], [0.6, 'stop']]],
  ['ring', 48000, 2.1, 0.7, [[0, 'ring', 2], [0, 'play', 'thunder', 1, 0]]],
  ['hushed ring', 48000, 1, 0.7, [[0, 'ring', 2], [0, 'play', 'thunder', 1, 0], [0.8, 'stop']]],
  ['volume', 48000, 0.7, 1, [[0, 'play', 'thunder', 1, 0], [0.2, 'volume', 0.3]]],
  ['rate', 44100, 0.7, 1, [[0, 'play', 'splash', 1, 0.7]]],
  ['music', 48000, 1.5, 0.8, [[0, 'music']]],
];
try {
  const page = await app.firstWindow();
  await page.locator('[data-action="single"]').waitFor();
  const out = {};
  for (const [name, rate, seconds, volume, deeds] of cases) {
    const pcm = await page.evaluate(async ({ rate, seconds, volume, deeds }) => {
      const { SoundSystem } = await import(new URL('js/sounds.js', location.href).href);
      const { volumeToGain } = await import(new URL('js/sound-logic.js', location.href).href);
      const load = async (file) => (await fetch(new URL(file, location.href))).arrayBuffer();
      const random = Math.random;
      const ctx = new OfflineAudioContext(2, Math.round(rate * seconds), rate);
      const s = new SoundSystem(volume);
      Object.defineProperty(s, 'running', { value: true });
      s.ctx = ctx;
      s.bank = await ctx.decodeAudioData(await load('audio/effects.wav'));
      s.master = ctx.createGain();
      s.master.gain.value = volumeToGain(volume);
      s.master.connect(ctx.destination);
      const song = await ctx.decodeAudioData(await load('music/start.mp3'));
      let stop;
      const act = ([, what, ...a]) => {
        if (what === 'play') s.play(...a);
        if (what === 'cave') [s.cave, s.room] = a;
        if (what === 'spin') stop = s.playSwordSpin(...a);
        if (what === 'ring') stop = s.ring(...a);
        if (what === 'stop') stop();
        if (what === 'volume') s.setVolume(...a);
        if (what === 'music') { const src = ctx.createBufferSource(); src.buffer = song; src.connect(s.master); src.start(); }
      };
      Math.random = () => 0.5;
      for (const d of deeds) if (!d[0]) act(d); else ctx.suspend(d[0]).then(() => { act(d); ctx.resume(); });
      const done = await ctx.startRendering();
      Math.random = random;
      const sides = [0, 1].map((c) => {
        const raw = done.getChannelData(c), bytes = new Uint8Array(raw.length * 2), view = new DataView(bytes.buffer);
        raw.forEach((v, i) => view.setInt16(i * 2, Math.round(Math.max(-1, Math.min(1, v)) * 32767), true));
        let text = '';
        for (let i = 0; i < bytes.length; i += 32768) text += String.fromCharCode(...bytes.subarray(i, i + 32768));
        return btoa(text);
      });
      return sides;
    }, { rate, seconds, volume, deeds });
    out[name] = { rate, volume, deeds, sides: pcm };
    const peak = (b) => { const w = Buffer.from(b, 'base64'); let m = 0; for (let i = 0; i < w.length; i += 2) m = Math.max(m, Math.abs(w.readInt16LE(i))); return m; };
    console.log(name, pcm.map(peak).join(' '));
  }
  fs.writeFileSync('golden/audio.json.gz', zlib.gzipSync(JSON.stringify(out), { level: 9 }));
} finally {
  await app.close();
}
