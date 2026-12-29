// Файл региона: изменения блоков в квадрате 32×32 чанка. Двоичный формат, версия 1:
//   0   4 байта  "KBRG"
//   4   1        версия формата (1)
//   5   1        P — сколько названий блоков в палитре
//   6   4        N — сколько записей (uint32 LE)
//   10  …        палитра: P раз [длина (1 байт), название в UTF-8]
//   …   N × 5    записи: чанк в регионе (uint16 LE: lcz * 32 + lcx), индекс блока в чанке (uint16 LE), номер в палитре (1 байт)
//   …   4        CRC32 всего, что выше (uint32 LE)
// Блоки хранятся по названиям (через палитру), а не по номерам: номера в blocks.js можно менять без потери миров.
// Длина и CRC32 проверяются при чтении — битый файл обнаруживается, а не загружается молча.

import { BLOCKS, BLOCK_BY_NAME, BEDROCK, AIR } from '../game/js/blocks.js';
import { CHUNK, HEIGHT } from '../game/js/config.js';

export const REGION = 32; // чанков по стороне региона
const MAGIC = 'KBRG';
const VERSION = 1;
const BLOCKS_PER_CHUNK = CHUNK * CHUNK * HEIGHT;
// Блоки, которых в игре больше нет: в старых сохранениях на их месте — воздух
const REMOVED = new Set(['cap', 'ruby_cap', 'stem', 'crown', 'stalagmite', 'stalactite', 'dripstone', 'mycelium']);
export const REGION_FILE_RE = /^r\.(-?\d{1,4})\.(-?\d{1,4})\.bin$/;
export const regionFileName = (rx, rz) => `r.${rx}.${rz}.bin`;

// CRC-32 (IEEE), таблица считается один раз
const CRC_TABLE = (() => {
  const t = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    t[n] = c >>> 0;
  }
  return t;
})();

export function crc32(buf, end = buf.length) {
  let c = 0xffffffff;
  for (let i = 0; i < end; i++) c = CRC_TABLE[(c ^ buf[i]) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

// entries: [[чанк в регионе (0…1023), индекс блока, id блока], …] → Buffer
export function encodeRegion(entries) {
  const palette = [], paletteIndex = new Map();
  for (const [, , id] of entries) {
    if (!paletteIndex.has(id)) {
      paletteIndex.set(id, palette.length);
      palette.push(Buffer.from(BLOCKS[id].name, 'utf8'));
    }
  }
  const wide=palette.length>255;
  const paletteBytes = palette.reduce((n, b) => n + 1 + b.length, 0);
  const size = (wide?12:10) + paletteBytes + entries.length * (wide?6:5) + 4;
  const buf = Buffer.allocUnsafe(size);
  buf.write(MAGIC, 0, 'latin1');
  buf[4] = wide?2:VERSION;
  buf[5] = palette.length;
  buf.writeUInt32LE(entries.length, 6);
  let o = 10;
  if(wide){buf.writeUInt16LE(palette.length,o);o+=2}
  for (const name of palette) {
    buf[o++] = name.length;
    name.copy(buf, o);
    o += name.length;
  }
  for (const [chunk, index, id] of entries) {
    buf.writeUInt16LE(chunk, o);
    buf.writeUInt16LE(index, o + 2);
    if(wide)buf.writeUInt16LE(paletteIndex.get(id),o+4);else buf[o + 4] = paletteIndex.get(id);
    o += wide?6:5;
  }
  buf.writeUInt32LE(crc32(buf, o), o);
  return buf;
}

// Buffer → [[чанк в регионе, индекс блока, id блока], …]; негодный файл — исключение с понятной причиной
export function decodeRegion(buf) {
  if (!Buffer.isBuffer(buf) || buf.length < 14) throw new Error('файл региона слишком короткий');
  if (buf.toString('latin1', 0, 4) !== MAGIC) throw new Error('это не файл региона');
  const wide=buf[4]===2; if (!wide&&buf[4] !== VERSION) throw new Error(`неизвестная версия формата региона: ${buf[4]}`);
  const end = buf.length - 4;
  if (crc32(buf, end) !== buf.readUInt32LE(end)) throw new Error('контрольная сумма не сходится (файл повреждён)');
  const p = wide?buf.readUInt16LE(10):buf[5], n = buf.readUInt32LE(6);
  let o = 10;
  if(wide)o+=2;const ids = [];
  for (let i = 0; i < p; i++) {
    if (o >= end) throw new Error('обрыв в палитре');
    const len = buf[o++];
    const name = buf.toString('utf8', o, o + len);
    o += len;
    const id = REMOVED.has(name) ? AIR : BLOCK_BY_NAME.get(name);
    if (id === undefined || id === BEDROCK) throw new Error(`неизвестный блок в регионе: ${name}`);
    ids.push(id);
  }
  if (o + n * (wide?6:5) !== end) throw new Error('длина файла не совпадает с числом записей');
  const out = new Array(n);
  for (let i = 0; i < n; i++, o += wide?6:5) {
    const chunk = buf.readUInt16LE(o), index = buf.readUInt16LE(o + 2), pi = wide?buf.readUInt16LE(o+4):buf[o + 4];
    if (chunk >= REGION * REGION || index >= BLOCKS_PER_CHUNK || pi >= ids.length || (index >> 8) === 0) {
      throw new Error('запись вне допустимых границ');
    }
    out[i] = [chunk, index, ids[pi]];
  }
  return out;
}
