// Мир на сервере: seed, время суток, изменённые блоки и последние позиции игроков.
// Блок = изменение (если есть) или сгенерированный по seed.
//
// На диске мир — папка:
//   level.json        — seed, время, настройки мира, игроки (позиция, инвентарь, жажда, здоровье) (JSON);
//   r.<rx>.<rz>.bin   — изменения блоков в регионе 32×32 чанка (формат в region.mjs).
// Сохраняются только изменённые регионы. Каждый файл пишется через safe-file.mjs: очередь, атомарная
// запись, повторы, резервные копии .bak1–3, восстановление из копии, «не читается — не перезаписываем».
// Старый формат (один JSON-файл) переводится в папку при первой загрузке, старый файл остаётся рядом.

import fs from 'node:fs';
import path from 'node:path';
import { Generator, blockIndex } from '../game/js/worldgen.js';
import { CHUNK, HEIGHT, WORLD_LIMIT, DAY_LENGTH } from '../game/js/config.js';
import { AIR, BEDROCK, BLOCK_BY_NAME, CAMPFIRE, CAMPFIRE_LIT } from '../game/js/blocks.js';
import { cleanNick } from '../game/js/protocol.js';
import { SafeFile, loadWithRecovery, isBusyError, stamp } from './safe-file.mjs';
import { REGION, REGION_FILE_RE, regionFileName, encodeRegion, decodeRegion } from './region.mjs';
import { normalizeSky } from '../game/js/cloud-field.js';

const LEVEL_FORMAT = 2;      // 1 — старый формат одним файлом
const CACHE_LIMIT = 1024;    // сгенерированных чанков в памяти
// Предел изменённых блоков. Замер: при хранении по чанкам (Map чанк → Map индекс → id) одно изменение
// занимает ~48 байт кучи (раньше, со строковым ключом "x,y,z", ~82). 2 млн изменений ≈ 100 МБ — терпимо
// для игрового компьютера; на диске это ≈ 10 МБ регионов.
export const MAX_MODS = 2_000_000;
const MAX_SAVED_PLAYERS = 1000;
const MAX_HP = 20;
const LEGACY_KEY_RE = /^(-?\d{1,5}),(\d{1,2}),(-?\d{1,5})$/;
// Горение костров хранит сервер только в памяти: горящий костёр в сохранении загружается погасшим
const unlit = (id) => (id === CAMPFIRE_LIT ? CAMPFIRE : id);

// Жажда игрока из сохранения: { th?, ps? } — только конечные числа (пределы проверит сервер); негодное — null
function cleanNeeds(raw) {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return null;
  const out = {};
  if (Number.isFinite(raw.th)) out.th = raw.th;
  if (Number.isFinite(raw.ps)) out.ps = raw.ps;
  return Object.keys(out).length ? out : null;
}

// Числовые ключи без строк: чанк (cx, cz в пределах ±2047) и регион
const chunkKey = (cx, cz) => ((cx + 2048) << 12) | (cz + 2048);
const chunkOf = (ck) => [(ck >> 12) - 2048, (ck & 4095) - 2048];
const regionKey = (rx, rz) => (rx + 128) * 256 + (rz + 128);
const regionOf = (rk) => [Math.floor(rk / 256) - 128, (rk % 256) - 128];
const regionOfChunk = (cx, cz) => regionKey(Math.floor(cx / REGION), Math.floor(cz / REGION));

// Мир не загрузился так, что его нельзя трогать: сервер не запускаем, файлы не перезаписываем
export class WorldLoadError extends Error {
  constructor(message, code) {
    super(message);
    this.code = code;
  }
}

// 24.11.2026 22:30
function formatTime(date) {
  if (!date) return 'время неизвестно';
  const p = (n) => String(n).padStart(2, '0');
  return `${p(date.getDate())}.${p(date.getMonth() + 1)}.${date.getFullYear()} ${p(date.getHours())}:${p(date.getMinutes())}`;
}

