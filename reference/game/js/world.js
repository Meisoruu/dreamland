// Мир на клиенте: чанки вокруг игрока, догрузка и выгрузка, освещение (день и ночь).
// Чанк генерируется по seed, его изменения запрашиваются у сервера (onNeed → сообщение chunks);
// меш строится только после ответа (applyChunk), чтобы на миг не мелькнул «неизменённый» мир.
//
// Генерация и сборка моделей идут в воркерах (workers.js): основной поток раздаёт задачи и вставляет
// готовое. У чанка есть счётчик версий: изменился, пока воркер его собирал, — результат выбрасывается
// и сборка повторяется. Свои блоки игрока пересобираются сразу, в этом же кадре. Модели, отданные
// на сборку в одном кадре, вставляются тоже вместе — на стыке чанков ничего не мигает.
// Без воркеров (старый браузер, ошибка) порядок тот же, но синхронно и с бюджетом на кадр.

import { F } from './farm-data.js';
import { HOME } from './home-models.js';
import * as THREE from 'three';
import { CHUNK, HEIGHT, WORLD_LIMIT } from './config.js';
import { AIR, BEDROCK, isLiquid, isWaterSource } from './blocks.js';
import { BOX_MODELS } from './blocks.js';
import { modelHit } from './block-shapes.js';
import { Generator, blockIndex } from './worldgen.js';
import { buildChunkGeometry, chunkArea, meshTop, toGeometries } from './mesher.js';
import { SECTIONS, markVisible } from './chunk-view.js';
import { ChunkWorkers } from './workers.js';

const LIMIT_CHUNKS = Math.ceil(WORLD_LIMIT / CHUNK);
const keyOf = (cx, cz) => `${cx},${cz}`;
const inWorldChunk = (cx, cz) => Math.abs(cx) <= LIMIT_CHUNKS && Math.abs(cz) <= LIMIT_CHUNKS;
const MESH_PER_FRAME = 8;   // задач сборки за кадр (одна пачка)
const NEW_PER_FRAME = 2;    // новых чанков вставить за кадр: видеокарта получает их модели без рывка
const NEED_EVERY = 50;      // мс: запросы чанков копятся и уходят одним сообщением
const JOBS_PER_WORKER = 3;  // задач генерации (и отдельно сборки) в работе на каждый воркер
// Бюджет кадра от стольких мс — это экран загрузки: там игра не отзывается на игрока, и быстрее всего
// собрать первые чанки прямо здесь (замер: ~1 с против ~1.5–2 с через воркеры, которые ещё запускаются)
const LOADING_BUDGET = 20;

// Луч из точки origin по направлению dir: клетки мира по порядку, от грани к грани, не дальше maxDist.
// visit(x, y, z, nx, ny, nz) — nx, ny, nz — грань, через которую луч вошёл в клетку; вернул не undefined —
// стоп, это и есть ответ. Прошёл всё — null
function march(origin, dir, maxDist, visit) {
  let x = Math.floor(origin.x), y = Math.floor(origin.y), z = Math.floor(origin.z);
  const sx = Math.sign(dir.x), sy = Math.sign(dir.y), sz = Math.sign(dir.z);
  const dx = sx ? Math.abs(1 / dir.x) : Infinity;
  const dy = sy ? Math.abs(1 / dir.y) : Infinity;
  const dz = sz ? Math.abs(1 / dir.z) : Infinity;
  let tx = sx > 0 ? (x + 1 - origin.x) * dx : sx < 0 ? (origin.x - x) * dx : Infinity;
  let ty = sy > 0 ? (y + 1 - origin.y) * dy : sy < 0 ? (origin.y - y) * dy : Infinity;
  let tz = sz > 0 ? (z + 1 - origin.z) * dz : sz < 0 ? (origin.z - z) * dz : Infinity;
  let nx = 0, ny = 0, nz = 0, t = 0;
  while (t <= maxDist) {
    const r = visit(x, y, z, nx, ny, nz);
    if (r !== undefined) return r;
    if (tx < ty && tx < tz) { x += sx; t = tx; tx += dx; nx = -sx; ny = 0; nz = 0; }
    else if (ty < tz) { y += sy; t = ty; ty += dy; nx = 0; ny = -sy; nz = 0; }
    else { z += sz; t = tz; tz += dz; nx = 0; ny = 0; nz = -sz; }
  }
  return null;
}

