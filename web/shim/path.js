// Заглушка node:path (posix) для веб-версии
const normalize = (p) => {
  const abs = p.startsWith('/');
  const out = [];
  for (const part of p.split('/')) {
    if (!part || part === '.') continue;
    if (part === '..') out.pop();
    else out.push(part);
  }
  return (abs ? '/' : '') + out.join('/') || (abs ? '/' : '.');
};
const path = {
  sep: '/',
  join: (...p) => normalize(p.filter(Boolean).join('/')),
  resolve: (...p) => {
    let r = '';
    for (const part of p) r = part.startsWith('/') ? part : `${r}/${part}`;
    return normalize(r.startsWith('/') ? r : `/${r}`);
  },
  dirname: (p) => normalize(p).replace(/\/[^/]*$/, '') || '/',
  basename: (p, ext) => {
    const b = normalize(p).split('/').pop();
    return ext && b.endsWith(ext) ? b.slice(0, -ext.length) : b;
  },
  extname: (p) => {
    const b = p.split('/').pop();
    const i = b.lastIndexOf('.');
    return i > 0 ? b.slice(i) : '';
  },
};
export default path;
