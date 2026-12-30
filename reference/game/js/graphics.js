// Графика (этап 11): шейдерное небо, туман цвета неба, вода, покачивание листвы, финальная обработка кадра.
// Только ядро three.js: onBeforeCompile у обычных материалов, ShaderMaterial, WebGLRenderTarget и свой
// полноэкранный проход (без three/examples — в exe попадает только three.module.js).
//
// Уровни: низкая — небо, туман, вода, AO (он в меше); средняя — плюс покачивание листвы и финальная
// обработка (тональная компрессия filmic, цветокоррекция по времени суток, виньетка); высокая — плюс мягкое
// свечение (bloom), только на ПК. Солнечные тени на средней и высокой. «Авто» начинает с высокой (ПК) или средней (телефон) и по замеру FPS
// опускается (sky-model.js: autoDecide). Шейдеры на всех уровнях одни и те же (уровень — это значения
// uniform-ов и включённые проходы), поэтому смена уровня не пересобирает программы.
//
// Надёжность: шейдер не собрался или нет WebGL2 — «классический» вид (обычные материалы, прежнее небо,
// туман three.js), строка в общий лог, игра работает. Потерю контекста WebGL three.js переживает сам
// (после восстановления заново загружает текстуры и буферы); здесь — только не рисовать в это время.

import * as THREE from 'three';
import { SKY_GLSL, BLOCK_GLSL, HELD_LIGHTS, skyState, graphicsFeatures, autoStart, autoDecide, lightTint, lightBrightness, campfireFlicker } from './sky-model.js';
import { SEA_LEVEL, BLOCK_LIGHT_COLOR } from './config.js';

const LEVEL_RU = { low: 'низкая', medium: 'средняя', high: 'высокая' };
const UNDERWATER = new THREE.Color(0x1d4f8c);
const AUTO_WARMUP = 4;   // с после входа в мир — не мерить, пока догружаются чанки
const AUTO_WINDOW = 5;   // секунд в окне замера
const AUTO_RECHECK = 12; // потом — длинное окно: держим ли уровень

// --- GLSL: общий туман (цвет неба в направлении взгляда + слабый туман в низинах) ---
const FOG_PARS = /* glsl */ `
uniform float kCaveTime;
uniform float kClipWater;
varying vec3 vKubWorld;
uniform float kFogNear, kFogFar, kUnder, kLowFog, kLowY;
uniform vec3 kUnderColor;
uniform float kHaze;
// Воздушная перспектива до границы тумана. Цвет меняется вместе с небом и погодой.
vec3 kubAerial(vec3 color, float dist) {
  float path = max(0.0, dist - 12.0);
  float scatter = 1.0 - exp(-path * path * 0.00034);
  vec3 air = kubLinear(mix(kHorizon, kZenith, 0.42) * vec3(0.85, 0.96, 1.0));
  return mix(color, air, scatter * kHaze);
}
vec3 kubFogColor(vec3 dir) { return mix(kubLinear(kubSky(dir)), kUnderColor, kUnder); }
float kubFogAmount(vec3 world, float dist) {
  float f = smoothstep(kFogNear, kFogFar, dist);
  float low = kLowFog * (1.0 - smoothstep(kLowY - 4.0, kLowY + 6.0, world.y)) * (1.0 - exp(-dist * 0.015));
  return max(f, low * (1.0 - kUnder));
}
`;

// Покачивание: смещение зависит только от мировых координат вершины и общей фазы — у соседних блоков
// листвы общие вершины двигаются одинаково (швы не расходятся); вес у ствола и земли — 0 (mesh-core).
const SWAY_PARS = /* glsl */ `
attribute vec2 aux;
uniform float kSwayT;
uniform vec2 kWind;
vec3 kubSway(vec3 w) {
  float ph = kSwayT + dot(w.xz, vec2(0.37, 0.29)) + w.y * 0.21;
  float s = sin(ph) * 0.7 + sin(ph * 2.3 + 1.7) * 0.3;
  return vec3(kWind.x * s, 0.25 * length(kWind) * sin(ph * 1.7 + 0.5), kWind.y * s);
}
`;

