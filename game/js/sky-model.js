// Небо и свет по времени суток — чистые функции без three.js и DOM (их проверяют тесты в Node).
//
// Всё зависит от высоты солнца h = sin(2π·phase) (phase: 0 — восход, 0.25 — полдень, 0.5 — закат,
// 0.75 — полночь). Направление солнца различает утреннюю и вечернюю палитры. Между
// опорными точками палитры — плавная кривая (smoothstep), значит и цвет, и его скорость непрерывны.
//
// Цвет неба в направлении (skyColorAt) — одна функция и для неба, и для тумана, и для отражений в воде:
// туман на горизонте ровно того же цвета, что небо за ним, шва нет. Шейдеры повторяют эту функцию
// строка в строку (SKY_GLSL ниже); цвета — в sRGB (как на экране), в линейные шейдер переводит сам.

const clamp01 = (v) => Math.min(1, Math.max(0, v));
export const smooth = (a, b, v) => {
  const t = clamp01((v - a) / (b - a));
  return t * t * (3 - 2 * t);
};
const hex = (n) => [((n >> 16) & 255) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255];
const mix3 = (a, b, t) => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];

// Опорные точки палитры по высоте солнца (sRGB). zenith/horizon — небо, glow — зарево вокруг солнца,
// light — освещение мира (множитель цвета блоков и игроков), sun — цвет диска.
const KEYS = [
  { h: -1.0, zenith: hex(0x040816), horizon: hex(0x0c1428), glow: hex(0x000000), light: [0.2, 0.22, 0.32], sun: hex(0xff8040) },
  { h: -0.4, zenith: hex(0x060c20), horizon: hex(0x111a33), glow: hex(0x000000), light: [0.2, 0.22, 0.32], sun: hex(0xff8040) },
  { h: -0.16, zenith: hex(0x1a2448), horizon: hex(0x4a4064), glow: hex(0x5a2c38), light: [0.36, 0.34, 0.44], sun: hex(0xff8040) },
  { h: 0.03, zenith: hex(0x3c5c96), horizon: hex(0xeea47a), glow: hex(0xff8a4c), light: [0.84, 0.68, 0.56], sun: hex(0xffb070) },
  { h: 0.22, zenith: hex(0x5689cf), horizon: hex(0xf2cfae), glow: hex(0xd88a50), light: [0.96, 0.9, 0.8], sun: hex(0xffe2a8) },
  { h: 0.48, zenith: hex(0x4d8be0), horizon: hex(0xa9d3ef), glow: hex(0x6a5a40), light: [1, 1, 0.97], sun: hex(0xfff4d6) },
  { h: 1.0, zenith: hex(0x3f7fdc), horizon: hex(0x9ccdf0), glow: hex(0x504838), light: [1, 1, 1], sun: hex(0xfff8e8) },
];
const GRAY_OVERCAST = hex(0x9aa3ad);

// Палитра при высоте солнца h (−1…1): плавно между опорными точками
export function palette(h) {
  h = Math.min(1, Math.max(-1, h));
  let i = 0;
  while (i < KEYS.length - 2 && h > KEYS[i + 1].h) i++;
  const a = KEYS[i], b = KEYS[i + 1];
  const t = smooth(a.h, b.h, h);
  const out = {};
  for (const k of ['zenith', 'horizon', 'glow', 'light', 'sun']) out[k] = mix3(a[k], b[k], t);
  return out;
}

// Направление на солнце при фазе суток (то же, что раньше в sky.js): восход на +X, закат на −X
export function sunDirection(phase) {
  const a = phase * Math.PI * 2;
  const x = Math.cos(a), y = Math.sin(a), z = 0.25;
  const l = Math.hypot(x, y, z);
  return [x / l, y / l, z / l];
}

// Полное состояние неба: phase — доля суток, cover — облачность 0…1 (пасмурно — небо серее, свет тусклее)
export function skyState(phase, cover = 0.3) {
  const sun = sunDirection(phase);
  const h = Math.sin(phase * Math.PI * 2);
  const p = palette(h);
  const over = smooth(0.45, 1, cover); // насколько пасмурно
  const day = smooth(-0.15, 0.3, h);
  const gray = GRAY_OVERCAST.map((c) => c * (0.25 + 0.75 * day));
  const dusk = smooth(-0.8,0.8,-sun[0]);
  const twilight = smooth(-0.24,0,h) * smooth(0.38,0.04,h);
  const zenith = mix3(mix3(p.zenith,mix3(hex(0x495fa9),hex(0x302e77),dusk),twilight), gray, over * 0.55);
  const horizon = mix3(mix3(p.horizon,mix3(hex(0xffbc90),hex(0xff784c),dusk),twilight), gray, over * 0.45);
  const glow = p.glow.map((c) => c * (1 - over * 0.7));
  const light = p.light.map((c) => c * (1 - over * 0.15));
  return {
    phase, h, sun, moon: [-sun[0], -sun[1], -sun[2]], level: skyLevel(h),
    zenith, horizon, glow, light, sunColor: p.sun,
    sunVisible: smooth(-0.12, 0.02, h) * (1 - over * 0.6),    // диск за облаками тусклее
    moonVisible: smooth(0.12, -0.02, h) * (1 - over * 0.6),
    stars: (1 - smooth(-0.25, 0.02, h)) * (1 - over * 0.8),   // звёзды гаснут на рассвете
    warm: smooth(0.45, 0.02, Math.abs(h)) * smooth(-0.2, 0, h) * (1 - over * 0.5), // закат и рассвет — теплее
    cool: 1 - smooth(-0.3, 0.05, h),                                              // ночь — холоднее
  };
}

