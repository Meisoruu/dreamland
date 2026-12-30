export function farmIcon(ctx, id, color) {
  const box = (x, y, w, h, c) => {
    ctx.fillStyle = c;
    ctx.fillRect(x, y, w, h);
  };
  const seed = id === 'seeds' || id === 'tomato_seed';
  const shade = '#462a25',
    light = '#ffdfa4',
    leaf = '#70ac39';
  const blob = (x, y, r, h, c) => {
    for (let j = -h; j <= h; j++) {
      let w = Math.round(r * Math.sqrt(1 - (j / (h + 0.35)) ** 2));
      box(x - w, y + j, 2 * w + 1, 1, c);
    }
  };
  if (['bucket', 'milk','iron_bucket','lava_bucket', 'water_bucket'].includes(id)) {
    box(4, 1, 8, 1, shade);
    box(3, 2, 1, 5, shade);
    box(12, 2, 1, 5, shade);
    box(2, 5, 12, 6, shade);
    box(3, 7, 10, 8, shade);
    for (let x = 3; x < 13; x++) box(x, 7, 1, 7, id==='iron_bucket'||id==='lava_bucket'?(x%3?'#acb6c1':'#666979'):x % 3 ? '#ac6838' : '#7c422c');
    box(3, 5, 10, 2, color);
    for (const y of [7, 12]) box(2, y, 12, 1, '#b6a392');
    box(4, 5, 4, 1, light);
    return;
  }
  if (seed || id === 'berries' || id === 'fertilizer') {
    for (const [x, y] of [
      [7, 5],
      [4, 9],
      [10, 8],
      [12, 12],
      [7, 12],
    ]) {
      blob(x, y, 2, 2, shade);
      blob(x, y - 1, 2, 1, color);
      box(x - 1, y - 2, 1, 1, light);
    }
    return;
  }
  if (['carrot', 'wheat', 'feather'].includes(id)) {
    for (let j = 0; j < 11; j++) {
      let r = id === 'carrot' ? Math.floor(j / 4) : j > 2 && j < 10 ? 2 : 0;
      box(2 + j, 14 - j - r, 2, 2 * r + 2, shade);
      box(2 + j, 13 - j - r, 1, 2 * r + 2, color);
      if (j % 2) box(2 + j, 13 - j - r, 1, 2, light);
    }
    if (id === 'carrot') {
      box(10, 1, 2, 4, leaf);
      box(12, 2, 3, 2, leaf);
    }
    return;
  }
  const fruit = ['apple', 'tomato'].includes(id),
    egg = id === 'egg',
    dish = ['soup', 'salad', 'pie'].includes(id);
  const h = egg ? 6 : fruit ? 5 : dish ? 3 : 4;
  blob(8, 9, egg ? 5 : 7, h + 1, shade);
  blob(8, 8, egg ? 4 : 6, h, color);
  box(5, 6, 2, 2, light);
  box(7, 5, 2, 1, light);
  if (dish) {
    box(2, 10, 13, 2, '#ca8c4c');
    box(4, 12, 9, 2, shade);
    for (let i = 3; i <= 12; i += 3) box(i, 6 + (i % 2), 2, 3, id === 'pie' ? light : i % 2 ? '#ce432c' : leaf);
  }
  if (fruit) {
    box(8, 1, 1, 4, shade);
    box(5, 2, 3, 2, leaf);
    box(9, 3, 3, 1, leaf);
  }
  if (id === 'fried_egg') blob(9, 8, 3, 3, '#ffb72d');
  if (id === 'bread' || id === 'baked_potato') for (let i = 4; i <= 10; i += 3) box(i, 5, 1, 4, light);
  if (/mutton|chicken/.test(id)) {
    box(1, 12, 5, 2, '#ece5ca');
    box(1, 11, 2, 4, '#ece5ca');
  }
  if (id.endsWith('beef')) blob(11, 9, 1, 1, light);
  if (id === 'leather') for (const x of [2, 12]) for (const y of [3, 11]) box(x, y, 2, 4, color);
}