// Патч обычного MeshBasicMaterial: туман неба (вместо тумана three.js), у листвы — покачивание
import { TILE } from './blocks.js';
import { ATLAS_COLS,ATLAS_ROWS,TILE_PX } from './atlas.js';
const SUN_SHADOW = /* glsl */ `
uniform sampler2D kSunDepth;
uniform mat4 kSunMatrix;
uniform float kShade, kTexel, kSunVis;
float kubShadow(vec3 normal, float facing) {
  if (kShade <= 0.0) return 0.0;
  vec3 p = (kSunMatrix * vec4(vKubWorld + normal * (kTexel * 48.0), 1.0)).xyz;
  float fade = 1.0 - smoothstep(0.76, 0.99, max(abs(p.x), abs(p.y)));
  if (fade <= 0.0 || abs(p.z) >= 1.0) return 0.0;
  p = p * 0.5 + 0.5;
  float blocked = 0.0;
  for(int x=-1;x<=1;x++) for(int y=-1;y<=1;y++){
    float z = textureLod(kSunDepth, p.xy + vec2(float(x),float(y))*kTexel, 0.0).r;
    blocked += step(z + 0.00014, p.z);
  }
  return kShade * fade * mix(0.65, blocked / 9.0, smoothstep(0.0,0.16,facing));
}

// Раздельный тон прямого солнца и рассеянного света неба в линейном RGB.
vec3 kubDayTone(vec3 rgb, float sky, float facing, float shadow) {
  float sun = kSunVis * smoothstep(0.01, 0.23, kSunDir.y);
  float openSky = smoothstep(8.0, 14.0, sky);
  float direct = smoothstep(-0.08, 0.42, facing) * openSky * (1.0 - shadow);
  float lowSun = 1.0 - smoothstep(0.18, 0.85, kSunDir.y);
  float luma = dot(rgb, vec3(0.2126, 0.7152, 0.0722));
  vec3 warm = rgb * vec3(0.19, 0.035, -0.14) + luma * vec3(0.065, 0.012, 0.0);
  vec3 cool = rgb * vec3(-0.12, -0.025, 0.16) + luma * vec3(0.0, 0.025, 0.13);
  return rgb + mix(cool, warm * (1.0 + lowSun * 0.65), direct)
    * sun * smoothstep(3.0, 9.0, sky) * (1.0 - kUnder);
}
`;
const CAUSTICS = /* glsl */ `
varying float vWetDepth;
// Преломлённые лучи проецируют движущуюся сетку на дно и боковые грани.
float kubCaustics(float shadow, float light) {
  vec3 normal = normalize(cross(dFdx(vKubWorld), dFdy(vKubWorld)));
  float sun = kSunVis * smoothstep(0.01, 0.38, kSunDir.y) * (1.0-shadow);
  float strength = sun * smoothstep(1.5, 9.0, light) * smoothstep(0.0, 0.12, vWetDepth)
    * (1.0-smoothstep(3.0, 11.0, vWetDepth)) * (1.0-smoothstep(12.0, 30.0, distance(cameraPosition,vKubWorld)));
  if (strength < 0.005) return 0.0;
  float t = kCaveTime;
  vec2 ray = kSunDir.xz / sqrt(0.78 + kSunDir.y*kSunDir.y);
  // Рассеянный свет на стенках даже при отвесном солнце.
  if (normal.y < 0.5) {
    ray += normal.xz * max(0.0, 0.56 - dot(ray,normal.xz));
    strength *= 0.66;
  }
  // Один отсчёт в центре текселя. Ось, перпендикулярную грани, не округляем.
  const float grid = ${TILE_PX}.0;
  vec3 center = (floor(vKubWorld * grid) + 0.5) / grid;
  vec3 pixel = mix(center, vKubWorld, step(vec3(0.5), abs(normal)));
  float depth = vWetDepth + vKubWorld.y - pixel.y;
  vec2 p = (pixel.xz + depth * ray) * 1.32;
  p += 0.16*sin(p.yx*2.7+t*1.45) + 0.07*sin(p*5.2-p.yx*1.7-t*1.9);
  vec2 cell = floor(p), local = fract(p);
  float first = 9.0, second = 9.0;
  for(int j=-1;j<=1;j++) for(int i=-1;i<=1;i++){
    vec2 offset = vec2(float(i),float(j));
    vec2 id = cell + offset;
    vec2 phase = vec2(dot(id,vec2(23.71,47.37)), dot(id,vec2(55.13,32.83)));
    vec2 d = offset + 0.5 + 0.36*sin(phase + t*vec2(0.95,1.18)) - local;
    float r = dot(d,d);
    second = min(second,max(first,r));
    first = min(first,r);
  }
  float line = sqrt(second)-sqrt(first);
  float band = 1.0 - smoothstep(0.015, 0.17, line);
  return strength * floor(band * 4.0 + 0.5) * 0.25;
}
`;
function patchShader(shader, uniforms, sway, levels) {
  Object.assign(shader.uniforms, uniforms);
  shader.vertexShader = shader.vertexShader
    .replace('#include <common>', `#include <common>\nvarying vec3 vKubWorld;\n${sway ? SWAY_PARS : ''}${levels ? 'attribute float light;\nattribute float blight;\nvarying float vKubLight;\nvarying float vKubBlock;\n' : ''}`)
    .replace('#include <begin_vertex>', sway
      ? '#include <begin_vertex>\n{ vec3 kw = (modelMatrix * vec4(transformed, 1.0)).xyz; transformed += kubSway(kw) * aux.x * (1.0-smoothstep(22.0,39.0,distance(kw,cameraPosition))); if(aux.y>0.0){ float p=kSwayT*6.5+kw.x+kw.z; transformed+=aux.y*vec3(.15*sin(p),.28*cos(p*1.71),.09*cos(p)); } }'
      : '#include <begin_vertex>')
    .replace('#include <fog_vertex>', `#include <fog_vertex>
#ifdef USE_INSTANCING
vKubWorld = (modelMatrix * instanceMatrix * vec4(transformed, 1.0)).xyz;
#else
vKubWorld = (modelMatrix * vec4(transformed, 1.0)).xyz;
#endif${levels ? '\nvKubLight = light * 14.0;\nvKubBlock = blight * 14.0;' : ''}`);
  if (levels && !sway) {
    shader.vertexShader = 'attribute float submerged; varying float vWetDepth;\n' + shader.vertexShader
      .replace('#include <begin_vertex>', '#include <begin_vertex>\nvWetDepth = submerged / 16.0 - 1.0;');
  }
  shader.fragmentShader = shader.fragmentShader
    .replace('#include <common>', `#include <common>\n${SKY_GLSL}\n${BLOCK_GLSL}\n${FOG_PARS}${levels ? SUN_SHADOW + '\nvarying float vKubLight;\nvarying float vKubBlock;' : ''}
      ${levels && !sway ? CAUSTICS : ''}`)
    // Уровень света клетки (блоки): яркость по уровню с учётом неба — ночью 3, днём 14. Свет блоков (костёр):
    // тёплый, без дневного множителя (diffuse = kLight) и без ночного гашения; итог — max, не сумма
    .replace('#include <color_fragment>', levels ? `#include <color_fragment>
{
  vec3 kubBase = diffuseColor.rgb / max(diffuse, vec3(1e-3));
  vec3 daylight = diffuseColor.rgb * kubBright(vKubLight);
  vec3 normalWorld = normalize(cross(dFdx(vKubWorld), dFdy(vKubWorld)));
  float facing = dot(normalWorld, kSunDir);
  float shadow = kubShadow(normalWorld, facing);
  daylight *= 1.0 - vec3(0.55,0.48,0.36) * shadow * smoothstep(5.0,13.0,vKubLight);
  daylight = kubDayTone(daylight, vKubLight, facing, shadow);
  ${sway ? '' : `daylight *= mix(vec3(1.0),vec3(0.48,0.87,1.0), kUnder * smoothstep(0.0,4.0,vWetDepth));
  daylight *= 1.0 + vec3(0.85,1.25,1.45)*kubCaustics(shadow,vKubLight);`}
  diffuseColor.rgb = max(daylight, kubBase * kubBlockLight(vKubBlock, vKubWorld));
  #ifdef USE_MAP
  vec2 pix = vec2(vMapUv.x,1.0-vMapUv.y)*vec2(${ATLAS_COLS}.0,${ATLAS_ROWS}.0);
  float tile=floor(pix.y)*${ATLAS_COLS}.0+floor(pix.x);
  if(tile==${TILE.flame}.0 || tile==${TILE.ember}.0){
    float power = tile==${TILE.flame}.0 ? 4.2 : 2.15;
    diffuseColor.rgb=max(diffuseColor.rgb,kubBase*vec3(power,1.65,0.72)*kFlicker);
  } else if(tile>=${TILE.lava}.0 && tile<=${TILE.lava_thin}.0){
    vec2 p=floor(fract(pix)*16.0);
    float heat=sin(p.x*.73+cos(p.y*.6+floor(kCaveTime*5.)*.2)*2.);
    diffuseColor.rgb=max(diffuseColor.rgb,kubBase*vec3(1.92+.38*heat,1.17+.45*heat,.62));
  }
  #endif
}` : '#include <color_fragment>')
    .replace('#include <colorspace_fragment>', `
      if (vKubWorld.y < kClipWater) discard;
      gl_FragColor.rgb = ${levels ? 'mix(gl_FragColor.rgb, kubAerial(gl_FragColor.rgb, length(vKubWorld - cameraPosition)), clamp(vKubLight / 7.0, 0.0, 1.0))' : 'kubAerial(gl_FragColor.rgb, length(vKubWorld - cameraPosition))'}; // под землёй дымки нет
      #include <colorspace_fragment>`)
    // three.js накладывает туман после перевода в цвет экрана — переводим и цвет тумана
    .replace('#include <fog_fragment>', `{
      vec3 fd = vKubWorld - cameraPosition;
      float dist = length(fd);
      vec3 fc = linearToOutputTexel(vec4(kubFogColor(fd / max(dist, 1e-4)), 1.0)).rgb;
      gl_FragColor.rgb = mix(gl_FragColor.rgb, fc, kubFogAmount(vKubWorld, dist));
    }`);
}