// Понятное описание ошибки записи: { reason, advice }
export function describeSaveError(err) {
  const code = err?.code ?? '';
  if (isBusyError(err)) {
    return { reason: `файл занят другой программой или нет прав на запись (${code})`, advice: 'закройте программы, которые могут держать файл (OneDrive, антивирус), или подождите — игра повторяет сохранение каждые 30 секунд.' };
  }
  if (code === 'ENOSPC') return { reason: 'на диске нет места', advice: 'освободите место на диске — игра повторит сохранение через 30 секунд.' };
  if (code === 'EROFS') return { reason: 'диск только для чтения', advice: 'перенесите игру на обычный диск.' };
  return { reason: `${err?.message ?? 'неизвестная ошибка'}`, advice: 'не закрывайте игру, если можно, и проверьте папку с мирами — игра повторит сохранение через 30 секунд.' };
}

const readError = (err, file) => new WorldLoadError(isBusyError(err)
  ? `Файл мира занят другой программой (OneDrive, антивирус). Закройте её или подождите и попробуйте снова. Мир не тронут. Файл: ${file}`
  : `Не удалось прочитать файл мира (${err.code ?? err.message}). Мир не тронут — проверьте файл и попробуйте снова. Файл: ${file}`, err.code);

// Записать мир в папку напрямую (для тестов и подготовки миров). mods: [[x, y, z, 'имя'], …]
export function writeWorldFiles(dir, { seed, time = 30, players = {}, mods = [] }) {
  fs.mkdirSync(dir, { recursive: true });
  const regions = new Map();
  for (const [x, y, z, name] of mods) {
    const cx = x >> 4, cz = z >> 4;
    const rk = regionOfChunk(cx, cz);
    if (!regions.has(rk)) regions.set(rk, []);
    const lcx = cx - Math.floor(cx / REGION) * REGION, lcz = cz - Math.floor(cz / REGION) * REGION;
    regions.get(rk).push([lcz * REGION + lcx, blockIndex(x & 15, y, z & 15), BLOCK_BY_NAME.get(name)]);
  }
  for (const [rk, entries] of regions) {
    const [rx, rz] = regionOf(rk);
    fs.writeFileSync(path.join(dir, regionFileName(rx, rz)), encodeRegion(entries));
  }
  fs.writeFileSync(path.join(dir, 'level.json'), JSON.stringify({ format: LEVEL_FORMAT, seed, time, players }));
}

export class WorldStore {
  // dir — папка мира. options: legacyFile (старый JSON для миграции), log, maxMods,
  // onSaveError(err), onSaveOk(), onSaved(время) — после каждого удачного сохранения, safe (настройки SafeFile), read ({ attempts, delay })
  constructor(dir, options = {}) {
    this.dir = dir;
    this.legacyFile = options.legacyFile ?? null;
    this.log = options.log ?? console.log;
    this.maxMods = options.maxMods ?? MAX_MODS;
    this.onSaveError = options.onSaveError ?? (() => {});
    this.onSaveOk = options.onSaveOk ?? (() => {});
    this.onSaved = options.onSaved ?? (() => {});
    this.safeOptions = { ...options.safe, log: this.log };
    this.readOptions = options.read ?? {};
    this.chunks = new Map();       // ключ чанка → Map(индекс блока → id)
    this.modCount = 0;
    // ник → { x, y, z, inv?, needs?, hp? }: inv — упакованный инвентарь, needs — жажда { th, ps }, hp — здоровье 0–20
    // (в старых сохранениях полей нет — сервер даёт полную шкалу и 20)
    this.players = new Map();
    this.mode = null;              // 'survival' | 'creative'; null — в сохранении нет (сервер подставит свой)
    this.pvp = null;               // бои между игроками разрешены (true/false); null — в сохранении нет (разрешены)
    this.thirst = null;            // жажда в выживании (true/false, команда /thirst); null — в сохранении нет (включена)
    this.firstWood = false;        // в этом мире уже срубили первое дерево (музыка начала игры уже звучала)
    this.cache = new Map();        // ключ чанка → Uint16Array (без изменений)
    this.dirtyRegions = new Set(); // регионы, которые надо записать
    this.levelDirty = false;
    this.regionFiles = new Map();  // ключ региона → SafeFile
    this.saveError = null;         // последняя ошибка сохранения (пока не сохранится успешно)
    this.warnings = [];            // что сказать хосту после загрузки (восстановлен из копии и т. п.)
    this.levelFile = new SafeFile(path.join(dir, 'level.json'), this.safeOptions);

    const level = this.#load();
    this.seed = level?.seed ?? Math.floor(Math.random() * 2 ** 31);
    this.time = level?.time ?? DAY_LENGTH * 0.05; // начинаем утром
    this.day = level?.day ?? 0;                   // номер суток: время мира без скачка через полночь (облака)
    this.sky = normalizeSky(level?.sky);          // ветер и облачность; в старых сохранениях нет — по умолчанию
    if (level?.mode === 'survival' || level?.mode === 'creative') this.mode = level.mode;
    if (typeof level?.pvp === 'boolean') this.pvp = level.pvp;
    if (typeof level?.thirst === 'boolean') this.thirst = level.thirst;
    // Мир, сохранённый до появления музыки начала, в котором уже играли (есть игроки), — начатый: музыка не играет
    if (level) this.firstWood = typeof level.firstWood === 'boolean' ? level.firstWood : level.played;
    this.homeSaved=level?.home;
    this.difficulty=level?.difficulty??'normal';
    this.sheepSaved = level?.sheep ?? null; // овцы (сервер загрузит их сам)
    this.extraLevel = null;                 // () → дополнительные поля level.json (овцы)
    this.loaded = !!level;
    if (!level) this.levelDirty = true; // новый мир сразу запишем, чтобы запомнить seed
    this.gravesSaved = level?.graves; // вещи погибших (graves.mjs)
    this.bonesSaved = level?.bones; // разбитые скелеты шахт (skeletons.mjs); в старых сохранениях нет
    this.farmSaved=level?.farm;this.flora=level?.flora===true;this.caves=!level || level.caves === 3 ? 3 : level.caves === 2 ? 2 : 1;this.trees = !level || level.trees === 2;
    // Земля: 2 — биомы и дикие грядки у воды, 1 — прежняя. Старые миры остаются какими были
    this.land = !level || level.land === 2 ? 2 : 1;
    if (this.land === 2) this.flora = true;
    this.gen = new Generator(this.seed,this.flora,this.caves,this.trees,this.land);
    this.spawn = this.gen.findSpawn();
    if (this.legacyMigrated) this.#finishMigration();
  }

