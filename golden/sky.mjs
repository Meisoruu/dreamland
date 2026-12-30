// Небо прежней игры по 600 точкам суток → sky.json. Запуск — как у остальных скриптов в этой папке.
import { writeFileSync } from 'node:fs';
import { skyState, skyColorAt, lightTint, lightBrightness, campfireFlicker } from '../reference/game/js/sky-model.js';

const round = (v) => +v.toFixed(9);
const COVERS = [0, 0.3, 0.7, 1], DIRS = [[0, 1, 0], [0.6, 0.02, 0.8], [0.8, 0.1, 0.5916079783], [-0.96, 0, 0.28], [0, -1, 0]];
const rows = Array.from({ length: 600 }, (_, i) => {
  const phase = i / 600, cover = COVERS[i % 4], s = skyState(phase, cover), level = (i * 7) % 15;
  return [
    phase, cover, s.h, ...s.sun, s.level, ...s.zenith, ...s.horizon, ...s.glow, ...s.light, ...s.sunColor,
    s.sunVisible, s.moonVisible, s.stars, s.warm, s.cool, ...lightTint(s), level, lightBrightness(level, s.level), campfireFlicker(i * 0.37),
    ...DIRS.flatMap((d) => skyColorAt(s, d)),
  ].map(round);
});
writeFileSync(new URL('sky.json', import.meta.url), JSON.stringify({ dirs: DIRS, rows }).replaceAll('],[', '],\n['));