// --- Небо: градиент, солнце и луна (квадратные, в стиле мира) с ореолом ---
const SKY_VERT = /* glsl */ `
varying vec3 vDir;
void main() {
  vDir = position;
  gl_Position = projectionMatrix * viewMatrix * modelMatrix * vec4(position, 1.0);
}`;
const SKY_FRAG = /* glsl */ `
${SKY_GLSL}
uniform vec3 kSunColor;
uniform float kSunVis, kMoonVis;
uniform float kWisps, kTime;
varying vec3 vDir;
float skyNoise(vec2 p) {
  vec2 i = floor(p), f = fract(p);
  f = f*f*(3.0-2.0*f);
  vec4 h = fract(sin(dot(i,vec2(13.53,73.81))+vec4(0.,13.53,73.81,87.34))*4375.54);
  return mix(mix(h.x,h.y,f.x),mix(h.z,h.w,f.x),f.y);
}
// Квадратный диск вокруг направления c (size — полуразмер в тангенсах), мягкий край по производной
float kubDisc(vec3 d, vec3 c, float size, out vec2 q, out float halo) {
  float cd = dot(d, c);
  q = vec2(0.0);
  halo = 0.0;
  if (cd <= 0.05) return 0.0;
  vec3 t1 = normalize(cross(vec3(0.0, 0.0, 1.0), c));
  vec3 t2 = cross(c, t1);
  q = vec2(dot(d, t1), dot(d, t2)) / cd;
  float r = max(abs(q.x), abs(q.y));
  float aa = fwidth(r) + 1e-5;
  halo = exp(-length(q) / size * 0.55) * cd;
  return 1.0 - smoothstep(size - aa, size + aa, r);
}
void main() {
  vec3 d = normalize(vDir);
  vec3 c = kubLinear(kubSky(d));
  float dusk = 1.0-smoothstep(0.03,0.36,abs(kSunDir.y));
  float toward = max(0.0,dot(kSunDir,d));
  c += vec3(0.72,0.24,0.045)*dusk*kSunVis*pow(toward,42.0)*smoothstep(0.0,0.09,d.y);
  if (kWisps > 0.0 && d.y > 0.015) {
    vec2 p = d.xz / (d.y + 0.095) * vec2(1.35,3.6) + vec2(kTime*0.026,0.0);
    float density = skyNoise(p)*0.55 + skyNoise(p*2.25)*0.30 + skyNoise(p*5.1)*0.15;
    float veil = smoothstep(0.46,0.82,density)*smoothstep(0.015,0.14,d.y)*(1.0-smoothstep(0.32,0.85,d.y));
    vec3 tint = mix(vec3(0.92,0.96,1.0),vec3(1.0,0.46,0.24),dusk);
    c = mix(c,tint,veil*0.40*kSunVis);
  }
  float above = smoothstep(-0.02, 0.03, d.y);
  vec2 q; float halo;
  float sun = kubDisc(d, kSunDir, 0.07, q, halo);
  c += kubLinear(kSunColor) * (sun * 3.0 + halo * 0.22) * kSunVis * above;
  float moon = kubDisc(d, -kSunDir, 0.045, q, halo);
  // «Кратеры» луны — пиксели 4×4, как у блоков
  vec2 cell = floor((q / 0.045 * 0.5 + 0.5) * 4.0);
  float crater = step(0.72, fract(sin(dot(cell, vec2(12.9898, 78.233))) * 43758.5453));
  c += vec3(0.78, 0.82, 0.95) * (moon * (1.15 - 0.3 * crater) + halo * 0.05) * kMoonVis * above;
  gl_FragColor = vec4(c, 1.0);
  #include <colorspace_fragment>
}`;

// --- Звёзды: точки с мерцанием (медленным, без резких вспышек) ---
const STAR_VERT = /* glsl */ `
attribute float aSeed;
uniform float kStars, kTime, kPix;
varying float vA;
void main() {
  vec4 w = modelMatrix * vec4(position, 1.0);
  gl_Position = projectionMatrix * viewMatrix * w;
  float tw = 0.8 + 0.2 * sin(kTime * (0.5 + aSeed * 1.2) + aSeed * 40.0);
  vA = kStars * tw * (0.45 + 0.55 * fract(aSeed * 7.31)) * smoothstep(-0.02, 0.12, normalize(w.xyz - cameraPosition).y);
  gl_PointSize = (1.3 + 1.2 * fract(aSeed * 3.7)) * kPix;
}`;
const STAR_FRAG = /* glsl */ `
varying float vA;
void main() {
  vec2 c = gl_PointCoord - 0.5;
  gl_FragColor = vec4(vec3(1.0), vA * (1.0 - smoothstep(0.25, 0.5, length(c))));
  #include <colorspace_fragment>
}`;

// --- Вода: рябь, Френель (у горизонта отражает небо), темнее с глубиной, мягкая кромка у берега ---
const WATER_VERT = /* glsl */ `
uniform float kTime;
attribute vec3 color;
attribute vec2 aux;
attribute float light;
attribute float blight;
varying vec2 vUv;
varying vec2 vAux;
varying float vShade;
varying float vLight;
varying float vBlock;
varying vec3 vKubWorld;
void main() {
  vLight = light * 14.0;
  vBlock = blight * 14.0;
  vUv = uv;
  vAux = aux;
  vShade = color.r;
  vec4 w = modelMatrix * vec4(position, 1.0);
  float wave = sin(dot(w.xz,vec2(1.2,0.55))+kTime*1.55)*0.026
             + sin(dot(w.xz,vec2(-0.7,1.8))-kTime*1.9)*0.014;
  w.y += wave * (1.0-smoothstep(0.04,0.5,aux.y)) * smoothstep(0.0,0.2,fract(w.y));
  vKubWorld = w.xyz;
  gl_Position = projectionMatrix * viewMatrix * w;
}`;
const WATER_FRAG = /* glsl */ `
${SKY_GLSL}
${BLOCK_GLSL}
${FOG_PARS}
uniform sampler2D map;
uniform vec3 kLight, kSunColor;
uniform float kTime, kBack, kSunVis;
uniform sampler2D kMirror;
uniform mat4 kMirrorMatrix;
uniform float kMirrorY;
varying vec2 vUv;
varying vec2 vAux;
varying float vShade;
varying float vLight;
varying float vBlock;
void main() {
  vec4 tex = texture2D(map, vUv);
  vec3 fd = vKubWorld - cameraPosition;
  float dist = length(fd);
  vec3 v = -fd / max(dist, 1e-4);
  vec3 n = normalize(cross(dFdx(vKubWorld), dFdy(vKubWorld)));
  if (dot(n, v) < 0.0) n = -n;
  float deep = smoothstep(0.0, 0.75, vAux.x);
  // Мелко — бирюзовее (без этого синий поверх светлого песка даёт сиреневый), глубоко — темнее и синее
  vec3 lit = max(kLight * kubBright(vLight), kubBlockLight(vBlock, vKubWorld)); // небо или костёр — что ярче
  vec3 body = mix(vec3(0.026,0.46,0.48), vec3(0.009,0.118,0.255), deep)
              * vShade * lit * (0.92 + tex.b * 0.17);
  float alpha = mix(0.35, 0.94, deep);
  if (kBack < 0.5 && n.y > 0.5) {
    vec2 p = vKubWorld.xz;
    float t = kTime;
    float amp = 0.085 * (1.0 - smoothstep(18.0, 64.0, dist));
    vec2 g = vec2(
      cos(p.x * 1.3 + p.y * 0.4 + t * 1.2) * 0.6 + cos(p.x * 2.7 - p.y * 1.9 - t * 1.9) * 0.3 + cos(p.x * 5.1 + p.y * 3.3 + t * 2.7) * 0.1,
      cos(p.y * 1.5 - p.x * 0.3 + t * 1.0) * 0.6 + cos(p.y * 2.9 + p.x * 1.7 + t * 1.6) * 0.3 + cos(p.y * 4.7 - p.x * 3.9 - t * 2.3) * 0.1);
    g += 0.17 * vec2(sin(dot(p,vec2(9.4,12.3))+t*3.8),cos(dot(p,vec2(14.5,-8.7))-t*3.2));
    n = normalize(n + vec3(g.x * amp, 0.0, g.y * amp));
    float cosv = clamp(dot(n, v), 0.0, 1.0);
    float fres = 0.055 + 0.89 * pow(1.0 - cosv, 2.85);
    vec3 r = reflect(-v, n);
    r.y = abs(r.y);
    vec3 sky = kubLinear(kubSky(r)) * smoothstep(1.0, 12.0, vLight);
    float cover = 0.0;
    if (abs(vKubWorld.y-kMirrorY) < 0.09) {
      vec4 proj = kMirrorMatrix * vec4(vKubWorld.x,kMirrorY,vKubWorld.z,1.0);
      vec2 uv = 0.5 + 0.5 * proj.xy / max(proj.w,0.001);
      uv += n.xz * vec2(0.085,0.24);
      vec4 image = textureLod(kMirror,uv,0.0);
      vec2 edge = min(uv, 1.0-uv);
      cover = image.a * smoothstep(0.0,0.035,min(edge.x,edge.y));
      sky = mix(sky,image.rgb,cover);
    }
    float spec = max(dot(r,kSunDir),0.0);
    float glint = (pow(spec,650.0)*3.6 + pow(spec,55.0)*0.23) * kSunVis
      * (1.0-cover) * smoothstep(6.0,13.0,vLight) * (1.0-smoothstep(30.0,80.0,dist));
    body = mix(body, sky, fres) + kubLinear(kSunColor) * glint;
    alpha = mix(alpha * (1.0-0.42*vAux.y),1.0,fres);
  } else if (kBack > 0.5) {
    body *= 0.85;
    alpha = 0.66;
  }
  gl_FragColor = vec4(mix(kubAerial(body, dist), kubFogColor(-v), kubFogAmount(vKubWorld, dist)), alpha);
  #include <colorspace_fragment>
}`;