export class World {
  // workers: false — всё синхронно (проверки в Node, где воркеров нет, так и работают).
  // pool — свой пул вместо ChunkWorkers (для проверок): { available, size, run(msg, transfer) → Promise, dispose() }.
  constructor(scene, seed, texture, renderRadius, { caves=1,flora=false, trees=false, land=1, workers = true, pool = null } = {}) {
    this.gen = new Generator(seed,flora,caves,trees,land);
    this.pool = pool;
    // Свои воркеры запускаются после экрана загрузки (там всё синхронно) — их запуск не отнимает время загрузки
    this.wantWorkers = !pool && workers && typeof Worker !== 'undefined';
    this.group = new THREE.Group();
    scene.add(this.group);
    // ключ чанка → { cx, cz, data, maxY, solid, cutout, water, meshed, ready, version, meshing }
    this.chunks = new Map();
    this.mods = new Map();      // ключ чанка → Map(индекс → id): изменения поверх генерации
    this.dirty = new Set();     // собранные чанки, которые изменились и ждут пересборки
    this.urgent = new Set();    // чанки со своими блоками игрока — собрать сразу, в этом кадре
    this.genFlight = new Set(); // ключи чанков, которые сейчас генерирует воркер
    this.meshFlight = 0;        // задач сборки в работе
    this.ready = [];            // готовые пачки моделей: [[чанк, результат, версия], …]
    this.need = [];             // чанки, изменения которых надо запросить у сервера: [[cx, cz], …]
    this.askedAt = -Infinity;   // когда запрашивали в последний раз
    this.onNeed = null;         // (list) — отправить запрос; без него (проверки) чанк сразу считается готовым
    this.lastPcx = 0;
    this.lastPcz = 0;
    this.setRenderRadius(renderRadius);

    this.solidMat = new THREE.MeshBasicMaterial({ map: texture, vertexColors: true });
    this.cutoutMat = new THREE.MeshBasicMaterial({ map: texture, vertexColors: true, alphaTest: 0.5 });
    // Вода видна с обеих сторон (снизу — из-под воды). Прозрачный двусторонний материал three.js рисует
    // в два прохода и для этого каждый кадр перещёлкивает сторону с needsUpdate — шейдерная программа
    // подбирается заново для каждого чанка с водой (замер: ~10% времени кадра). Поэтому два меша с общей
    // геометрией и два постоянных материала: сначала задние грани, потом передние — то же, что те два прохода.
    const water = { map: texture, vertexColors: true, transparent: true, opacity: 0.72, depthWrite: false };
    this.waterMat = new THREE.MeshBasicMaterial({ ...water, side: THREE.FrontSide });
    this.waterBackMat = new THREE.MeshBasicMaterial({ ...water, side: THREE.BackSide });
    this.frame = 0;
    this.last = null;           // чанк последнего запроса getBlock: соседние запросы обычно в нём же
    this.stale = true;          // чанки изменились — обход видимости (cull) устарел
    this.seenFrom = '';
    this.frustum = new THREE.Frustum();
    this.matrix = new THREE.Matrix4();
    this.box = new THREE.Box3();
  }

  setRenderRadius(r) {
    this.renderRadius = r;
    this.genRadius = r + 1;
    this.unloadRadius = r + 3;
    this.offsets = [];
    for (let dz = -this.genRadius; dz <= this.genRadius; dz++) {
      for (let dx = -this.genRadius; dx <= this.genRadius; dx++) {
        const d = Math.hypot(dx, dz);
        if (d <= this.genRadius + 0.5) this.offsets.push([dx, dz, d]);
      }
    }
    this.offsets.sort((a, b) => a[2] - b[2]);
  }

  // День и ночь: свет всех блоков (множитель цвета материалов) — число или цвет (этап 11: свет цветной)
  setLight(k) {
    for (const m of [this.solidMat, this.cutoutMat, this.waterMat, this.waterBackMat]) {
      if (typeof k === 'number') m.color.setScalar(k);
      else m.color.copy(k);
    }
  }

