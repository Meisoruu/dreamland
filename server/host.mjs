// Вход игрового сервера в отдельном процессе (Electron utilityProcess). Сам сервер — server.mjs (GameServer);
// здесь только обмен сообщениями с главным процессом. Логика — в createHost(): её проверяют тесты в обычном Node.
//
// Главный процесс → сервер:
//   { type: 'start', id, opts }  → { type: 'ready', id, port, warnings, worldDir } или { type: 'error', id, message, code }
//   { type: 'stop', id }         → { type: 'stopped', id, saved } — только после финального сохранения, затем процесс завершается
//   { type: 'save-now', id }     → { type: 'saved-now', id, ok, at } — срочное синхронное сохранение
// Сервер → главный процесс (сами по себе):
//   { type: 'event', ev }        — ошибки сохранения, «снова сохраняется», время последнего сохранения
//   { type: 'log', line }        — строка лога
//   { type: 'crash', message, savedAt } — необработанная ошибка; после этого процесс завершается с кодом 1

import { GameServer } from './server.mjs';
import { announce } from './lan-discovery.mjs';

// send(msg) — отправить в главный процесс; exit(code) — завершить процесс
export function createHost(send, { exit = (code) => process.exit(code), Server = GameServer } = {}) {
  let server = null;
  let hide = null; // мир виден в списке игр сети: функция «убрать» (server/lan-discovery.mjs)
  let lastSavedAt = null; // время последнего удачного сохранения (мс)
  let crashed = false;
  let opts = null; // настройки запущенного сервера
  const log = (line) => send({ type: 'log', line: String(line) });

  // opts.announce — название мира для списка игр в сети (нет — не показывать)
  function show(s, opts, port) {
    hide?.();
    hide = opts?.announce ? announce(() => ({ name: opts.announce, port, players: s.playerCount }), { host: opts.host, log }) : null;
  }

  async function start(m) {
    hide?.();
    hide = null;
    if (server) {
      await server.stop();
      server = null;
    }
    let s = null;
    try {
      s = new Server({
        ...m.opts,
        log,
        onEvent: (ev) => {
          if (s !== server && server !== null) return; // событие старого сервера
          if (ev.type === 'saved') lastSavedAt = ev.at;
          send({ type: 'event', ev });
        },
      });
      const port = await s.start({ listen: m.opts?.listen !== false });
      server = s;
      opts = m.opts;
      if (port !== null) show(s, opts, port);
      send({ type: 'ready', id: m.id, ...(port === null ? {} : { port }), warnings: [...s.warnings], worldDir: s.world.dir });
    } catch (err) {
      send({ type: 'error', id: m.id, message: String(err?.message ?? err), code: err?.code ?? null });
    }
  }

  async function stop(m) {
    let saved = true;
    hide?.();
    hide = null;
    try {
      if (server) saved = await server.stop();
    } catch (err) {
      log(`${server?.localOnly ? 'Ошибка при остановке игры' : 'Ошибка при остановке сервера'}: ${err?.stack ?? err}`);
      saved = false;
    }
    server = null;
    send({ type: 'stopped', id: m.id, saved });
    setTimeout(() => exit(0), 50); // дать сообщению уйти
  }

  function saveNow(m) {
    let ok = true;
    try {
      if (server) ok = server.saveNow();
    } catch (err) {
      log(`Срочное сохранение не удалось: ${err?.stack ?? err}`);
      ok = false;
    }
    if (ok && server) lastSavedAt = Date.now();
    send({ type: 'saved-now', id: m.id, ok, at: lastSavedAt });
  }

  return {
    handle(m) {
      if (crashed) return undefined;
      if (m?.type === 'local-port') {
        const port = m.ports?.[0];
        if (!server || !port || !server.attachLocalPort(port)) {
          try { port?.close(); } catch { /* already closed */ }
          log('Локальное подключение не принято.');
        }
        return undefined;
      }
      switch (m?.type) {
        case 'open-lan':
          if (!server) return send({type:'error', id:m.id, message:'Мир закрыт.'});
          return server.openLan().then(
            port => { show(server, opts, port); send({type:'lan', id:m.id, port}); },
            err => send({type:'error', id:m.id, message:err.message}),
          );
        case 'start': return start(m);
        case 'stop': return stop(m);
        case 'save-now': return saveNow(m);
        default: return undefined;
      }
    },

    // Необработанная ошибка в процессе сервера: последний шанс сохранить мир, сообщить и выйти
    crash(err) {
      if (crashed) return;
      crashed = true;
      log(`${server?.localOnly ? 'Игра завершилась с ошибкой' : 'Сервер упал'}: ${err?.stack ?? err}`);
      try {
        if (server?.saveNow()) lastSavedAt = Date.now();
      } catch (e) {
        log(`При падении мир сохранить не удалось: ${e?.message ?? e}`);
      }
      send({ type: 'crash', message: String(err?.message ?? err), savedAt: lastSavedAt });
      setTimeout(() => exit(1), 50);
    },

    get server() {
      return server;
    },
  };
}

// Запуск внутри Electron utilityProcess: там есть process.parentPort. В обычном Node (тесты) — нет.
if (process.parentPort) {
  const port = process.parentPort;
  const host = createHost((msg) => port.postMessage(msg));
  port.on('message', (e) => host.handle(e?.ports?.length ? { ...e.data, ports: e.ports } : e.data));
  process.on('uncaughtException', (err) => host.crash(err));
  process.on('unhandledRejection', (err) => host.crash(err));
}