// --- Финальная обработка: filmic-кривая, цветокоррекция, виньетка, bloom; полноэкранный треугольник ---
const FULL_VERT = /* glsl */ `
varying vec2 vUv;
void main() {
  vUv = position.xy * 0.5 + 0.5;
  gl_Position = vec4(position.xy, 0.0, 1.0);
}`;
const COMPOSITE_FRAG = /* glsl */ `
uniform sampler2D tScene, tBloom1, tBloom2, tBloom3;
uniform sampler2D tDepth;
uniform mat4 uInvProjection;
uniform mat4 uEyeWorld, kSunMatrix;
uniform sampler2D kSunDepth;
uniform float kShade, kUnder;
uniform vec3 kSunDir;
uniform int uAoSamples;
uniform float uBloom, uExposure, uWarm, uCool, uVignette;
varying vec2 vUv;
// Восстанавливаем координаты в пространстве камеры. Радиус AO задан в блоках.
vec3 viewPoint(vec2 uv) {
  float depth = textureLod(tDepth, uv, 0.0).r;
  vec4 p = uInvProjection * vec4(vec3(uv, depth) * 2.0 - 1.0, 1.0);
  return p.xyz / p.w;
}
float contactAO() {
  if (uAoSamples == 0) return 0.0;
  vec3 p = viewPoint(vUv);
  vec3 normal = normalize(cross(dFdx(p), dFdy(p)));
  if (-p.z > 30.0) return 0.0;
  vec2 size = vec2(textureSize(tDepth, 0));
  float radius = min(84.0, 0.42 * size.y / (-p.z * uInvProjection[1][1]));
  float jitter = fract(52.982 * fract(dot(gl_FragCoord.xy, vec2(0.06711, 0.00584))));
  float angle = jitter * 1.3;
  vec2 dir = vec2(cos(angle), sin(angle));
  float sum = 0.0;
  for (int i = 0; i < uAoSamples; i++) {
    float t = (float(i) + 0.5) / float(uAoSamples);
    vec2 uv = vUv + round(dir * (1.5 + radius * t * t)) / size;
    dir = mat2(-0.73737, 0.67549, -0.67549, -0.73737) * dir;
    if (any(lessThan(uv, vec2(0.0))) || any(greaterThan(uv, vec2(1.0)))) continue;
    vec3 delta = viewPoint(uv) - p;
    float dist = max(length(delta), 0.001);
    float facing = max(0.0, (dot(normal, delta) - 0.008) / dist - 0.05);
    sum += facing * (1.0 - smoothstep(0.18, 1.1, dist));
  }
  return min(0.48, sum * 1.85 / float(uAoSamples)) * (1.0 - smoothstep(14.0, 30.0, -p.z));
}
// Интегрируем освещённые участки воздуха до первой видимой поверхности.
vec3 shafts() {
  float strength = kShade * (1.0-kUnder);
  if (strength < 0.001) return vec3(0.0);
  vec3 eye = viewPoint(vUv);
  float dist = max(length(eye), 0.001);
  vec3 ray = mat3(uEyeWorld) * (eye / dist);
  float alignment = dot(ray,kSunDir);
  if (alignment <= -0.12) return vec3(0.0);
  float forwardLight = smoothstep(-0.12,1.0,alignment);
  vec3 origin = (kSunMatrix * uEyeWorld[3]).xyz * 0.5 + 0.5;
  vec3 delta = mat3(kSunMatrix) * ray * 0.5;
  int count = uAoSamples > 10 ? 24 : 12;
  float stride = min(dist,18.0) / float(count);
  float jitter = fract(52.982 * fract(dot(gl_FragCoord.xy,vec2(0.06711056,0.00583715))));
  float lit = 0.0;
  for (int i=0; i<count; i++) {
    float d = (float(i)+jitter)*stride;
    vec3 p = origin + delta*d;
    float depth = textureLod(kSunDepth,p.xy,0.0).r;
    // В открытом поле нет преград рядом с лучом — оставляем лишь слабую дымку.
    vec2 offset = vec2((i & 1)==0 ? 1.0 : -1.0, (i & 2)==0 ? 1.0 : -1.0) * 0.032;
    float neighbor = textureLod(kSunDepth,p.xy+offset,0.0).r;
    float edge = smoothstep(0.0,0.015,p.z-neighbor);
    lit += step(p.z,depth) * (0.08+1.65*edge) * (1.0-smoothstep(4.0,18.0,d));
  }
  vec3 tint = mix(vec3(1.0,0.52,0.21),vec3(1.0,0.85,0.54),smoothstep(0.1,0.8,kSunDir.y));
  return tint * strength * forwardLight * (0.004 + 0.015*forwardLight) * lit * stride;
}
// Filmic-кривая: до колена 0.6 — как есть (тени и середина такие же, как на низком качестве, ночь не
// темнеет), выше — мягкое «плечо» к 1: солнце, блики и свечение не выгорают в плоское белое.
// (ACES пробовал: он сильно притапливает тени — ночь на средней была заметно темнее, чем на низкой.)
vec3 filmic(vec3 x) {
  const float k = 0.6;
  vec3 s = k + (1.0 - k) * (1.0 - exp(-(x - k) / (1.0 - k)));
  return mix(x, s, step(k, x));
}
void main() {
  vec3 c = texture2D(tScene, vUv).rgb;
  c *= 1.0 - contactAO();
  c += shafts();
  if (uBloom > 0.0) {
    vec3 glow = texture2D(tBloom1,vUv).rgb * 0.42 + texture2D(tBloom2,vUv).rgb * 0.73
      + texture2D(tBloom3,vUv).rgb * 1.2;
    c += glow * uBloom / (1.0 + 0.55*c);
  }
  c = filmic(max(c * uExposure, 0.0));
  float l = dot(c, vec3(0.2126, 0.7152, 0.0722));
  c = mix(vec3(l), c, 0.96); // чуть спокойнее цвета — картинка для долгой игры
  c *= mix(vec3(1.0), vec3(1.05, 1.0, 0.92), uWarm) * mix(vec3(1.0), vec3(0.93, 0.98, 1.06), uCool);
  vec2 q = vUv - 0.5;
  c *= 1.0 - uVignette * smoothstep(0.15, 0.55, dot(q, q));
  // Лёгкий шум против полос на градиенте неба (постоянный, не мерцает)
  c += (fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453) - 0.5) / 255.0;
  gl_FragColor = vec4(c, 1.0);
  #include <colorspace_fragment>
}`;
const BRIGHT_FRAG = /* glsl */ `
uniform sampler2D tSrc;
uniform float uThreshold;
varying vec2 vUv;
vec3 highlight(vec2 uv) {
  vec3 c = texture2D(tSrc, uv).rgb;
  float m = max(c.r, max(c.g, c.b));
  float k = smoothstep(uThreshold, uThreshold + 0.75, m);
  return c * k * (m-uThreshold) / max(m,0.001);
}
void main() {
  vec2 d = 0.5 / vec2(textureSize(tSrc,0));
  vec3 sum = highlight(vUv+d)+highlight(vUv-d)+highlight(vUv+vec2(d.x,-d.y))+highlight(vUv+vec2(-d.x,d.y));
  gl_FragColor = vec4(sum*0.25, 1.0);
}`;
const BLUR_FRAG = /* glsl */ `
uniform sampler2D tSrc;
uniform vec2 uStep;
varying vec2 vUv;
void main() {
  vec3 c = texture2D(tSrc, vUv).rgb * 0.2270270270;
  c += texture2D(tSrc, vUv + uStep * 1.3846153846).rgb * 0.3162162162;
  c += texture2D(tSrc, vUv - uStep * 1.3846153846).rgb * 0.3162162162;
  c += texture2D(tSrc, vUv + uStep * 3.2307692308).rgb * 0.0702702703;
  c += texture2D(tSrc, vUv - uStep * 3.2307692308).rgb * 0.0702702703;
  gl_FragColor = vec4(c, 1.0);
}`;