// Цвет неба (sRGB) в направлении d (единичный вектор). Ниже горизонта — как на горизонте:
// так туман на далёкой земле совпадает с небом над ней. Повторена в SKY_GLSL.
export function skyColorAt(s, d) {
  const e = Math.max(d[1], 0);
  const up = 1 - (1 - e * smooth(0,0.055,e)) ** 3;
  const band = smooth(0.38,0.06,Math.abs(s.sun[1])) * 4 * up * (1-up);
  const c = mix3(s.horizon, s.zenith, up);
  c[1] *= 1 - 0.27 * band;
  const toSun = Math.max(d[0] * s.sun[0] + d[1] * s.sun[1] + d[2] * s.sun[2], 0);
  const haze = (1 - e) ** 2;
  const g = (toSun ** 18 * 0.55 + toSun * toSun * 0.14) * haze;
  return [Math.min(1, c[0] + s.glow[0] * g), Math.min(1, c[1] + s.glow[1] * g), Math.min(1, c[2] + s.glow[2] * g)];
}

// Цвет тумана для точки в направлении d от камеры — по определению тот же цвет неба
export const fogColorAt = (s, d) => skyColorAt(s, d);

// Цвет облаков (sRGB): освещены тем же светом, что и мир, на закате подкрашены заревом, пасмурно — темнее
export function cloudColor(phase, cover) {
  const h = Math.sin(phase * Math.PI * 2);
  const p = palette(h);
  const warm = smooth(0.35, 0, Math.abs(h)) * smooth(-0.35, -0.05, h);
  const dark = 1 - 0.35 * smooth(0.6, 1, cover);
  const base = p.light.map((c) => Math.min(1, 0.04 + c));
  const tint = [1.0, 0.72, 0.6];
  return base.map((c, k) => (c * (1 - warm * 0.55) + tint[k] * warm * 0.55 * Math.max(0.6, p.light[k])) * dark);
}

// --- Уровни света ---
// Небесный свет клетки 0…14 считает сборка чанка (mesh-core). Небо днём даёт 14, ночью 3 (плавно по высоте
// солнца) — все уровни сдвигаются на столько же вниз. Меньше 1 не бывает: 1 — почти кромешная тьма (пещера).
export const LIGHT_MAX = 14, NIGHT_LEVEL = 3, MIN_LEVEL = 1;
export const skyLevel = (h) => NIGHT_LEVEL + (LIGHT_MAX - NIGHT_LEVEL) * smooth(-0.15, 0.3, h);
export const effectiveLevel = (level, sky) => Math.max(MIN_LEVEL, level - (LIGHT_MAX - sky));
// Яркость (множитель цвета) уровня: 14 → 1, 3 → ≈0.21, 1 → ≈0.08
export const levelBrightness = (e) => 0.03 + 0.97 * Math.pow(Math.min(LIGHT_MAX, e) / LIGHT_MAX, 1.1);
// Под землёй неба почти не видно: от уровня OPEN_LEVEL вниз темнеет ещё, к DEEP_LEVEL — до доли DEEP. Уровень — дневной,
// поэтому ночь на поверхности не меняется
export const OPEN_LEVEL = 9, DEEP_LEVEL = 2, DEEP = 0.45;
export const depthShade = (level) => DEEP + (1 - DEEP) * clamp01((level - DEEP_LEVEL) / (OPEN_LEVEL - DEEP_LEVEL));
export const lightBrightness = (level, sky) => levelBrightness(effectiveLevel(level, sky)) * depthShade(level);
// Свет блоков (костёр): яркость уровня 0…14 — от времени суток не зависит (ночью не гаснет), 0 → 0.
// В шейдере итог — покомпонентный max(свет неба, свет блоков · тёплый цвет): днём костёр почти не виден
export const BLOCK_GAMMA = 1.6;
export const blockBrightness = (l) => (l > 0 ? Math.pow(Math.min(LIGHT_MAX, l) / LIGHT_MAX, BLOCK_GAMMA) : 0);
// Светящиеся предметы в руках: сколько ближайших игроков освещают мир и на сколько уровней слабеет свет за блок
export const HELD_LIGHTS = 4, HELD_DROP = 2;
export const BLOCK_GLSL = /* glsl */ `
uniform vec3 kBlockColor;
uniform float kFlicker;
uniform vec4 kHeld[${HELD_LIGHTS}];
uniform vec3 kHeldColor[${HELD_LIGHTS}];
float kubBlockBright(float l) { return l > 0.0 ? pow(min(l, ${LIGHT_MAX.toFixed(1)}) / ${LIGHT_MAX.toFixed(1)}, ${BLOCK_GAMMA.toFixed(2)}) : 0.0; }
// Свет блоков в точке: уровень вершины или светящийся предмет в чьей-то руке — что ярче
vec3 kubBlockLight(float level, vec3 at) {
  vec3 c = kBlockColor * kubBlockBright(level);
  for (int i = 0; i < ${HELD_LIGHTS}; i++)
    c = max(c, kHeldColor[i] * kubBlockBright(kHeld[i].w - ${HELD_DROP.toFixed(1)} * distance(at, kHeld[i].xyz)));
  return c * kFlicker;
}
`;
// Мерцание костров: общее на все (не по вершинам), 0.92…1.0 — три синуса разной частоты
export function campfireFlicker(t) {
  const s = 0.5 * Math.sin(t * 7.3) + 0.3 * Math.sin(t * 13.1 + 1.7) + 0.2 * Math.sin(t * 3.1 + 0.4); // −1…1
  return 0.96 + 0.04 * s;
}

