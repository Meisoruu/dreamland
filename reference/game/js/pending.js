// Свои изменения блоков, которые сервер ещё не подтвердил.
// Клиент показывает их сразу; ответ сервера (block) по этой клетке снимает ожидание.
// Если связь оборвалась раньше — при переподключении клетки возвращаются к тому, что было до изменения.

const key = (x, y, z) => `${x},${y},${z}`;

export class PendingBlocks {
  constructor() {
    this.map = new Map(); // "x,y,z" → блок до первого неподтверждённого изменения
  }

  get size() {
    return this.map.size;
  }

  // Перед своим изменением: запомнить, что было в клетке (если уже ждём ответа — оставить самое раннее)
  mark(world, x, y, z) {
    const k = key(x, y, z);
    if (!this.map.has(k)) this.map.set(k, world.getBlock(x, y, z));
  }

  has(x, y, z) {
    return this.map.has(key(x, y, z));
  }

  // Сервер прислал состояние клетки — ждать больше нечего
  confirm(x, y, z) {
    this.map.delete(key(x, y, z));
  }

  // Вернуть все неподтверждённые клетки к прежнему виду
  revert(world) {
    for (const [k, prev] of this.map) {
      if (prev < 0) continue; // чанк тогда не был загружен — возвращать нечего
      const [x, y, z] = k.split(',').map(Number);
      world.setBlock(x, y, z, prev);
    }
    this.map.clear();
  }
}
