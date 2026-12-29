// Скин Minecraft: проверка файла PNG 64×64 до того, как его кто-то раскодирует. Общее для клиента, сервера
// и главного процесса. По сети скин идёт строкой base64.

export const SKIN_MAX_BYTES = 24 * 1024;
export const SKIN_MAX_CHARS = Math.ceil(SKIN_MAX_BYTES / 3) * 4;
const HEAD = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, 0x49, 0x48, 0x44, 0x52]; // подпись PNG и начало IHDR

// Размер картинки из заголовка PNG или null, если это не PNG
export function pngSize(bytes) {
  if (!bytes || bytes.length < 24 || HEAD.some((b, i) => bytes[i] !== b)) return null;
  const at = (i) => bytes[i] * 0x1000000 + (bytes[i + 1] << 16) + (bytes[i + 2] << 8) + bytes[i + 3];
  return { w: at(16), h: at(20) };
}

// Строка base64 с PNG 64×64 → та же строка; всё остальное → null
export function cleanSkin(text) {
  if (typeof text !== 'string' || text.length > SKIN_MAX_CHARS || text.length < 64 || text.length % 4) return null;
  if (!/^[A-Za-z0-9+/]+={0,2}$/.test(text)) return null;
  const size = pngSize(Uint8Array.from(atob(text.slice(0, 32)), (ch) => ch.charCodeAt(0)));
  return size?.w === 64 && size.h === 64 ? text : null;
}

// Тонкие руки («Алекс»): у таких скинов два крайних столбца правой руки пустые. data — RGBA 64×64
export function isSlim(data) {
  for (let y = 20; y < 32; y++) for (const x of [54, 55]) if (data[(y * 64 + x) * 4 + 3] > 0) return false;
  return true;
}