// Оттенок света (без яркости): яркость теперь даёт уровень, цвет — время суток
export function lightTint(s) {
  const m = Math.max(...s.light, 1e-6);
  return s.light.map((c) => c / m);
}

// --- Качество графики ---

export const GRAPHICS_LEVELS = ['low', 'medium', 'high'];
export const GRAPHICS_MODES = ['auto', ...GRAPHICS_LEVELS];

// Что включено на уровне (touch — телефон: bloom только на ПК)
export function graphicsFeatures(level, touch) {
  const l = GRAPHICS_LEVELS.includes(level) ? level : 'low';
  return {
    level: l,
    sway: l !== 'low',          // покачивание листвы
    post: l !== 'low',          // финальная обработка: тональная компрессия, цветокоррекция, виньетка
    bloom: l === 'high' && !touch,
  };
}

// С какого уровня «Авто» начинает: ПК — высокое, телефон — среднее
export const autoStart = (touch) => (touch ? 'medium' : 'high');

// Решение «Авто» по замеру: fps — средняя частота кадров за окно замера, target — к чему стремимся
// (лимит FPS из настроек, но не больше 60). Только понижает: ПК — не ниже средней, телефон — не ниже
// низкой; если и на низкой телефон не держит 30 кадров — дальность прорисовки на 1 меньше (до 3).
// Возвращает { level, radius } — что поставить (radius — дальность или null, если не трогать).
export function autoDecide({ touch, level, fps, target, radius }) {
  const goal = Math.min(target || 60, 60);
  const ok = fps >= goal * 0.9;
  const i = GRAPHICS_LEVELS.indexOf(level);
  const floor = touch ? 0 : 1;
  if (!touch) return { level: ok || i <= floor ? level : GRAPHICS_LEVELS[i - 1], radius: null };
  if (fps >= Math.min(goal * 0.9, 40) || (level === 'medium' && fps >= 36)) return { level, radius: null };
  if (i > floor) return { level: GRAPHICS_LEVELS[i - 1], radius: null };
  return { level, radius: fps < 30 && radius > 3 ? radius - 1 : null };
}

// GLSL: та же функция цвета неба и общий туман (sRGB → линейный — kubLinear)
export const SKY_GLSL = /* glsl */ `
uniform vec3 kZenith, kHorizon, kGlow, kSunDir;
vec3 kubSky(vec3 d) {
  float e = max(d.y, 0.0);
  float up = 1.0 - pow(1.0 - e * smoothstep(0.0,0.055,e), 3.0);
  vec3 c = mix(kHorizon, kZenith, up);
  c.g *= 1.0 - 0.27 * (1.0-smoothstep(0.06,0.38,abs(kSunDir.y))) * 4.0 * up * (1.0-up);
  float toSun = max(dot(d, kSunDir), 0.0);
  float haze = (1.0 - e) * (1.0 - e);
  float g = (pow(toSun, 18.0) * 0.55 + toSun * toSun * 0.14) * haze;
  return min(c + kGlow * g, vec3(1.0));
}
uniform float kSkyLevel;
float kubBright(float l) {
  float e = max(1.0, l - (14.0 - kSkyLevel));
  return (0.03 + 0.97 * pow(min(e, 14.0) / 14.0, 1.1)) * mix(${DEEP.toFixed(2)}, 1.0, clamp((l - ${DEEP_LEVEL.toFixed(1)}) / ${(OPEN_LEVEL - DEEP_LEVEL).toFixed(1)}, 0.0, 1.0));
}
vec3 kubLinear(vec3 c) {
  return mix(c * 0.0773993808, pow(c * 0.9478672986 + 0.0521327014, vec3(2.4)), vec3(greaterThan(c, vec3(0.04045))));
}
`;
