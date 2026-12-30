// Прежняя игра с окном за краем экрана: не мелькает на экране и не забирает клавиатуру у человека.
// Запускает old-play.mjs; DREAMLAND_OLD — папка прежней игры.
const Module = require('node:module');
const path = require('node:path');
const electron = require('electron');
const root = path.resolve(process.env.DREAMLAND_OLD);
class Quiet extends electron.BrowserWindow {
  constructor(o) {
    super({ ...o, show: false, skipTaskbar: true, useContentSize: true, x: -6000, y: 0 });
    globalThis.quietWindow = this;
    this.showInactive(); // за краем экрана и без клавиатуры: спрятанное окно не рисует кадров
  }
}
const quiet = new Proxy(electron, { get: (e, k) => (k === 'BrowserWindow' ? Quiet : e[k]) });
const load = Module._load;
Module._load = (name, ...rest) => (name === 'electron' ? quiet : load(name, ...rest));
electron.app.setAppPath(root);
require(path.join(root, 'main.js'));
