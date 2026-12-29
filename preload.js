// Мост между окном игры и главным процессом: только эти функции, без доступа к Node
const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('desktop', {
  startServer: (opts) => ipcRenderer.invoke('server:start', opts), // { mode: 'single' | 'public', port, world }
  openLocalWorld: (worldId) => ipcRenderer.invoke('game:open-local-world', worldId),
  openBenchWorld: () => ipcRenderer.invoke('game:open-bench'), // временный мир для проверки FPS
  stopServer: () => ipcRenderer.invoke('server:stop'),
  // Миры: [{ id, name, mode, seed, day, created, lastPlayed, size }]
  listWorlds: () => ipcRenderer.invoke('worlds:list'),
  createWorld: (opts) => ipcRenderer.invoke('worlds:create', opts), // { name, mode, seed }
  renameWorld: (id, name) => ipcRenderer.invoke('worlds:rename', id, name),
  deleteWorld: (id) => ipcRenderer.invoke('worlds:delete', id),
  restartServer: () => ipcRenderer.invoke('server:restart'), // после падения: тот же мир и (свой сервер) тот же порт
  openLan: () => ipcRenderer.invoke('server:lan'),
  findGames: () => ipcRenderer.invoke('lan:find'), // открытые миры в локальной сети
  copyLog: (report) => ipcRenderer.invoke('log:copy', String(report)), // лог игры и report — в буфер обмена
  info: () => ipcRenderer.invoke('app:info'),
  quit: () => ipcRenderer.send('app:quit'), // закрыть игру; свой сервер сперва сохранит мир
  log: (text) => ipcRenderer.send('app:log', String(text)), // строка в общий лог (kubomir.log)
  // События своего сервера: { type: 'save-error' | 'save-ok' | 'crash', message, single }
  onServerEvent: (fn) => ipcRenderer.on('server:event', (_e, ev) => fn({ type: String(ev?.type), message: String(ev?.message), single: ev?.single === true })),
});

ipcRenderer.on('game:local-port', (event) => {
  const port = event.ports?.[0];
  if (port) window.postMessage({ type: 'kubomir-local-port' }, '*', [port]);
});
