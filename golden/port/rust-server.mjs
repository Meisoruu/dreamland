// Новый сервер под видом прежнего класса GameServer: старые проверки, которым хватает порта, идут как есть.
// Мир для вопросов «что в этой клетке» — свой: прочитан из той же папки, дальше меняется по сообщениям, которые видят боты.
import crypto from 'node:crypto';
import { spawn, spawnSync } from 'node:child_process';
import { WorldStore } from '../server/world-store.mjs';
import { BLOCKS } from '../game/js/blocks.js';

const ID = new Map(BLOCKS.flatMap((b, i) => (b ? [[b.name, i]] : [])));
let world = null;
// Сообщение, которое увидел бот
export function seen(m) {
  const put = (x, y, z, id) => WorldStore.prototype.set.call(world, x, y, z, id, true);
  if (!world) return;
  if (m.type === 'block') put(m.x, m.y, m.z, ID.get(m.b));
  if (m.type === 'blocks') for (let i = 0; i < m.list.length; i += 4) put(...m.list.slice(i, i + 4));
  if (m.type === 'fall') { put(m.x, m.y, m.z, ID.get(m.o)); put(m.x, m.to, m.z, ID.get(m.b)); }
}

const EXE = process.env.DREAMLAND_SERVER;

export class GameServer {
  constructor(opts) {
    this.opts = opts;
    this.world = new WorldStore(opts.worldDir, { legacyFile: opts.legacyFile, log: () => {}, maxMods: opts.maxMods });
    if (!this.world.loaded) { // новый мир создаёт новая игра: открыла и закрыла
      const mode = opts.defaultMode === 'creative' ? ['--creative'] : [];
      const made = spawnSync(EXE, ['--world', opts.worldDir, '--port', '0', ...mode], { input: 'stop\n', windowsHide: true, encoding: 'utf8' });
      if (made.status) throw new Error(made.stderr);
      this.world = Object.assign(new WorldStore(opts.worldDir, { log: () => {}, maxMods: opts.maxMods }), { loaded: false });
    }
    world = this.world;
    this.hostToken = opts.hostToken ?? crypto.randomBytes(16).toString('hex');
    this.sessions = new Proxy(new Map(), { get() { throw new Error('ВНУТРИ: сессии сервера не видны снаружи'); } });
    const no = (what) => () => { throw new Error('ВНУТРИ: ' + what); };
    for (const name of ['set', 'setMany', 'advanceTime']) this.world[name] = no('мир меняют только сообщениями');
    const { locate } = this.world.gen;
    Object.defineProperty(this.world.gen, 'locate', { get: () => locate, set: no('поиск подменить нельзя') });
    if (opts.survival || opts.random) no('свои числа выживания')();
    this.lines = [];
    this.waiting = [];
  }

  get playerCount() { throw new Error('ВНУТРИ: число игроков'); }

  #say(line) {
    this.opts.log?.(line);
    this.lines.push(line);
    this.waiting = this.waiting.filter((w) => !w(line));
  }
  #wait(test, ms = 10_000) {
    return new Promise((resolve, reject) => {
      const t = setTimeout(() => reject(new Error('сервер молчит: ' + this.lines.join(' / '))), ms);
      this.waiting.push((line) => { const m = line.match(test); if (m) { clearTimeout(t); resolve(m); } return !!m; });
    });
  }

  async start() {
    const o = this.opts, t = o.timing ?? {}, args = ['--world', o.worldDir, '--port', String(o.port ?? 0), '--token', this.hostToken];
    if (o.legacyFile) args.push('--legacy', o.legacyFile);
    if (o.defaultMode === 'creative') args.push('--creative');
    if (o.animals === false) args.push('--no-animals');
    if (o.maxMods) args.push('--max-mods', String(o.maxMods));
    for (const k of ['idle', 'ping', 'takeover']) if (t[k]) args.push(`--${k}`, String(t[k]));
    const p = this.child = spawn(EXE, args, { windowsHide: true });
    let rest = '';
    p.stdout.setEncoding('utf8').on('data', (d) => { const l = (rest + d).split(/\r?\n/); rest = l.pop(); l.forEach((s) => this.#say(s)); });
    p.stderr.setEncoding('utf8').on('data', (d) => this.#say(d.trim()));
    this.exit = new Promise((r) => p.once('exit', r));
    const ready = this.#wait(/^Готово: порт (\d+)|^Ошибка: (.*)/);
    const [, port, error] = await ready;
    if (error) throw new Error(error);
    return (this.port = +port);
  }

  async saveNow() {
    const done = this.#wait(/^(Записано|Не записано)$/);
    this.child.stdin.write('save\n');
    return (await done)[1] === 'Записано';
  }

  stop() {
    return (this.stopping ??= (async () => {
      if (!this.child) return true;
      this.child.stdin.end('stop\n');
      return (await this.exit) === 0;
    })());
  }
}
