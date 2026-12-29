// Заглушка node:crypto: случайные байты и сравнение (ключи возвращения, имена временных файлов)
const crypto = {
  randomBytes: (n) => Buffer.from(globalThis.crypto.getRandomValues(new Uint8Array(n))),
  timingSafeEqual: (a, b) => {
    if (a.length !== b.length) throw new Error('разная длина');
    let d = 0;
    for (let i = 0; i < a.length; i++) d |= a[i] ^ b[i];
    return d === 0;
  },
};
export default crypto;