  get dirty() {
    return this.levelDirty || this.dirtyRegions.size > 0;
  }

  // --- Загрузка ---

  #recoveryOptions() {
    return { ...this.readOptions, backups: this.levelFile.backups, renameDelays: this.levelFile.delays };
  }

  #warn(text, detail = '') {
    this.warnings.push(text);
    this.log(detail ? `${text} Причина: ${detail}` : text);
  }

  #load() {
    const levelPath = this.levelFile.file;
    let res;
    try {
      res = loadWithRecovery(levelPath, (text) => this.#parseLevel(text), this.#recoveryOptions());
    } catch (err) {
      this.log(`Мир не загружен (${err.code ?? err.message}): ${levelPath}`);
      throw readError(err, levelPath);
    }

    if (res.status === 'missing') {
      const leftovers = fs.existsSync(this.dir) ? fs.readdirSync(this.dir).filter((f) => !f.endsWith('.tmp') && (REGION_FILE_RE.test(f) || f.startsWith('level.json.'))) : [];
      if (leftovers.length) {
        // Без level.json неизвестен seed: регионы от другого мира смешались бы с новым
        throw new WorldLoadError(`В папке мира нет файла level.json, но есть другие файлы мира (${leftovers.slice(0, 3).join(', ')}). Мир не тронут — верните level.json (например, из level.json.bak1) или перенесите папку. Папка: ${this.dir}`, 'ENOLEVEL');
      }
      if (this.legacyFile && fs.existsSync(this.legacyFile)) return this.#migrate();
      return null;
    }
    if (res.status === 'broken') {
      // seed потерян: весь старый мир откладываем целиком и начинаем новый
      const aside = `${this.dir}.broken-${stamp()}`;
      fs.renameSync(this.dir, aside);
      this.#warn(`Файл мира испорчен, целых резервных копий нет. Начат новый мир; старый отложен в папку ${path.basename(aside)}.`, res.error);
      return null;
    }
    if (res.status === 'ok') this.levelFile.rotateNow(); // копия при каждой загрузке: копии покрывают разные сессии
    else this.#warn(`Файл мира был испорчен. Он восстановлен из резервной копии ${res.from} (сохранена ${formatTime(res.fromTime)}). Испорченный файл отложен как ${res.broken}.`, res.error);

    this.#loadRegions();
    return this.#applyLevel(res.data);
  }

  #parseLevel(text) {
    const data = JSON.parse(text);
    if (!Number.isInteger(data?.seed)) throw new Error('нет seed');
    return data;
  }

  #applyLevel(data) {
    for (const [nick, p] of Object.entries(data.players ?? {})) {
      if (cleanNick(nick) === nick && [p?.x, p?.y, p?.z].every(Number.isFinite)) {
        const needs = cleanNeeds(p.needs);
        this.players.set(nick, {
          x: p.x, y: p.y, z: p.z,
          ...(p.food?{food:p.food}:{}),
          ...(Array.isArray(p.bed)&&p.bed.length===3&&p.bed.every(Number.isSafeInteger)?{bed:p.bed}:{}),
          ...(p.inv && typeof p.inv === 'object' ? { inv: p.inv } : {}),
          ...(needs ? { needs } : {}),
          ...(Number.isInteger(p.hp) && p.hp >= 0 && p.hp <= MAX_HP ? { hp: p.hp } : {}),
        });
      }
    }
    return {
      seed: data.seed,
      time: Number.isFinite(data.time) ? data.time % DAY_LENGTH : undefined,
      day: Number.isInteger(data.day) && data.day >= 0 ? data.day : 0,
      sky: data.sky,
      difficulty:data.difficulty, mode: data.mode,
      pvp: data.pvp,
      thirst: data.thirst,
      firstWood: data.firstWood,
      played: !!data.players && typeof data.players === 'object' && Object.keys(data.players).length > 0, // в мире уже кто-то был
      land:data.land,trees:data.trees,caves:data.caves,farm:data.farm,graves:data.graves,bones:data.bones,flora:data.flora,home:data.home, sheep: data.sheep,
    };
  }

  #loadRegions() {
    let skipped = 0;
    for (const name of fs.readdirSync(this.dir)) {
      const m = REGION_FILE_RE.exec(name);
      if (!m) continue;
      const rx = Number(m[1]), rz = Number(m[2]);
      const file = path.join(this.dir, name);
      let res;
      try {
        res = loadWithRecovery(file, decodeRegion, { ...this.#recoveryOptions(), encoding: null });
      } catch (err) {
        this.log(`Регион не загружен (${err.code ?? err.message}): ${file}`);
        throw readError(err, file);
      }
      if (res.status === 'missing') continue;
      if (res.status === 'broken') {
        this.#warn(`Часть мира (файл ${name}) испорчена, целых резервных копий нет. Постройки в этой части пропали; испорченный файл отложен как ${res.broken}.`, res.error);
        continue;
      }
      if (res.status === 'recovered') {
        this.#warn(`Часть мира (файл ${name}) была испорчена и восстановлена из резервной копии ${res.from} (сохранена ${formatTime(res.fromTime)}).`, res.error);
      } else {
        this.#regionFile(regionKey(rx, rz)).rotateNow();
      }
      let doused = false;
      for (const [chunk, index, id] of res.data) {
        const cx = rx * REGION + (chunk % REGION), cz = rz * REGION + Math.floor(chunk / REGION);
        if (Math.abs(cx * CHUNK) > WORLD_LIMIT + CHUNK || Math.abs(cz * CHUNK) > WORLD_LIMIT + CHUNK || this.modCount >= this.maxMods) {
          skipped++;
          continue;
        }
        if (id === CAMPFIRE_LIT) doused = true;
        this.#put(chunkKey(cx, cz), index, unlit(id));
      }
      if (doused) this.dirtyRegions.add(regionKey(rx, rz)); // погасшие костры — и на диск
    }
    if (skipped) this.log(`При загрузке мира пропущено изменений: ${skipped}`);
  }

  // Старый формат: один JSON { seed, time, mods: { "x,y,z": "имя" }, players }
  #migrate() {
    const file = this.legacyFile;
    let res;
    try {
      res = loadWithRecovery(file, (text) => this.#parseLevel(text), this.#recoveryOptions());
    } catch (err) {
      throw readError(err, file);
    }
    if (res.status === 'broken') {
      this.#warn(`Файл мира испорчен, целых резервных копий нет. Начат новый мир; старый файл отложен как ${res.broken}.`, res.error);
      return null;
    }
    if (res.status === 'recovered') {
      this.#warn(`Файл мира был испорчен. Он восстановлен из резервной копии ${res.from} (сохранена ${formatTime(res.fromTime)}). Испорченный файл отложен как ${res.broken}.`, res.error);
    }
    let skipped = 0;
    for (const [key, name] of Object.entries(res.data.mods ?? {})) {
      const m = LEGACY_KEY_RE.exec(key);
      const id = BLOCK_BY_NAME.get(name);
      const [x, y, z] = m ? [+m[1], +m[2], +m[3]] : [];
      if (!m || id === undefined || id === BEDROCK || Math.abs(x) > WORLD_LIMIT || Math.abs(z) > WORLD_LIMIT || y < 1 || y >= HEIGHT || this.modCount >= this.maxMods) {
        skipped++;
        continue;
      }
      this.#put(chunkKey(x >> 4, z >> 4), blockIndex(x & 15, y, z & 15), unlit(id));
    }
    if (skipped) this.log(`При переводе мира в новый формат пропущено записей: ${skipped}`);
    this.legacyMigrated = true;
    return this.#applyLevel(res.data);
  }

  // Мир из старого файла записан в папку — только после этого старый файл переименовываем (не удаляем)
  #finishMigration() {
    for (const ck of this.chunks.keys()) this.dirtyRegions.add(regionOfChunk(...chunkOf(ck)));
    this.levelDirty = true;
    if (!this.saveSync()) {
      throw new WorldLoadError(`Не удалось записать мир в новом формате (${this.saveError?.code ?? this.saveError?.message}). Старый файл не тронут: ${this.legacyFile}`, this.saveError?.code);
    }
    let target = this.legacyFile.replace(/\.json$/i, '') + '.old-format.json';
    if (fs.existsSync(target)) target = this.legacyFile.replace(/\.json$/i, '') + `.old-format-${stamp()}.json`;
    try {
      fs.renameSync(this.legacyFile, target);
      this.log(`Мир переведён в новый формат (${this.modCount} изменений) → ${this.dir}; старый файл сохранён как ${path.basename(target)}`);
    } catch (err) {
      this.log(`Мир переведён в новый формат, но старый файл не удалось переименовать (${err.code}): ${this.legacyFile}`);
    }
  }

  // --- Блоки ---

  // Сгенерированный чанк (без изменений), с ограниченным кэшем
  chunk(cx, cz) {
    const key = chunkKey(cx, cz);
    let data = this.cache.get(key);
    if (data) {
      this.cache.delete(key); // освежаем порядок (LRU)
      this.cache.set(key, data);
      return data;
    }
    data = this.gen.generateChunk(cx, cz).data;
    this.cache.set(key, data);
    if (this.cache.size > CACHE_LIMIT) this.cache.delete(this.cache.keys().next().value);
    return data;
  }

  isChunkLoaded(cx, cz) {
    return this.cache.has(chunkKey(cx, cz));
  }

  // Read without generating a chunk or changing the LRU order. Undefined means the chunk is unloaded.
  getLoaded(x, y, z) {
    if (y < 0) return BEDROCK;
    if (y >= HEIGHT) return AIR;
    const ck = chunkKey(x >> 4, z >> 4), index = blockIndex(x & 15, y, z & 15);
    const mod = this.chunks.get(ck)?.get(index);
    if (mod !== undefined) return mod;
    const data = this.cache.get(ck);
    return data ? data[index] : undefined;
  }

  #generated(x, y, z) {
    return this.chunk(x >> 4, z >> 4)[blockIndex(x & 15, y, z & 15)];
  }

  #put(ck, index, id) {
    let m = this.chunks.get(ck);
    if (!m) this.chunks.set(ck, (m = new Map()));
    if (!m.has(index)) this.modCount++;
    m.set(index, id);
  }

  get(x, y, z) {
    if (y < 0) return BEDROCK;
    if (y >= HEIGHT) return AIR;
    const mod = this.chunks.get(chunkKey(x >> 4, z >> 4))?.get(blockIndex(x & 15, y, z & 15));
    return mod !== undefined ? mod : this.#generated(x, y, z);
  }

  // Блок поставлен или изменён в игре (не такой, каким его создал генератор)
  changed(x, y, z) {
    return this.#has(x, y, z);
  }

  #has(x, y, z) {
    return this.chunks.get(chunkKey(x >> 4, z >> 4))?.has(blockIndex(x & 15, y, z & 15)) ?? false;
  }

  // Записать блок. true — теперь в клетке id; false — не записан (достигнут предел изменений).
  // Блок, совпавший со сгенерированным, хранить не нужно — запись удаляется.
  set(x, y, z, id, { simulation = false } = {}) {
    if (y < 0 || y >= HEIGHT) return false;
    const cx = x >> 4, cz = z >> 4;
    const ck = chunkKey(cx, cz), index = blockIndex(x & 15, y, z & 15);
    const m = this.chunks.get(ck);
    const generated = this.#generated(x, y, z);
    const before = m?.get(index) ?? generated;
    if (id === generated) {
      if (m?.delete(index)) {
        this.modCount--;
        if (!m.size) this.chunks.delete(ck);
        this.dirtyRegions.add(regionOfChunk(cx, cz));
      }
    } else {
      if (m?.get(index) === id) return true;
      if (!simulation && !m?.has(index) && this.modCount >= this.maxMods) return false;
      this.#put(ck, index, id);
      this.dirtyRegions.add(regionOfChunk(cx, cz));
    }
    if (before !== id) this.onChange?.(x, y, z, before, id); // например, карта построек для облаков
    return true;
  }

  // Несколько изменений разом: либо все, либо ни одного. list: [[x, y, z, id], …]
  // Освобождённые записи учитываются: песок, упавший из изменённой клетки в новую, места не прибавляет.
  setMany(list) {
    const fresh = new Set(), freed = new Set(), frees = [], rest = [];
    for (const e of list) {
      const [x, y, z, id] = e;
      const key = `${x},${y},${z}`;
      if (id === this.#generated(x, y, z)) {
        if (this.#has(x, y, z)) freed.add(key);
        frees.push(e);
      } else {
        if (!this.#has(x, y, z)) fresh.add(key);
        rest.push(e);
      }
    }
    if (this.modCount + fresh.size - freed.size > this.maxMods) return false;
    for (const [x, y, z, id] of [...frees, ...rest]) this.set(x, y, z, id); // сначала освобождаем
    return true;
  }

  // Изменения одного чанка для клиента: плоский массив [индекс, id, индекс, id, …]
  chunkMods(cx, cz) {
    const m = this.chunks.get(chunkKey(cx, cz));
    if (!m) return [];
    const out = new Array(m.size * 2);
    let i = 0;
    for (const [index, id] of m) {
      out[i++] = index;
      out[i++] = id;
    }
    return out;
  }

  // Ход времени мира; полночь — следующие сутки
  advanceTime(dt) {
    this.time += dt;
    while (this.time >= DAY_LENGTH) {
      this.time -= DAY_LENGTH;
      this.day++;
    }
  }

  // inv — упакованный инвентарь (packInventory) или null; extra — { needs: { th, ps }, hp } или null
  rememberPlayer(nick, pos, inv = null, extra = null) {
    this.players.delete(nick);
    this.players.set(nick, {
      x: Math.round(pos.x * 100) / 100, y: Math.round(pos.y * 100) / 100, z: Math.round(pos.z * 100) / 100,
      ...(inv ? { inv } : {}),
      ...(pos.food?{food:[...pos.food]}:{}),
      ...(pos.bed?{bed:pos.bed}:{}),
      ...(extra?.needs ? { needs: extra.needs } : {}),
      ...(Number.isInteger(extra?.hp) ? { hp: extra.hp } : {}),
    });
    if (this.players.size > MAX_SAVED_PLAYERS) this.players.delete(this.players.keys().next().value);
    this.levelDirty = true;
  }

  // --- Сохранение ---

  #regionFile(rk) {
    let f = this.regionFiles.get(rk);
    if (!f) {
      const [rx, rz] = regionOf(rk);
      f = new SafeFile(path.join(this.dir, regionFileName(rx, rz)), this.safeOptions);
      this.regionFiles.set(rk, f);
    }
    return f;
  }

  // Все изменения региона → Buffer
  #encodeRegion(rk) {
    const [rx, rz] = regionOf(rk);
    const entries = [];
    for (let lcz = 0; lcz < REGION; lcz++) {
      for (let lcx = 0; lcx < REGION; lcx++) {
        const m = this.chunks.get(chunkKey(rx * REGION + lcx, rz * REGION + lcz));
        if (!m) continue;
        const chunk = lcz * REGION + lcx;
        for (const [index, id] of m) entries.push([chunk, index, id]);
      }
    }
    return encodeRegion(entries);
  }

  #levelJson() {
    return JSON.stringify({
      format: LEVEL_FORMAT, seed: this.seed, land:this.land, trees:this.trees ? 2 : 1, caves:this.caves, flora:this.flora, time: Math.round(this.time * 10) / 10, day: this.day, sky: this.sky,
      difficulty:this.difficulty,
      ...(this.mode ? { mode: this.mode } : {}),
      ...(typeof this.pvp === 'boolean' ? { pvp: this.pvp } : {}),
      ...(typeof this.thirst === 'boolean' ? { thirst: this.thirst } : {}),
      firstWood: this.firstWood,
      ...(this.extraLevel ? this.extraLevel() : {}),
      players: Object.fromEntries(this.players),
    });
  }

  #saved() {
    this.onSaved(Date.now());
    if (!this.saveError) return;
    this.saveError = null;
    this.log('Мир снова сохраняется');
    this.onSaveOk();
  }

  #failed(err) {
    this.log(`Не удалось сохранить мир: ${err.message}`);
    // Та же ошибка — тот же код (в тексте бывает случайное имя временного файла)
    const prev = this.saveError;
    const repeat = !!prev && (err.code ? prev.code === err.code : prev.message === err.message);
    this.saveError = err;
    if (!repeat) this.onSaveError(err); // о той же ошибке не напоминаем каждые 30 с
  }

  // Фоновое сохранение (по таймеру): изменённые регионы по одному, потом level.json.
  // Между файлами event loop свободен — сервер не замирает. Одновременно идёт не больше одного такого
  // сохранения (повторный вызов ждёт текущее); close() дожидается его целиком.
  save() {
    this.saving ??= this.#saveLoop().finally(() => { this.saving = null; });
    return this.saving;
  }

  async #saveLoop() {
    if (!this.dirty) return true;
    this.levelDirty = false;
    let ok = true, error = null;
    for (const rk of [...this.dirtyRegions]) {
      // Отметку снимаем прямо перед записью региона: если тем временем пройдёт срочное синхронное
      // сохранение, оно запишет все ещё не записанные регионы (а этот цикл их пропустит)
      if (!this.dirtyRegions.delete(rk)) continue;
      try {
        await this.#regionFile(rk).write(this.#encodeRegion(rk));
      } catch (err) {
        ok = false;
        error ??= err;
        this.dirtyRegions.add(rk);
      }
    }
    try {
      await this.levelFile.write(this.#levelJson());
    } catch (err) {
      ok = false;
      error ??= err;
      this.levelDirty = true;
    }
    if (ok) this.#saved();
    else this.#failed(error);
    return ok;
  }

  // Синхронное сохранение: при выходе, сбое и выключении компьютера. true — мир на диске.
  saveSync() {
    if (!this.dirty) return true;
    let error = null;
    for (const rk of [...this.dirtyRegions]) {
      try {
        this.#regionFile(rk).writeSync(this.#encodeRegion(rk));
        this.dirtyRegions.delete(rk);
      } catch (err) {
        error ??= err;
      }
    }
    try {
      this.levelFile.writeSync(this.#levelJson());
      this.levelDirty = false;
    } catch (err) {
      error ??= err;
    }
    if (error) {
      this.#failed(error);
      return false;
    }
    this.#saved();
    return true;
  }

  // Остановка: дождаться идущего фонового сохранения (всех его регионов) и записать последнее состояние
  async close() {
    await this.saving;
    this.levelDirty = true; // время и состояние неба — на момент остановки (облака продолжатся без скачка)
    await Promise.all([this.levelFile.idle(), ...[...this.regionFiles.values()].map((f) => f.idle())]);
    return this.saveSync();
  }
}
