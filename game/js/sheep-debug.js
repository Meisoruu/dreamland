// Отладочная панель овец (действие mobs): выбрать овцу, включить ей состояние (для всех — командой хоста /sheepstate),
// проиграть клип и поставить лицо (только у себя). Над выбранной овцой — подпись: номер, состояние, клип.

import { STATE_NAMES } from './sheep-logic.js';
import { FACE_NAMES } from './sheep-faces.js';

export class SheepDebug {
  // game — игра (sheepView, player, net, chat, targetSheep); host — для подсказки, что состояние меняет только хост
  constructor(game) {
    this.game = game;
    this.id = null;
    this.open = false;
    this.refreshT = 0;
    const el = (this.el = document.createElement('div'));
    el.className = 'sheep-debug';
    el.hidden = true;
    const clips = game.sheepView.clips.list.filter((c) => c.layer === 'base').map((c) => c.name);
    const options = (list) => list.map((n) => `<option value="${n}">${n}</option>`).join('');
    el.innerHTML = `
      <div class="sd-head"><b>Овцы — отладка</b><span data-keys="{mobs} — закрыть"></span></div>
      <div class="sd-row">Овца:
        <button data-a="target" title="та, на которую смотрит прицел">под прицелом</button>
        <button data-a="nearest">ближайшая</button>
        <button data-a="prev">◀</button><button data-a="next">▶</button>
      </div>
      <pre class="sd-info">—</pre>
      <div class="sd-row">Состояние: <select data-f="state">${options(STATE_NAMES)}</select>
        <button data-a="state" title="для всех игроков (нужно быть хостом)">включить</button></div>
      <div class="sd-row">Клип: <select data-f="clip">${options(clips)}</select>
        <input data-f="secs" type="number" min="1" max="60" value="4" title="сколько секунд играть цикл">
        <button data-a="clip">проиграть</button><button data-a="clipOff">как у всех</button></div>
      <div class="sd-row">Лицо: <select data-f="face">${options(FACE_NAMES)}</select>
        <button data-a="face">поставить</button><button data-a="faceOff">снять</button></div>
      <div class="sd-note">Клип и лицо — только у вас; состояние — у всех (команда хоста).</div>`;
    // Клавиши внутри панели не должны уходить в игру
    el.addEventListener('keydown', (e) => { if (!game.binds.is(e, 'mobs')) e.stopPropagation(); });
    el.addEventListener('click', (e) => {
      const a = e.target?.dataset?.a;
      if (a) this.#action(a);
    });
    document.body.append(el);
    game.binds.fill(el);
  }

  #field(name) {
    return this.el.querySelector(`[data-f="${name}"]`);
  }

  toggle() {
    this.open = !this.open;
    this.el.hidden = !this.open;
    if (this.open) {
      document.exitPointerLock?.();
      if (this.id === null || !this.game.sheepView.list.has(this.id)) this.#action('target') || this.#action('nearest');
      this.refresh(1);
    } else this.game.animWatch = null;
  }

  // Ближайшие овцы по расстоянию до игрока
  #byDistance() {
    const p = this.game.player.pos;
    return [...this.game.sheepView.list.values()].filter((s) => !s.dead)
      .sort((a, b) => a.pos.distanceToSquared(p) - b.pos.distanceToSquared(p)).map((s) => s.id);
  }

  #action(a) {
    const g = this.game, sv = g.sheepView;
    const say = (t) => g.chat.add(null, t, { system: true });
    switch (a) {
      case 'target': if (g.targetSheep === null) return false; this.id = g.targetSheep; break;
      case 'nearest': { const ids = this.#byDistance(); if (!ids.length) { say('Рядом нет овец.'); return false; } this.id = ids[0]; break; }
      case 'prev': case 'next': {
        const ids = this.#byDistance();
        if (!ids.length) return false;
        const i = ids.indexOf(this.id);
        this.id = ids[((i < 0 ? 0 : i + (a === 'next' ? 1 : -1)) + ids.length) % ids.length];
        break;
      }
      case 'state':
        if (this.id === null) return false;
        g.net.send({ type: 'chat', text: `/sheepstate ${this.id} ${this.#field('state').value}` });
        break;
      case 'clip': {
        if (this.id === null) return false;
        try { say(`Овца ${this.id}: клип «${sv.playClip(this.id, this.#field('clip').value, Number(this.#field('secs').value) || 4)}» (у вас).`); } catch (err) { say(err.message); }
        break;
      }
      case 'clipOff': if (this.id !== null) sv.playClip(this.id, null); break;
      case 'face': if (this.id !== null) say(`Овца ${this.id}: лицо «${sv.setFace(this.id, this.#field('face').value)}» (у вас).`); break;
      case 'faceOff': if (this.id !== null) sv.setFace(this.id, null); break;
      default: return false;
    }
    this.refresh(1);
    return true;
  }

  // Каждый кадр (пока открыта): сведения о выбранной овце, подпись над ней
  refresh(dt) {
    if (!this.open) return;
    const sv = this.game.sheepView;
    const s = this.id !== null ? sv.list.get(this.id) : null;
    this.game.animWatch = s ? { id: s.id, until: Infinity } : null;
    this.refreshT -= dt;
    if (this.refreshT > 0) return;
    this.refreshT = 0.2;
    const info = this.el.querySelector('.sd-info:not(.enemies-info)');
    if (!s) { info.textContent = 'Овца не выбрана (или ушла).'; return; }
    const L = s.anim.layers, names = sv.clips.list;
    const g = s.seg, p = this.game.player.pos;
    info.textContent = [
      `№ ${s.id} · ${s.pos.distanceTo(p).toFixed(1)} бл. от вас${s.dead ? ' · погибла' : ''}`,
      `состояние: ${s.stateName}${s.debug ? ` · клип у вас: ${s.debug.name}` : ''}`,
      `клип: ${names[L[0].clip]?.name ?? '—'}${L[1] && L[1].clip >= 0 ? ' + ' + names[L[1].clip].name : ''} (от сервера: ${s.clipName})`,
      `лицо: ${FACE_NAMES[s.shown]} (сервер: ${FACE_NAMES[s.shownBy]})`,
      `путь: ${g.speed > 0 ? `к (${g.tx.toFixed(1)}, ${g.tz.toFixed(1)}), ${g.speed} бл/с` : 'стоит'} · взгляд: ${s.lookId || '—'}`,
    ].join('\n');
  }

  dispose() {
    this.el.remove();
  }
}