  getChunk(cx, cz) {
    return this.chunks.get(keyOf(cx, cz));
  }

  #at(x, z) {
    const cx = Math.floor(x / CHUNK), cz = Math.floor(z / CHUNK), c = this.last;
    if (c && c.cx === cx && c.cz === cz) return c;
    return (this.last = this.chunks.get(keyOf(cx, cz)));
  }

  // Оставить для отрисовки то, что видно камере; вызывается перед каждым проходом. kind:
  // 'view' — кадр: секции, до которых доходит взгляд (chunk-view.js), и только в поле зрения;
  // 'sun' — карта теней: всё, куда попадает свет неба, а если сама камера теней внутри горы — все секции (иначе
  // её ничто не заслонит от солнца); 'mirror' — отражение: всё выше воды (from — её высота)
  cull(camera, kind = 'view', from = 0) {
    if (kind === 'view') this.#explore(camera.position);
    this.frustum.setFromProjectionMatrix(this.matrix.multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse));
    const buried = kind === 'sun' && camera.position.y < HEIGHT - 8;
    for (const c of this.chunks.values()) {
      if (!c.meshed) continue;
      let lo = kind === 'view' ? c.lo : kind === 'sun' ? (buried ? 0 : Math.max(0, c.litLow - 1)) : Math.max(0, Math.floor((from - 1) / CHUNK));
      let hi = kind === 'view' ? c.hi : SECTIONS - 1;
      while (lo <= hi && !this.#inView(c, lo)) lo++;
      while (lo < hi && !this.#inView(c, hi)) hi--;
      if (kind === 'view') { c.viewLo = lo; c.viewHi = hi; }
      for (const m of [c.solid, c.cutout, c.water, c.waterBack]) {
        if (!m) continue;
        const rows = m.geometry.userData.rows, start = lo > hi ? 0 : rows[lo], end = lo > hi ? 0 : rows[hi + 1];
        m.visible = end > start;
        if (m.visible) m.geometry.setDrawRange(start, end - start);
      }
    }
  }

  // Запас по краям: трава и листва качаются и выступают за свою клетку
  #inView(c, s) {
    const x = c.cx * CHUNK, y = s * CHUNK, z = c.cz * CHUNK;
    this.box.min.set(x - 1, y - 1, z - 1);
    this.box.max.set(x + CHUNK + 1, y + CHUNK + 2, z + CHUNK + 1);
    return this.frustum.intersectsBox(this.box);
  }

  // Обход видимых секций — только когда камера перешла в другую секцию или чанки изменились
  #explore({ x, y, z }) {
    const from = [x, y, z].map((v) => Math.floor(v / CHUNK)).join();
    if (!this.stale && from === this.seenFrom) return;
    this.stale = false;
    this.seenFrom = from;
    for (const c of this.chunks.values()) { c.lo = 99; c.hi = -1; }
    markVisible(x, y, z, this.unloadRadius + 1, (cx, cz) => this.getChunk(cx, cz));
  }

  // Небесный свет 0…14 в клетке (днём); чанк ещё без модели — 14 (как под открытым небом)
  getLight(x, y, z) {
    if (y < 0) return 0;
    if (y >= HEIGHT) return 14;
    const c = this.#at(x, z);
    return c?.light ? c.light[blockIndex(x & 15, y, z & 15)] : 14;
  }

  // Свет блоков 0…14 (костры) в клетке; чанк не загружен, без модели или без источников рядом — 0
  getBlockLight(x, y, z) {
    if (y < 0 || y >= HEIGHT) return 0;
    const c = this.#at(x, z);
    return c?.blockLight ? c.blockLight[blockIndex(x & 15, y, z & 15)] : 0;
  }

  // Блок по мировым координатам; -1 — чанк ещё не загружен
  getBlock(x, y, z) {
    if (y < 0) return BEDROCK;
    if (y >= HEIGHT) return AIR;
    const c = this.#at(x, z);
    return c ? c.data[blockIndex(x & 15, y, z & 15)] : -1;
  }

  // Меняет блок и запоминает изменение; true — если что-то изменилось.
  // Чанка нет — ничего не храним: его изменения придут с запросом чанка.
  // urgent — блок поставил или сломал сам игрок: модель пересобирается сразу, в этом кадре.
  setBlock(x, y, z, id, { urgent = false } = {}) {
    if (y < 0 || y >= HEIGHT || Math.abs(x) > WORLD_LIMIT || Math.abs(z) > WORLD_LIMIT) return false;
    const cx = Math.floor(x / CHUNK), cz = Math.floor(z / CHUNK), lx = x & 15, lz = z & 15;
    const key = keyOf(cx, cz);
    const c = this.chunks.get(key);
    if (!c) return false;
    const i = blockIndex(lx, y, lz);
    let m = this.mods.get(key);
    if (!m) this.mods.set(key, (m = new Map()));
    m.set(i, id);
    if (c.data[i] === id) return false;
    const shapeOnly = (F[id] && F[id].item === F[c.data[i]]?.item) || HOME[id] && HOME[id].item === HOME[c.data[i]]?.item && !HOME[id].slab;
    c.data[i] = id;
    // Поворот створки и соединения ограды не меняют свет у соседей.
    if (shapeOnly) {
      c.version++;
      if (c.meshed) this.dirty.add(c);
      return true;
    }
    if (id !== AIR && y > c.maxY) c.maxY = y;

    // Пересобрать чанк и соседей, если блок на краю (грани и затенение общие).
    // Новая версия — значит, сборка, начатая до изменения, устарела.
    // Свой чанк и соседи по краю (общие грани и затенение) — сразу, если это блок игрока; остальные соседи —
    // в фоне: свет от изменения расходится до 14 блоков
    const xs = lx === 0 ? -1 : lx === 15 ? 1 : 0;
    const zs = lz === 0 ? -1 : lz === 15 ? 1 : 0;
    for (let dz = -1; dz <= 1; dz++) {
      for (let dx = -1; dx <= 1; dx++) {
        const n = this.getChunk(cx + dx, cz + dz);
        if (!n) continue;
        n.version++;
        const edge = (dx === 0 || dx === xs) && (dz === 0 || dz === zs);
        if (n.meshed) (urgent && edge ? this.urgent : this.dirty).add(n);
      }
    }
    return true;
  }

  // Ответ сервера: все изменения чанка (плоский [индекс, id, …]). Полностью заменяет то, что было:
  // правки, которых в ответе нет, возвращаются к сгенерированному блоку. false — чанк уже выгружен.
  applyChunk(cx, cz, flat) {
    const key = keyOf(cx, cz);
    const c = this.chunks.get(key);
    if (!c) return false;
    const want = new Map();
    for (let k = 0; k < flat.length; k += 2) want.set(flat[k], flat[k + 1]);
    const at = (i) => [cx * CHUNK + (i & 15), i >> 8, cz * CHUNK + ((i >> 4) & 15)];
    const old = this.mods.get(key);
    if (old) {
      let generated = null;
      for (const i of old.keys()) {
        if (want.has(i)) continue;
        generated ??= this.gen.generateChunk(cx, cz).data;
        this.setBlock(...at(i), generated[i]);
      }
    }
    this.mods.set(key, new Map());
    for (const [i, id] of want) this.setBlock(...at(i), id);
    c.ready = true;
    return true;
  }

  // После переподключения: запросить изменения всех чанков заново (видимые меши остаются на месте)
  refetchAll() {
    for (const c of this.chunks.values()) this.need.push([c.cx, c.cz]);
  }

  // Луч из глаз: первый непустой блок (вода прозрачна для луча) и грань попадания
  raycast(origin, dir, maxDist) {
    return march(origin, dir, maxDist, (x, y, z, nx, ny, nz) => {
      const b = this.getBlock(x, y, z);
      if(b<=0||isLiquid(b))return;
      const hit=BOX_MODELS[b]?modelHit(b,x,y,z,origin,dir,maxDist):{nx,ny,nz};
      if(!hit)return;
      const distance=hit.distance??(ny?(y+(ny>0?1:0)-origin.y)/dir.y:nx?(x+(nx>0?1:0)-origin.x)/dir.x:(z+(nz>0?1:0)-origin.z)/dir.z);
      return {x,y,z,...hit,block:b,distance,hitY:origin.y+distance*dir.y-y};
    });
  }

  // Первый блок воды (любой) по лучу, если до него нет твёрдого блока: { x, y, z, block } или null.
  // ПКМ пустой бутылкой — набрать, пустой рукой — попить. Глаза под водой — это блок, где глаза
  raycastWater(origin, dir, maxDist, sourceOnly=false) {
    return march(origin, dir, maxDist, (x, y, z) => {
      const b = this.getBlock(x, y, z);
        if (sourceOnly && HOME[b]?.wet) return {x,y,z,block:b};
      if (isLiquid(b)) return !sourceOnly||isWaterSource(b)?{x,y,z,block:b}:undefined;
        return b > 0 && !F[b]?.plant && !HOME[b]?.torch ? null : undefined; // твёрдое раньше воды — воды не видно
    });
  }

  // Каждый кадр: вставить готовое, пересобрать изменённые, догрузить ближние, выгрузить дальние
  update(px, pz, budgetMs) {
    const start = performance.now();
    const pcx = Math.floor(px / CHUNK), pcz = Math.floor(pz / CHUNK);
    this.lastPcx = pcx;
    this.lastPcz = pcz;

    // Свои блоки игрока — сразу, синхронно (отклик без задержки)
    for (const c of this.urgent) {
      if (this.chunks.get(keyOf(c.cx, c.cz)) !== c) continue;
      this.dirty.delete(c);
      this.#mesh(c);
    }
    this.urgent.clear();

    // Готовые пачки из воркеров — каждая целиком в этом кадре; новые чанки — понемногу
    let fresh = NEW_PER_FRAME;
    const now = this.ready.filter((batch) => batch.some(([c]) => c.meshed) || fresh-- > 0);
    this.ready = this.ready.filter((batch) => !now.includes(batch));
    for (const batch of now) {
      for (const [c, out, v] of batch) {
        if (this.chunks.get(keyOf(c.cx, c.cz)) !== c) continue; // уже выгружен
        if (c.version !== v) { // изменился после того, как ушёл на сборку
          if (c.meshed) this.dirty.add(c);
          continue;
        }
        this.#apply(c, toGeometries(out));
      }
    }

    if (budgetMs < LOADING_BUDGET && this.wantWorkers) {
      this.wantWorkers = false;
      this.pool = new ChunkWorkers();
    }
    if (this.pool?.available && budgetMs < LOADING_BUDGET) this.#updateAsync(pcx, pcz);
    else this.#updateSync(pcx, pcz, start, budgetMs);

    if (++this.frame % 60 === 0) this.#unloadFar(pcx, pcz);
    // Запросы изменений — пачками до 64 чанков и не каждый кадр: при 200 FPS выходило бы по сообщению на чанк,
    // и сервер отключал бы за флуд
    if (this.onNeed && this.need.length && (this.need.length >= 64 || performance.now() - this.askedAt >= NEED_EVERY)) {
      this.askedAt = performance.now();
      while (this.need.length) this.onNeed(this.need.splice(0, 64));
    }
  }

  // Без воркеров: генерация и сборка здесь, и пересборка изменённых тоже с бюджетом — ближние первыми
  #updateSync(pcx, pcz, start, budgetMs) {
    const near = (c) => Math.max(Math.abs(c.cx - pcx), Math.abs(c.cz - pcz));
    for (const c of [...this.dirty].sort((a, b) => near(a) - near(b))) {
      if (performance.now() - start > budgetMs) return;
      this.dirty.delete(c);
      this.#mesh(c);
    }
    for (const [dx, dz, d] of this.offsets) {
      if (performance.now() - start > budgetMs) break;
      const cx = pcx + dx, cz = pcz + dz;
      if (!inWorldChunk(cx, cz)) continue;
      const c = this.chunks.get(keyOf(cx, cz));
      if (!c) {
        const { data, maxY } = this.gen.generateChunk(cx, cz);
        this.#addChunk(cx, cz, data, maxY);
      } else if (!c.meshed && c.ready && d <= this.renderRadius && this.#neighborsReady(cx, cz)) {
        this.#mesh(c);
      }
    }
  }

  // С воркерами: раздаём задачи (ближние первыми), основной поток сам ничего тяжёлого не делает
  #updateAsync(pcx, pcz) {
    const limit = this.pool.size * JOBS_PER_WORKER;
    for (const [dx, dz] of this.offsets) {
      if (this.genFlight.size >= limit) break;
      const cx = pcx + dx, cz = pcz + dz;
      const key = keyOf(cx, cz);
      if (!inWorldChunk(cx, cz) || this.chunks.has(key) || this.genFlight.has(key)) continue;
      this.#generateAsync(cx, cz, key);
    }

    if (this.meshFlight >= limit) return;
    const list = [];
    for (const c of this.dirty) if (c.meshing === null) list.push(c);
    for (const [dx, dz, d] of this.offsets) {
      if (d > this.renderRadius) break; // offsets отсортированы по расстоянию
      const c = this.chunks.get(keyOf(pcx + dx, pcz + dz));
      if (c && !c.meshed && c.meshing === null && c.ready && this.#neighborsReady(c.cx, c.cz)) list.push(c);
    }
    if (!list.length) return;
    const near = (c) => (c.cx - pcx) ** 2 + (c.cz - pcz) ** 2;
    list.sort((a, b) => near(a) - near(b));
    const jobs = list.slice(0, Math.min(MESH_PER_FRAME, limit - this.meshFlight));
    // Изменённые чанки — одной пачкой (стыки не мигают), новые — каждый сам по себе
    const changed = jobs.filter((c) => c.meshed);
    if (changed.length) this.#meshBatch(changed);
    for (const c of jobs) if (!c.meshed) this.#meshBatch([c]);
  }

  #generateAsync(cx, cz, key) {
    this.genFlight.add(key);
    this.pool.run({ op: 'gen', seed: this.gen.seed, caves:this.gen.version,flora:this.gen.flora,trees:this.gen.trees,land:this.gen.land, cx, cz }).then((r) => {
      this.genMs=r.ms; if (!this.genFlight.delete(key) || this.chunks.has(key)) return;
      // Пока генерировался, игрок ушёл далеко — не нужен
      if (Math.max(Math.abs(cx - this.lastPcx), Math.abs(cz - this.lastPcz)) > this.unloadRadius) return;
      this.#addChunk(cx, cz, r.data, r.maxY);
    }, () => this.genFlight.delete(key)); // воркер отказал — сгенерирует синхронный путь
  }

  // Пачка задач сборки: результаты вставляются все вместе, когда готовы все (без мигания на стыках).
  // Соседи берутся из основного потока (chunkArea) — это быстрое копирование, а воркеру не нужно
  // держать свою копию мира и следить за её изменениями.
  #meshBatch(list) {
    const batch = [];
    let left = list.length;
    for (const c of list) {
      this.dirty.delete(c);
      const v = c.version;
      c.meshing = v;
      this.meshFlight++;
      this.pool.run({ op: 'mesh', cx: c.cx, cz: c.cz, area: chunkArea(this, c), top: meshTop(c) })
        .then((r) => { batch.push([c, r.out, v]); }, () => { if (c.meshed) this.dirty.add(c); })
        .finally(() => {
          if (c.meshing === v) c.meshing = null;
          this.meshFlight--;
          if (--left === 0 && batch.length) this.ready.push(batch);
        });
    }
  }

  // Для оверлея F3: сколько чанков загружено и сколько ждёт генерации и сборки
  queueStats() {
    let gen = this.genFlight.size, mesh = this.dirty.size + this.meshFlight;
    for (const [dx, dz, d] of this.offsets) {
      const key = keyOf(this.lastPcx + dx, this.lastPcz + dz);
      const c = this.chunks.get(key);
      if (!c && !this.genFlight.has(key)) gen++;
      else if (c && d <= this.renderRadius && !c.meshed && c.meshing === null && c.ready) mesh++;
    }
    return { loaded: this.chunks.size, gen, mesh, workers: this.pool?.size ?? 0 };
  }

  // Доля собранных чанков в радиусе r (экран загрузки)
  progressAround(px, pz, r) {
    const pcx = Math.floor(px / CHUNK), pcz = Math.floor(pz / CHUNK);
    let need = 0, done = 0;
    for (let dz = -r; dz <= r; dz++) {
      for (let dx = -r; dx <= r; dx++) {
        if (dx * dx + dz * dz > r * r) continue;
        need++;
        if (this.getChunk(pcx + dx, pcz + dz)?.meshed) done++;
      }
    }
    return need ? done / need : 1;
  }

  // Сгенерированный чанк — в мир; изменения к нему запрашиваются у сервера
  #addChunk(cx, cz, data, maxY) {
    const key = keyOf(cx, cz);
    this.mods.delete(key); // старые сведения о чанке устарели — придут свежие
    // ready — изменения чанка получены от сервера; до этого меш не строим.
    // version — растёт при каждом изменении; meshing — версия, которую сейчас собирает воркер.
    this.chunks.set(key, {
      cx, cz, data, maxY, solid: null, cutout: null, water: null, waterBack: null, meshed: false, ready: !this.onNeed, version: 0, meshing: null,
      links: null, litLow: 0, lo: 99, hi: -1, viewLo: 99, viewHi: -1, // видимость секций (cull)
    });
    this.last = null;
    if (this.onNeed) this.need.push([cx, cz]);
  }

  #neighborsReady(cx, cz) {
    for (let dz = -1; dz <= 1; dz++) {
      for (let dx = -1; dx <= 1; dx++) {
        if (inWorldChunk(cx + dx, cz + dz) && !this.chunks.has(keyOf(cx + dx, cz + dz))) return false;
      }
    }
    return true;
  }

  // Синхронная сборка в основном потоке
  #mesh(c) {
    this.#apply(c, buildChunkGeometry(this, c));
  }

  #apply(c, { solid, cutout, water, light, blockLight, links, litLow }) {
    c.links = links;
    c.litLow = litLow;
    this.stale = true;
    if (light) c.light = light; // уровни небесного света в чанке (игроки, F3)
    c.blockLight = blockLight ?? null; // свет блоков (костры); null — в чанке ничего не светится
    c.solid = this.#replace(c.solid, solid, this.solidMat, c, 0);
    c.cutout = this.#replace(c.cutout, cutout, this.cutoutMat, c, 0);
    c.waterBack = this.#replace(c.waterBack, water, this.waterBackMat, c, 1); // общая геометрия с c.water
    c.water = this.#replace(c.water, water, this.waterMat, c, 2);
    c.meshed = true;
  }

  #replace(mesh, geometry, material, c, order) {
    if (mesh) {
      mesh.geometry.dispose();
      if (!geometry) {
        this.group.remove(mesh);
        return null;
      }
      mesh.geometry = geometry;
      return mesh;
    }
    if (!geometry) return null;
    const m = new THREE.Mesh(geometry, material);
    if (material === this.solidMat || material === this.cutoutMat) m.layers.enable(1); // проход от солнца
    m.position.set(c.cx * CHUNK, 0, c.cz * CHUNK);
    m.renderOrder = order;
    m.matrixAutoUpdate = false;
    m.frustumCulled = false; // что в поле зрения, решает cull
    m.updateMatrix();
    this.group.add(m);
    return m;
  }

  #disposeChunk(c) {
    for (const mesh of [c.solid, c.cutout, c.water, c.waterBack]) {
      if (!mesh) continue;
      mesh.geometry.dispose();
      this.group.remove(mesh);
    }
    c.solid = c.cutout = c.water = c.waterBack = null;
    c.meshed = false;
  }

  #unloadFar(pcx, pcz) {
    for (const [key, c] of this.chunks) {
      if (Math.max(Math.abs(c.cx - pcx), Math.abs(c.cz - pcz)) > this.unloadRadius) {
        this.#disposeChunk(c);
        this.chunks.delete(key);
        this.last = null;
        this.stale = true;
        this.mods.delete(key);
        this.dirty.delete(c);
        this.urgent.delete(c);
      }
    }
  }

  dispose() {
    this.pool?.dispose();
    this.genFlight.clear();
    this.ready = [];
    for (const c of this.chunks.values()) this.#disposeChunk(c);
    this.chunks.clear();
    this.last = null;
    this.group.removeFromParent();
    this.solidMat.dispose();
    this.cutoutMat.dispose();
    this.waterMat.dispose();
    this.waterBackMat.dispose();
  }
}