const setRGB = (color, [r, g, b]) => color.setRGB(r, g, b); // значения как есть (без пересчёта пространства)

export class Graphics {
  // world, falling — их материалы получают туман неба (и листва — покачивание); classicSky — прежнее небо
  // (на случай отката); log(text) — в общий лог
  constructor({ renderer, scene, camera, isTouch, mode = 'auto', world, falling, classicSky, log = () => {} }) {
    this.renderer = renderer;
    this.scene = scene;
    this.camera = camera;
    this.isTouch = isTouch;
    this.world = world;
    this.falling = falling;
    this.classicSky = classicSky;
    this.log = log;
    this.patched = new Set();
    this.light = new THREE.Color(1, 1, 1);
    this.horizon = new THREE.Color();
    this.time = 0;
    this.swayT = 0;
    this.state = null;
    // Общие uniform-ы: одни объекты на все материалы — значения ставятся один раз за кадр
    this.u = {
      kZenith: { value: new THREE.Color() }, kHorizon: { value: new THREE.Color() }, kGlow: { value: new THREE.Color() },
      kSunDir: { value: new THREE.Vector3(1, 0, 0) }, kSunColor: { value: new THREE.Color() },
      kSunVis: { value: 1 }, kMoonVis: { value: 0 },
      kSunDepth: { value: null }, kSunMatrix: { value: new THREE.Matrix4() },
      kShade: { value: 0 }, kTexel: { value: 0 },
      kFogNear: { value: 50 }, kFogFar: { value: 100 }, kUnder: { value: 0 }, kUnderColor: { value: new THREE.Color() },
      kLowFog: { value: 0.2 }, kLowY: { value: (world.gen?.sea ?? SEA_LEVEL) + 2 },
      kHaze: { value: 0 },
      kWisps: { value: 0 },
      kClipWater: { value: -100 }, kMirrorY: { value: -100 },
      kMirror: { value: null }, kMirrorMatrix: { value: new THREE.Matrix4() },
      kTime: { value: 0 }, kCaveTime:{value:0}, kSwayT: { value: 0 }, kWind: { value: new THREE.Vector2() },
      kSkyLevel: { value: 14 }, // уровень неба: 14 днём, 3 ночью
      kBlockColor: { value: new THREE.Color(...BLOCK_LIGHT_COLOR) }, // тёплый свет костров (значения как есть)
      kHeld: { value: Array.from({ length: HELD_LIGHTS }, () => new THREE.Vector4()) }, // место и уровень света
      kHeldColor: { value: Array.from({ length: HELD_LIGHTS }, () => new THREE.Color()) },
      kFlicker: { value: 1 },   // мерцание костров 0.92…1.0 — общее на все
    };
    // Нет WebGL2 — сразу классический вид
    this.fancy = !!renderer.capabilities.isWebGL2;
    if (!this.fancy) log('Графика: нет WebGL2 — обычные материалы без шейдеров неба и воды');
    this.floatTargets = renderer.extensions.has('EXT_color_buffer_float') || renderer.extensions.has('EXT_color_buffer_half_float');

    this.#buildSky();
    this.#buildWater();
    this.#buildPost();
    this.patch(world.solidMat, 'solid');
    this.patch(world.cutoutMat, 'foliage');
    if (falling) this.patch(falling.material, 'entity'); // у куба нет света вершин — свет места даёт цвет материала

    // Ошибка сборки шейдера — откат (облака — только они)
    renderer.debug.onShaderError = (gl, program, vs, fs) => this.#shaderError(gl, program, vs, fs);

    this.mode = null;
    this.auto = null;
    this.setMode(mode);
    this.#applyFancy();
  }

  // Уровень, который сейчас действует (для «Авто» — выбранный замером)
  get level() {
    return this.auto ? this.auto.level : this.mode;
  }

  get features() {
    const f = graphicsFeatures(this.level, this.isTouch);
    if (!this.fancy) return { ...f, sway: false, post: false, bloom: false };
    if (!this.floatTargets) return { ...f, post: false, bloom: false }; // без float-буфера тональная компрессия дала бы полосы
    return f;
  }

  // Строка для F3 и настроек
  describe() {
    if (!this.fancy) return 'обычная (шейдеры выключены)';
    return `${LEVEL_RU[this.level]}${this.auto ? ' (авто)' : ''}`;
  }

  setMode(mode) {
    if (mode === this.mode) return;
    this.mode = mode;
    this.auto = mode === 'auto' ? { level: autoStart(this.isTouch), t: 0, samples: [], phase: 'warmup', seen: null } : null;
    this.#resizeTargets();
  }

  // Материал получает туман неба; kind: 'solid' | 'foliage' (покачивание) | 'entity'
  patch(mat, kind = 'solid') {
    mat.userData.kubKind = kind;
    this.patched.add(mat);
    this.#patchOne(mat);
  }

  // Материал удаляется (игрок вышел) — больше не следим за ним
  unpatch(mat) {
    this.patched.delete(mat);
  }

  // Светящиеся предметы в руках (HeldGlow): их свет виден на блоках и воде
  setHeldLights(list) {
    this.u.kHeld.value.forEach((v, i) => {
      const g = list[i];
      v.w = g?.level ?? 0;
      if (g) {
        v.set(g.pos.x, g.pos.y, g.pos.z, g.level);
        this.u.kHeldColor.value[i].copy(g.color);
      }
    });
  }

