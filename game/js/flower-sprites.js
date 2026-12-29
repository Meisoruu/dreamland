// Pixel silhouettes, top to bottom. Transparent margins keep the stem centred.
const heads = {
  daisy: ['..ww.ww..', '..pwwwp..', 'wwwwywwww', 'ppwyyywpp', '.wwyoyww.', '..wwpww..', '..pp.pp..'],
  poppy: ['.rr...rr.', 'rllrrrllr', 'rllrdrllr', '.rrrdrrr.', '.drrkrrd.', '..ddkdd..'],
  cornflower: ['.b..b..b.', '.cb.b.bc.', 'bbbcBcbbb', '.cBBBBBc.', '..bBKBb..', '...cBc...'],
  sunflower: [
    '...yyy...',
    '..yyoyy..',
    '.yykkkyy.',
    'yykakakyy',
    'yokkkkkoy',
    'yykkakkyy',
    '.oykkkyo.',
    '..oyyyo..',
    '...ooo...',
  ],
};
const ink = {
  w: 0xfffbea,
  p: 0xd9dbe1,
  y: 0xffd634,
  o: 0xee8d16,
  k: 0x50301e,
  a: 0x96632d,
  r: 0xe52b31,
  l: 0xff5941,
  d: 0xa41527,
  b: 0x548bff,
  c: 0x3758b8,
  B: 0x3045ad,
  K: 0x19204b,
  g: 0x538d2b,
  G: 0x356823,
  s: 0x93bf40,
};
function flower(name, small) {
  const head = heads[name],
    height = small ? 10 : name === 'sunflower' ? 16 : name === 'poppy' ? 12 : 11;
  const rows = small ? 5 : head.length,
    width = small ? 7 : 9;
  return (x, y) => {
    const h = 15 - y,
      u = x - 8;
    let key;
    if (h >= height - rows && h < height && Math.abs(u) <= width >> 1) {
      key = head[Math.floor(((height - 1 - h) * head.length) / rows)][Math.floor(((u + (width >> 1)) * 9) / width)];
    } else if (h < height - rows) {
      if (u === 0) key = h % 3 ? 'g' : 'G';
      if (name === 'sunflower' && u === -1) key = 'G';
      const reach = small ? 2 : 3;
      const v = h - (u > 0 ? 1 : 0) - Math.floor(Math.abs(u) * 0.6);
      if (u && Math.abs(u) <= reach && v >= 0 && v <= 1) key = v ? 's' : 'g';
    }
    const rgb = ink[key];
    return rgb ? [rgb >> 16, (rgb >> 8) & 255, rgb & 255, 255] : [0, 0, 0, 0];
  };
}
export const flowerPainters = {};
for (const name of Object.keys(heads)) {
  flowerPainters['bloom_' + name] = () => flower(name, false);
  flowerPainters['pot_' + name] = () => flower(name, true);
}

