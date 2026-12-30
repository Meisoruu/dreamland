import { BLOCK_LIGHT_COLOR, LIGHT } from './config.js';
import { CAMPFIRE_LIT } from './blocks.js';
import { HOME } from './home-models.js';
export const EMIT = new Uint8Array(512);
import {C} from './blocks.js'
EMIT[C.lava]=13;EMIT[C.lava_run]=11;EMIT[C.lava_thin]=9;EMIT[C.magma]=5;EMIT[C.crystal]=EMIT[C.amethyst]=4;
EMIT[C.lava_edge]=9;EMIT[C.lava_falling]=13;
EMIT[CAMPFIRE_LIT] = LIGHT.campfire;
HOME.forEach((h, id) => {
  if (h.torch) EMIT[id] = 12;
});

// Оттенок света источника: огонь — тёплый, лава — краснее, у кристаллов — свой цвет
const TINT = new Map([[C.magma, [1, 0.36, 0.12]], [C.crystal, [0.35, 0.8, 1]], [C.amethyst, [0.72, 0.5, 1]]]);
for (const id of [C.lava, C.lava_run, C.lava_thin, C.lava_edge, C.lava_falling]) TINT.set(id, [1, 0.45, 0.13]);
export const emitColor = (id) => TINT.get(id) ?? BLOCK_LIGHT_COLOR;