  // У материала может быть своя добавка к шейдеру (userData.kubExtra, ключ программы userData.kubKey) —
  // например, плитка лица у овец; она применяется поверх общей правки при любом качестве графики
  #patchOne(mat) {
    const kind = mat.userData.kubKind;
    const extra = mat.userData.kubExtra, key = mat.userData.kubKey ?? '';
    if (this.fancy) {
      mat.onBeforeCompile = (shader) => {
        patchShader(shader, this.u, kind === 'foliage', kind === 'solid' || kind === 'foliage');
        extra?.(shader);
      };
      mat.customProgramCacheKey = () => `kub-${kind}${key}`;
    } else {
      mat.onBeforeCompile = (shader) => extra?.(shader);
      mat.customProgramCacheKey = () => `kub-plain${key}`;
    }
    mat.needsUpdate = true;
  }

  #buildSky() {
    const mat = new THREE.ShaderMaterial({
      vertexShader: SKY_VERT, fragmentShader: SKY_FRAG, uniforms: this.u,
      side: THREE.BackSide, depthWrite: false, fog: false,
    });
    this.skyMesh = new THREE.Mesh(new THREE.SphereGeometry(1, 48, 24), mat);
    this.skyMesh.renderOrder = -10;
    this.skyMesh.frustumCulled = false;
    this.scene.add(this.skyMesh);

    const pos = [], seed = [];
    let s = 12345;
    const rnd = () => ((s = (Math.imul(s, 1103515245) + 12345) >>> 0) / 4294967296);
    for (let i = 0; i < 1100; i++) {
      const u = rnd() * 2 - 1, th = rnd() * Math.PI * 2, r = Math.sqrt(1 - u * u);
      if (u < -0.1) continue;
      pos.push(r * Math.cos(th), u, r * Math.sin(th));
      seed.push(rnd());
    }
    const g = new THREE.BufferGeometry();
    g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
    g.setAttribute('aSeed', new THREE.Float32BufferAttribute(seed, 1));
    this.starU = { kStars: { value: 0 }, kTime: this.u.kTime, kPix: { value: 1 } };
    this.stars = new THREE.Points(g, new THREE.ShaderMaterial({
      vertexShader: STAR_VERT, fragmentShader: STAR_FRAG, uniforms: this.starU,
      transparent: true, depthWrite: false, fog: false,
    }));
    this.stars.renderOrder = -9;
    this.stars.frustumCulled = false;
    this.scene.add(this.stars);
  }

  #buildWater() {
    const w = this.world;
    this.plainWater = { front: w.waterMat, back: w.waterBackMat };
    const make = (side, back) => {
      const uniforms = { ...this.u, map: { value: w.waterMat.map }, kLight: { value: new THREE.Color(1, 1, 1) }, kBack: { value: back } };
      const m = new THREE.ShaderMaterial({
        vertexShader: WATER_VERT, fragmentShader: WATER_FRAG, uniforms,
        side, transparent: true, depthWrite: false, fog: false,
      });
      m.color = uniforms.kLight.value; // world.setLight меняет color у всех своих материалов
      return m;
    };
    this.fancyWater = { front: make(THREE.FrontSide, 0), back: make(THREE.BackSide, 1) };
  }

  #buildPost() {
    this.postScene = new THREE.Scene();
    this.postCam = new THREE.OrthographicCamera(-1, 1, 1, -1, 0, 1);
    const tri = new THREE.BufferGeometry();
    tri.setAttribute('position', new THREE.Float32BufferAttribute([-1, -1, 0, 3, -1, 0, -1, 3, 0], 3));
    this.quad = new THREE.Mesh(tri, null);
    this.quad.frustumCulled = false;
    this.postScene.add(this.quad);
    const mat = (frag, uniforms) => new THREE.ShaderMaterial({ vertexShader: FULL_VERT, fragmentShader: frag, uniforms, depthTest: false, depthWrite: false });
    this.composite = mat(COMPOSITE_FRAG, {
      uEyeWorld: { value: this.camera.matrixWorld }, kSunMatrix: this.u.kSunMatrix,
      kSunDepth: this.u.kSunDepth, kShade: this.u.kShade, kUnder: this.u.kUnder, kSunDir: this.u.kSunDir,
      tScene: { value: null }, tBloom1: { value: null }, tBloom2: { value: null }, tBloom3: { value: null },
      tDepth: { value: null }, uInvProjection: { value: this.camera.projectionMatrixInverse }, uAoSamples: { value: 0 },
      uBloom: { value: 0 }, uExposure: { value: 1 }, uWarm: { value: 0 }, uCool: { value: 0 }, uVignette: { value: 0.22 },
    });
    this.bright = mat(BRIGHT_FRAG, { tSrc: { value: null }, uThreshold: { value: 0.95 } });
    this.blur = mat(BLUR_FRAG, { tSrc: { value: null }, uStep: { value: new THREE.Vector2() } });
    this.targets = null;
  }

  // Буферы кадра нужного размера (только когда включена финальная обработка)
  #resizeTargets() {
    const f = this.features;
    if (!f.post) {
      this.#disposeTargets();
      return;
    }
    const size = this.renderer.getDrawingBufferSize(new THREE.Vector2());
    const w = Math.max(1, size.x), h = Math.max(1, size.y);
    const key = `${w}x${h}:${f.bloom}`;
    if (this.targets?.key === key) return;
    this.#disposeTargets();
    const opts = (filter) => ({ type: THREE.HalfFloatType, minFilter: filter, magFilter: filter, depthBuffer: false, generateMipmaps: false });
    const t = { key, scene: new THREE.WebGLRenderTarget(w, h, {
      ...opts(THREE.NearestFilter), depthBuffer: true, depthTexture: new THREE.DepthTexture(w, h, THREE.UnsignedIntType),
    }) };
    if (f.bloom) {
      const hw = Math.max(1, w >> 1), hh = Math.max(1, h >> 1), qw = Math.max(1, w >> 2), qh = Math.max(1, h >> 2);
      t.halfA = new THREE.WebGLRenderTarget(hw, hh, opts(THREE.LinearFilter));
      t.halfB = new THREE.WebGLRenderTarget(hw, hh, opts(THREE.LinearFilter));
      t.quarterA = new THREE.WebGLRenderTarget(qw, qh, opts(THREE.LinearFilter));
      t.quarterB = new THREE.WebGLRenderTarget(qw, qh, opts(THREE.LinearFilter));
      t.eighthA = new THREE.WebGLRenderTarget(Math.max(1,w>>3), Math.max(1,h>>3), opts(THREE.LinearFilter));
      t.eighthB = t.eighthA.clone();
    }
    this.targets = t;
  }

  #disposeTargets() {
    if (!this.targets) return;
    for (const [k, rt] of Object.entries(this.targets)) if (k !== 'key') rt.dispose();
    this.targets = null;
  }

  resize() {
    this.#resizeTargets();
  }

  // Классический вид или шейдерный: материалы, небо, вода
  #applyFancy() {
    for (const m of this.patched) this.#patchOne(m);
    const water = this.fancy ? this.fancyWater : this.plainWater;
    const w = this.world;
    const oldFront = w.waterMat, oldBack = w.waterBackMat;
    w.waterMat = water.front;
    w.waterBackMat = water.back;
    for (const mesh of w.group.children) {
      if (mesh.material === oldFront) mesh.material = water.front;
      else if (mesh.material === oldBack) mesh.material = water.back;
    }
    w.waterMat.color.copy(oldFront.color);
    w.waterBackMat.color.copy(oldBack.color);
    this.skyMesh.visible = this.stars.visible = this.fancy;
    this.classicSky.setVisible?.(!this.fancy);
    this.#resizeTargets();
  }

  #shaderError(gl, program, vs, fs) {
    const src = gl.getShaderSource(fs) ?? '';
    const info = (gl.getShaderInfoLog(fs) || gl.getShaderInfoLog(vs) || gl.getProgramInfoLog(program) || '').trim().split('\n')[0];
    if (src.includes('kub:clouds')) {
      this.log(`Графика: шейдер облаков не собрался (${info}) — облака выключены`);
      this.onCloudsFailed?.();
      return;
    }
    if (!this.fancy) {
      this.log(`Графика: ошибка шейдера и в обычном режиме (${info})`);
      return;
    }
    this.log(`Графика: шейдер не собрался (${info}) — включены обычные материалы`);
    this.fancy = false;
    this.#applyFancy();
  }

  // Каждый кадр: время суток, облачность, ветер → небо, туман, свет. Возвращает свет мира (THREE.Color).
  // under — камера под водой; fogFar — дальность тумана от дальности прорисовки
  update({ dt, phase, cover, wind, under, fogFar }) {
    const cam = this.camera;
    this.time += dt;
    const fog = this.scene.fog;
    fog.near = under ? 1 : fogFar * 0.55;
    fog.far = under ? 18 : fogFar;
    const u = this.u;
    u.kFogNear.value = fog.near;
    u.kFogFar.value = fog.far;
    u.kUnder.value = under ? 1 : 0;
    u.kCaveTime.value=this.time;u.kTime.value = this.time;
    u.kFlicker.value = campfireFlicker(this.time);

    if (!this.fancy) {
      // Прежний вид (откат): небо-плоскости, туман и фон одного цвета, яркость — одно число
      const k = this.classicSky.update(phase, cam, fogFar);
      this.light.setScalar(k);
      this.skyLevel = null; // без шейдеров уровней света нет
      const color = under ? UNDERWATER.clone().multiplyScalar(k) : this.classicSky.color;
      this.scene.background.copy(color);
      fog.color.copy(color);
      return this.light;
    }

    const s = (this.state = skyState(phase, cover));
    setRGB(u.kZenith.value, s.zenith);
    setRGB(u.kHorizon.value, s.horizon);
    setRGB(u.kGlow.value, s.glow);
    setRGB(u.kSunColor.value, s.sunColor);
    u.kSunDir.value.set(...s.sun);
    u.kSunVis.value = s.sunVisible;
    u.kMoonVis.value = s.moonVisible;
    // Блоки: цвет — оттенок времени суток, яркость — уровень света клетки (шейдер)
    setRGB(this.light, lightTint(s));
    u.kSkyLevel.value = s.level;
    this.skyLevel = s.level;
    this.openBright = lightBrightness(14, s.level); // яркость под открытым небом
    u.kUnderColor.value.copy(UNDERWATER).multiply(this.light).multiplyScalar(this.openBright);
    // Туман в низинах — гуще на рассвете, днём едва заметен
    u.kLowFog.value = 0.1 + 0.14 * s.warm + 0.06 * s.cool;
    u.kHaze.value = under ? 0 : 0.54 * (1 - s.cool * 0.8) * (1 - s.warm * 0.45);

    // Листва: сила и направление — от ветра неба (этап 10); фаза копится (смена ветра без рывка)
    const f = this.features;
    const [vx, vz] = wind ?? [0, 0];
    const speed = Math.hypot(vx, vz);
    this.swayT += dt * (1.2 + Math.min(speed, 15) * 0.12);
    u.kSwayT.value = this.swayT;
    const amp = f.sway ? 0.02 + 0.05 * Math.min(speed / 12, 1) : 0;
    if (speed > 0.01) u.kWind.value.set((vx / speed) * amp, (vz / speed) * amp);
    else u.kWind.value.set(amp * 0.7, amp * 0.7);

    // Небо и звёзды вокруг камеры
    const r = cam.far * 0.9;
    this.skyMesh.position.copy(cam.position);
    this.skyMesh.scale.setScalar(r);
    this.stars.position.copy(cam.position);
    this.stars.scale.setScalar(r * 0.95);
    this.stars.rotation.set(0, 0, phase * Math.PI * 2);
    this.stars.visible = s.stars > 0.005;
    this.starU.kStars.value = s.stars;
    this.starU.kPix.value = this.renderer.getPixelRatio();

    // Фон (виден только там, где нет неба) и запасной цвет тумана — горизонт
    this.horizon.setRGB(...s.horizon, THREE.SRGBColorSpace);
    this.scene.background.copy(under ? u.kUnderColor.value : this.horizon);
    fog.color.copy(this.scene.background);

    // Финальная обработка: теплее на закате, холоднее ночью
    const c = this.composite.uniforms;
    c.uWarm.value = s.warm * 0.8;
    c.uCool.value = s.cool * 0.8;
    c.uExposure.value = 1;
    c.uBloom.value = f.bloom ? 0.32 : 0;
    return this.light;
  }

  // Карта теней и отражение обновляются по очереди, через кадр: каждая — ещё один проход по миру, и три прохода
  // за кадр не успевал готовить процессор. Матрица у них своя, поэтому пропущенный кадр ничего не сдвигает.
  // Камера прыгнула (возрождение, смена вида) — обновляем сразу.
  #skip(pass, turn) {
    const at = (pass.at ??= new THREE.Vector3(Infinity, 0, 0)), p = this.camera.position;
    if (pass.fresh && this.turn !== turn && at.distanceToSquared(p) < 4) return true;
    at.copy(p);
    return false;
  }

  #sunShadows() {
    const u = this.u, dir = u.kSunDir.value, pass = (this.sunPass ??= {});
    const size = this.fancy && this.level !== 'low' ? (this.level === 'high' ? 2048 : 1024) : 0;
    if (this.sunTarget?.width === size && size && dir.y > 0.04 && this.#skip(pass, 0)) return;
    pass.fresh = false;
    u.kShade.value = 0;
    if (this.sunTarget && this.sunTarget.width !== size) {
      this.sunTarget.dispose();
      this.sunTarget = null;
      u.kSunDepth.value = null;
    }
    if (!size || dir.y <= 0.04) return;
    if (!this.sunTarget) {
      this.sunTarget = new THREE.WebGLRenderTarget(size, size, {
        depthTexture: new THREE.DepthTexture(size, size, THREE.UnsignedIntType),
      });
      u.kSunDepth.value = this.sunTarget.depthTexture;
      u.kTexel.value = 1 / size;
    }
    if (!this.sunCamera) {
      this.sunCamera = new THREE.OrthographicCamera(-24, 24, 24, -24, 0.1, 160);
      this.sunCamera.layers.set(1);
      this.sunCamera.matrixWorldAutoUpdate = false;
      this.sunDepth = new THREE.MeshDepthMaterial({
        map: this.world.solidMat.map, alphaTest: 0.5, side: THREE.DoubleSide, colorWrite: false,
      });
    }
    const c = this.sunCamera, r = this.renderer;
    c.position.copy(this.camera.position).addScaledVector(dir, 80);
    c.lookAt(this.camera.position);
    c.updateMatrixWorld();
    // Привязываем проекцию к сетке карты, чтобы при ходьбе края не дрожали.
    const e = c.matrixWorldInverse.elements, step = 48 / size;
    for (const i of [12, 13]) e[i] = Math.round(e[i] / step) * step;
    u.kSunMatrix.value.multiplyMatrices(c.projectionMatrix, c.matrixWorldInverse);
    u.kShade.value = THREE.MathUtils.smoothstep(dir.y, 0.04, 0.23) * u.kSunVis.value;
    const override = this.scene.overrideMaterial, target = r.getRenderTarget();
    try {
      this.scene.overrideMaterial = this.sunDepth;
      this.world.cull(c, 'sun');
      r.setRenderTarget(this.sunTarget);
      r.render(this.scene, c);
      pass.fresh = true;
    } finally {
      this.scene.overrideMaterial = override;
      r.setRenderTarget(target);
    }
  }

  // Один зеркальный проход для основной поверхности воды в поле зрения.
  #reflectWater() {
    const u = this.u, cam = this.camera, r = this.renderer, pass = (this.mirrorPass ??= {});
    const width = !this.fancy || this.level === 'low' ? 0 : this.level === 'high' ? 768 : 384;
    if (this.mirrorTarget?.width === width && width && !u.kUnder.value && this.#skip(pass, 1)) return;
    pass.fresh = false;
    u.kMirrorY.value = -100;
    if (this.mirrorTarget && this.mirrorTarget.width !== width) {
      this.mirrorTarget.dispose();
      this.mirrorTarget = null;
      u.kMirror.value = null;
    }
    if (!width || u.kUnder.value) return;
    cam.updateMatrixWorld();
    const matrix = u.kMirrorMatrix.value;
    let best = 0, height = -100;
    for (const chunk of this.world.chunks.values()) {
      const mesh = chunk.water;
      if (!mesh || chunk.viewLo > chunk.viewHi) continue;
      const geo = mesh.geometry;
      if (!geo.userData.planes) {
        const planes = new Map(), p = geo.attributes.position.array;
        for (let i=0; i<p.length; i+=12) {
          const y = p[i+1];
          if (p[i+4] === y && p[i+7] === y && p[i+10] === y && y % 1 !== 0)
            planes.set(y, (planes.get(y) || 0) + 1);
        }
        geo.userData.planes = planes;
      }
      const dx = mesh.position.x + 8 - cam.position.x, dz = mesh.position.z + 8 - cam.position.z;
      for (const [y, area] of geo.userData.planes) {
        const score = area / (64 + dx*dx + dz*dz + (y-cam.position.y)**2);
        if (y < cam.position.y && y > chunk.viewLo * 16 && y < (chunk.viewHi + 1) * 16 && score > best) { best = score; height = y; }
      }
    }
    if (!best) return;
    if (!this.mirrorTarget) {
      this.mirrorTarget = new THREE.WebGLRenderTarget(width, width * 0.625);
      u.kMirror.value = this.mirrorTarget.texture;
      this.mirrorCamera = new THREE.PerspectiveCamera();
      this.mirrorCamera.layers.set(1);
    }
    const c = this.mirrorCamera;
    c.position.copy(cam.position);
    c.position.y = 2 * height - cam.position.y;
    c.rotation.set(-cam.rotation.x,cam.rotation.y,-cam.rotation.z,cam.rotation.order);
    c.projectionMatrix.copy(cam.projectionMatrix);
    c.updateMatrixWorld();
    matrix.multiplyMatrices(c.projectionMatrix,c.matrixWorldInverse);
    const background = this.scene.background, alpha = r.getClearAlpha(), target = r.getRenderTarget();
    try {
      this.scene.background = null;
      r.setClearAlpha(0);
      u.kClipWater.value = height - 0.01;
      r.setRenderTarget(this.mirrorTarget);
      this.world.cull(c, 'mirror', height);
      r.render(this.scene,c);
      u.kMirrorY.value = height;
      pass.fresh = true;
    } finally {
      u.kClipWater.value = -100;
      this.scene.background = background;
      r.setClearAlpha(alpha);
      r.setRenderTarget(target);
    }
  }

  render() {
    this.camera.updateMatrixWorld();
    this.turn = this.turn ? 0 : 1;
    this.world.cull(this.camera); // что видно в кадре — отсюда и вода для отражения
    this.#sunShadows();
    this.#reflectWater();
    this.world.cull(this.camera);
    const r = this.renderer;
    const f = this.features;
    if (!f.post || !this.targets) {
      r.setRenderTarget(null);
      r.render(this.scene, this.camera);
      return;
    }
    const t = this.targets;
    r.setRenderTarget(t.scene);
    r.render(this.scene, this.camera);
    if (f.bloom && t.halfA) {
      this.#pass(this.bright, { tSrc: t.scene.texture }, t.halfA);
      this.#pass(this.blur, { tSrc: t.halfA.texture, uStep: [1 / t.halfA.width, 0] }, t.halfB);
      this.#pass(this.blur, { tSrc: t.halfB.texture, uStep: [0, 1 / t.halfA.height] }, t.halfA);
      this.#pass(this.blur, { tSrc: t.halfA.texture, uStep: [2 / t.halfA.width, 0] }, t.quarterA);
      this.#pass(this.blur, { tSrc: t.quarterA.texture, uStep: [0, 1 / t.quarterA.height] }, t.quarterB);
      this.#pass(this.blur, { tSrc: t.quarterB.texture, uStep: [1.4 / t.eighthA.width, 0] }, t.eighthA);
      this.#pass(this.blur, { tSrc: t.eighthA.texture, uStep: [0, 1.4 / t.eighthA.height] }, t.eighthB);
    }
    const c = this.composite.uniforms;
    c.tScene.value = t.scene.texture;
    c.tDepth.value = t.scene.depthTexture;
    c.uAoSamples.value = this.level === 'high' && !this.isTouch ? 20 : 10;
    c.tBloom1.value = t.halfA?.texture ?? null;
    c.tBloom3.value = t.eighthB?.texture ?? null;
    c.tBloom2.value = t.quarterB?.texture ?? null;
    this.quad.material = this.composite;
    r.setRenderTarget(null);
    r.render(this.postScene, this.postCam);
  }

  #pass(material, values, target) {
    for (const [k, v] of Object.entries(values)) {
      const uni = material.uniforms[k];
      if (Array.isArray(v)) uni.value.set(...v);
      else uni.value = v;
    }
    this.quad.material = material;
    this.renderer.setRenderTarget(target);
    this.renderer.render(this.postScene, this.postCam);
  }

  // Прогрев шейдеров на экране загрузки: все программы мира, неба, воды, игроков и финальной обработки
  // собираются сразу, а не в момент, когда объект впервые попал в кадр (это и был бы фриз). Одного
  // renderer.compile мало: ANGLE доделывает сборку при первом использовании программы, поэтому ещё один
  // пробный кадр — на экран (под экраном загрузки) и в маленький буфер (варианты программ для финальной
  // обработки другие: они пишут линейный цвет). Возвращает мс.
  // extra — материалы, которых ещё нет в кадре (трещины, предметы на земле)
  prewarm(extra = []) {
    const t0 = performance.now();
    const r = this.renderer;
    const warm = new THREE.Group();
    const g = new THREE.BufferGeometry();
    g.setAttribute('position', new THREE.Float32BufferAttribute([0, 0, 0, 1, 0, 0, 0, 1, 0], 3));
    g.setAttribute('uv', new THREE.Float32BufferAttribute([0, 0, 1, 0, 0, 1], 2));
    g.setAttribute('color', new THREE.Float32BufferAttribute([1, 1, 1, 1, 1, 1, 1, 1, 1], 3));
    g.setAttribute('aux', new THREE.Float32BufferAttribute([0, 0, 0, 0, 0, 0], 2));
    const w = this.world;
    // Игроки появятся позже — их материалы (с теми же параметрами) прогреваем на временных копиях
    const map = w.solidMat.map;
    const entity = [
      new THREE.MeshBasicMaterial({ map, vertexColors: true }),
      new THREE.MeshBasicMaterial({ map, vertexColors: true, alphaTest: 0.5 }),
    ];
    for (const m of entity) this.patch(m, 'entity');
    for (const m of [w.solidMat, w.cutoutMat, w.waterMat, w.waterBackMat, ...entity, ...extra, ...(this.falling ? [this.falling.material] : [])]) {
      const mesh = new THREE.Mesh(g, m);
      mesh.frustumCulled = false;
      warm.add(mesh);
    }
    this.scene.add(warm);
    const visible = [this.skyMesh.visible, this.stars.visible];
    this.skyMesh.visible = this.stars.visible = this.fancy;
    const rt = new THREE.WebGLRenderTarget(8, 8, { type: this.floatTargets ? THREE.HalfFloatType : THREE.UnsignedByteType });
    try {
      r.compile(this.scene, this.camera);
      r.setRenderTarget(null);
      r.render(this.scene, this.camera);
      if (this.fancy && this.floatTargets) {
        r.setRenderTarget(rt);
        r.compile(this.scene, this.camera); // и то, что сейчас не в кадре: у буфера свои варианты программ
        r.render(this.scene, this.camera);
        for (const m of [this.bright, this.blur]) {
          this.quad.material = m;
          r.render(this.postScene, this.postCam);
        }
        this.quad.material = this.composite;
        r.setRenderTarget(null);
        r.render(this.postScene, this.postCam);
      }
    } finally {
      r.setRenderTarget(null);
      rt.dispose();
      [this.skyMesh.visible, this.stars.visible] = visible;
      warm.removeFromParent();
      g.dispose();
      for (const m of entity) {
        this.unpatch(m);
        m.dispose();
      }
    }
    return performance.now() - t0;
  }

  // «Авто»: раз в секунду (stats — статистика кадров из main.js). Возвращает { radius } — если надо
  // уменьшить дальность (только телефон, когда и на низкой меньше 30 кадров), иначе null.
  autoTick(stats, { fpsLimit, radius, active }) {
    const a = this.auto;
    if (!a || !stats || stats === a.seen) return null;
    a.seen = stats;
    if (!active) {
      a.samples.length = 0;
      return null;
    }
    a.t++;
    if (a.phase === 'warmup') {
      if (a.t >= AUTO_WARMUP) { a.phase = 'measure'; a.samples.length = 0; }
      return null;
    }
    a.samples.push(stats.fps);
    const need = a.phase === 'measure' ? AUTO_WINDOW : AUTO_RECHECK;
    if (a.samples.length < need) return null;
    const fps = a.samples.reduce((x, y) => x + y, 0) / a.samples.length;
    a.samples.length = 0;
    const d = autoDecide({ touch: this.isTouch, level: a.level, fps, target: fpsLimit, radius });
    const changed = d.level !== a.level;
    if (changed) {
      this.log(`Графика «Авто»: ${Math.round(fps)} FPS на уровне «${LEVEL_RU[a.level]}» — ставлю «${LEVEL_RU[d.level]}»`);
      a.level = d.level;
      this.#resizeTargets();
    }
    a.phase = changed ? 'measure' : 'recheck';
    if (d.radius) this.log(`Графика «Авто»: ${Math.round(fps)} FPS и на низкой — дальность прорисовки ${d.radius}`);
    return d.radius ? { radius: d.radius } : null;
  }

  dispose() {
    this.sunTarget?.dispose();
    this.mirrorTarget?.dispose();
    this.sunDepth?.dispose();
    if (this.renderer.debug.onShaderError) this.renderer.debug.onShaderError = null;
    this.#disposeTargets();
    for (const m of [this.skyMesh, this.stars]) {
      m.removeFromParent();
      m.geometry.dispose();
      m.material.dispose();
    }
    this.quad.geometry.dispose();
    for (const m of [this.composite, this.bright, this.blur]) m.dispose();
    // Мир удаляет материалы, которые у него сейчас; второй комплект воды — здесь
    const spare = this.fancy ? this.plainWater : this.fancyWater;
    spare.front.dispose();
    spare.back.dispose();
  }
}