// Луговые растения. Строки идут от верхушки к земле, нижняя строка совпадает с основанием блока.
const foliage = {
  tuft: [
    '.........l......',
    '....l....s..l...',
    '.l..s..l.sg.s..l',
    '..s.sg.s.g.gs.s.',
    'l.gs.gsggg.gs.g.',
    '.s.gggGgGggggg.s',
    '..gGGGGGGGGGGgg.',
  ],
  rush: [
    '.......l........',
    '.......l...l....',
    '...l...s...s....',
    '...s...s..gs..l.',
    '.l.sg..sg.g...s.',
    '.s..g.lgg.g..gs.',
    '..s.gs.sggg.sgl.',
    'l.sg.gs.ggg.g.s.',
    '.sgg.gsgggGggs..',
    '..gGggggGgGggg.s',
    '...gGGgGGGGGggg.',
    '....GGGGGGGGG...',
  ],
  foxtail: [
    '.........y......',
    '....y...yy......',
    '...yy...yo...y..',
    '...oy...o...yy..',
    '...o....s...oy..',
    '...s....s...o...',
    '...s..l.g..s....',
    '.l.g..s.g..s..l.',
    '..sg..sgg..g.s..',
    'l.ggs..gg.sgsg..',
    '.sgggs.gggggg..l',
    '..gGggsgGggg.gs.',
    '...gGGggGGGggg..',
    '....GGGGGGGGG...',
  ],
  heather: [
    '......p.........',
    '.....pv...p.....',
    '...p.vp..pv.....',
    '..pv.v...vp..p..',
    '..vp.g...v..pv..',
    '..v..g...g..v...',
    '..g.lg.l.g.sg...',
    '.sg.ggs.sggg.l..',
    '..ggGggggGggs...',
    '...GGGGGGGGg....',
  ],
  buttercup: [
    '..........y.....',
    '...y.....yyy....',
    '..yyy.....o..y..',
    '...o..l...g.yyy.',
    '.l.g..s..sg..o..',
    '..sgg.sg.gg.gs..',
    '...ggggggGggg.l.',
    '..sGGGGGGGGGgg..',
  ],
  fern: [
    '.......s........',
    '......sgs.......',
    '...s...g..s.....',
    '...gs.sgs.gs....',
    '..s.gg.g.gg.s...',
    'ls.gsgsgsgsg.sl.',
    '.gs.ggggggg.sg..',
    's.gsgGgGgGgsg.s.',
    '.ggggGGGGGgggg..',
    '..gGGGGGGGGGg...',
  ],
  bush: [
    '......ss..s.....',
    '...ss.sggsgs....',
    '..sgggggGggssl..',
    '.sggrrGggsgggs..',
    '.ggGdrgggGrrggs.',
    'sgggGggssgdrgGg.',
    '.gssggggggGgggs.',
    '.ggrrGggGggssgg.',
    '..GdrggGgrrggG..',
    '...GGGggGddGG...',
    '.....GGGGGG.....',
  ],
};
const leaves = { l:0xc0e65a, s:0x94cd38, g:0x61a52d, G:0x36772a, y:0xffcd4d, o:0xd97e24,
  p:0xdba4ff, v:0x9954d7, r:0xff5452, d:0xad2039 };
for (const [name, rows] of Object.entries(foliage)) {
  const palette = ['fern','bush'].includes(name)
    ? {...leaves, l:0x9fd75c, s:0x69bb46, g:0x388b37, G:0x215b2c} : leaves;
  flowerPainters['wild_' + name] = () => (x, y) => {
    const rgb = palette[rows[y + rows.length - 16]?.[x]];
    return rgb ? [rgb >> 16, (rgb >> 8) & 255, rgb & 255, 255] : [0, 0, 0, 0];
  };
}

// Неподвижные детали лесной подстилки.
const groundColors = {
  a:0x493020, b:0x794829, c:0xb67b42, e:0xf2cb83,
  S:0x31602c, m:0x47812c, M:0x71a82c, h:0xa1c643,
};
const groundArt = {
  twig: [
    '................',
    '..........c.....',
    '.........cb.....',
    '.........ba.....',
    '....e...cb......',
    '....bc..ba......',
    '.....bcbc.......',
    '......cba..cbe..',
    '......bcbbcaa...',
    '.....cb.aa......',
    '.....ba.........',
    '....cb..........',
    '...cba..........',
    '..eb.a..........',
    '..a.............',
    '................',
  ],
  moss: [
    '.......M........',
    '....MM.....hM...',
    '...hMMm..MMMm...',
    '..MMmmmhMMmm....',
    '....mmMMmmM....M',
    '.M..SmMmhMMm..Mm',
    '..hMMmmMMmMMmmS.',
    '.MMmmSMmMmmSS...',
    '..SmMmMhMmM..h..',
    '...mmMMmMmm.MMm.',
    '.hMmSmMmSmhMMm..',
    '.Mmm..mm..MMm...',
    '..S..MmS...m....',
    '.....S...hM.....',
    '...M.....m......',
    '................',
  ],
};
for (const [name, rows] of Object.entries(groundArt)) {
  flowerPainters[name] = () => (x,y) => {
    const rgb = groundColors[rows[y + rows.length - 16]?.[x]];
    return rgb ? [rgb >> 16, (rgb >> 8) & 255, rgb & 255, 255] : [0,0,0,0];
  };
}
