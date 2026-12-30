// Мост между окном лаунчера и главным процессом
const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('launcher', {
  state: () => ipcRenderer.invoke('state'),
  refresh: () => ipcRenderer.invoke('refresh'),
  set: (key, value) => ipcRenderer.invoke('set', key, value),
  install: (version) => ipcRenderer.invoke('install', version),
  cancel: () => ipcRenderer.invoke('cancel'),
  play: (version) => ipcRenderer.invoke('play', version),
  remove: (version) => ipcRenderer.invoke('remove', version),
  setSkin: (bytes) => ipcRenderer.invoke('skin', bytes), // PNG 64×64 или null — обычный вид
  open: (what, version) => ipcRenderer.invoke('open', what, version),
  onProgress: (fn) => ipcRenderer.on('progress', (_e, p) => fn(p)),
});
