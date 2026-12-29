// Размеры текстурного атласа. Отдельный файл без three.js: его читает и воркер сборки чанков.
export const TILE_PX = 16;
export const ATLAS_COLS = 8;
export const ATLAS_ROWS = 32; // 256 мест: больше не даст TILE_OF (номер плитки — байт). Порядок в blocks.js
