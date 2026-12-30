// Окно инвентаря (клавиша или кнопка на телефоне). Слева вкладки: рюкзак, рецепты, блоки (только в
// творческом режиме), настройки. Во вкладке рюкзака: персонаж, снаряжение, создание 2×2, рюкзак, карманы и панель.
// Действия: взять/положить, половина/по одной, быстро перенести, мимо окна — выбросить (кнопки и клавиши — binds.js).
// Телефон: касание — взять, удержание — половина.
// Окно ничего не решает само: действие уходит в onAction (игра применяет его и отправляет серверу).

import * as THREE from 'three';
import {goods} from './farm-data.js';
import { plants } from './land-blocks.js';
import { ITEMS, ITEM_IDS, RECIPES, HOW_TO } from './items.js';
import { HOTBAR, MAIN_START, MAIN_END, CRAFT_START, RESULT, ARMOR_START, POCKET_START, POCKET_END, CHEST_POCKETS, countItem, gearOf } from './inventory.js';
import { GEAR, WORN_NAMES, isGear } from './gear.js';
import { itemIcon } from './item-icons.js';
import { Avatar } from './avatar.js';
import { skinCanvas, nickColor } from './skin.js';
import { STATION_RECIPES, canCraftStation, countFor } from './stations.js';
import { codeOf, typesText } from './binds.js';

const categories=['Все','Строительство','Инструменты','Фермерство','Еда','Декорации','Ресурсы','Снаряжение'];
function category(id){
 if(isGear(id))return 7;
 if(ITEMS[id]?.tool)return 2;
 if(goods[id]?.[1]||id==='egg')return 4;
 if(/bucket|wheat|seeds?|fertilizer|trough|composter|hay|scarecrow/.test(id))return 3;
 if(/pot$|poppy|flower|fern|bush|daisy|tall_grass|torch/.test(id)||Object.hasOwn(plants,id))return 5;
 return ITEMS[id]?.block!==undefined?1:6
}
const notes={wheat:'Корм для овец и коров',seeds:'Посев пшеницы и корм для куриц',tomato_seed:'Посадите на грядку',egg:'Бросьте или пожарьте в печи',milk:'Снимает отравление',bucket:'Вода или дойка коровы',water_bucket:'Полив грядки или разлив воды',fertilizer:'Ускоряет рост',potato:'Посадите или запеките',carrot:'Можно посадить',tomato:'Даёт семена на верстаке',apple:'Для яблочного пирога'};
const HOLD_MS = 420; // удержание пальца — «половина»
// Текст в поле поиска: такие нажатия игрой не управляют
const typing = (e) => e.target?.tagName === 'INPUT' && typesText(codeOf(e));
const slotParts = new WeakMap();
const slotState = new WeakMap();

// Значки вкладок и снаряжения — простые фигуры SVG (свои)
const svg = (body, vb = 24) => `<svg viewBox="0 0 ${vb} ${vb}" aria-hidden="true">${body}</svg>`;
const ICONS = {
  bag: svg('<path d="M8 7V5a4 4 0 0 1 8 0v2" fill="none" stroke="currentColor" stroke-width="2"/><rect x="4" y="7" width="16" height="14" rx="3" fill="none" stroke="currentColor" stroke-width="2"/><path d="M8 13h8v4H8z" fill="currentColor"/>'),
  book: svg('<path d="M4 5h7a2 2 0 0 1 2 2v13a2 2 0 0 0-2-2H4z M20 5h-5a2 2 0 0 0-2 2v13a2 2 0 0 1 2-2h5z" fill="none" stroke="currentColor" stroke-width="2"/><path d="M6 9h4M6 12h4M15 9h3M15 12h3" stroke="currentColor" stroke-width="1.5"/>'),
  cube: svg('<path d="M12 3l8 4.5v9L12 21l-8-4.5v-9z" fill="none" stroke="currentColor" stroke-width="2"/><path d="M4 7.5l8 4.5 8-4.5M12 12v9" fill="none" stroke="currentColor" stroke-width="2"/><path d="M8 9.8v4.5M16 9.8v4.5" stroke="currentColor" stroke-width="1.2"/>'),
  gear: svg('<circle cx="12" cy="12" r="3.2" fill="none" stroke="currentColor" stroke-width="2"/><path d="M12 2.5v3M12 18.5v3M2.5 12h3M18.5 12h3M5.3 5.3l2.1 2.1M16.6 16.6l2.1 2.1M5.3 18.7l2.1-2.1M16.6 7.4l2.1-2.1" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"/>'),
  helmet: svg('<path d="M5 15V11a7 7 0 0 1 14 0v4h-3v-3H8v3z" fill="none" stroke="currentColor" stroke-width="1.6"/>'),
  chest: svg('<path d="M8 4l4 2 4-2 4 3-2 4h-1v9H7v-9H6L4 7z" fill="none" stroke="currentColor" stroke-width="1.6"/>'),
  legs: svg('<path d="M7 4h10v16h-4l-1-9-1 9H7z" fill="none" stroke="currentColor" stroke-width="1.6"/>'),
  boots: svg('<path d="M6 5h4v10h2v4H5zM14 5h4v14h-7v-4h3z" fill="none" stroke="currentColor" stroke-width="1.6"/>'),
};
const WORN_ICONS = ['helmet', 'chest', 'legs', 'boots'];
const NOTE_MS = 2600; // сколько держится подсказка «не получилось»

// Ячейка: <div class="islot" data-slot="i"><img><b></b><i class="dur"><i></i></i></div>
function slotEl(i, extraClass = '') {
  const el = document.createElement('div');
  el.className = `islot ${extraClass}`.trim();
  if (i !== null) el.dataset.slot = String(i);
  el.innerHTML = '<img alt=""><b></b><i class="dur"><i></i></i>';
  return el;
}

// Отрисовать стопку в ячейке (или пусто)
export function fillSlot(el, st) {
  let parts = slotParts.get(el);
  if (!parts) {
    const dur = el.querySelector('.dur');
    parts = { img: el.querySelector('img'), count: el.querySelector('b'), dur, bar: dur.firstElementChild };
    slotParts.set(el, parts);
  }
  const { img, count: n, dur, bar } = parts;
  const signature = st ? `${st.id}|${st.n}|${st.d ?? 0}` : '';
  if (slotState.get(el) === signature) return;
  slotState.set(el, signature);
  if (!st) {
    img.removeAttribute('src');
    delete img.dataset.tool;
    img.hidden = true;
    n.textContent = '';
    dur.hidden = true;
    el.removeAttribute('aria-label');
    return;
  }
  img.hidden = false;
  const url = itemIcon(st.id);
  if (img.getAttribute('src') !== url) img.src = url;
  if (ITEMS[st.id]?.tool) img.dataset.tool = st.id; // объёмная иконка: сглаживание и замена после загрузки моделей
  else delete img.dataset.tool;
  n.textContent = st.n > 1 ? String(st.n) : '';
  const uses = ITEMS[st.id]?.tool?.uses;
  dur.hidden = !(uses && st.d);
  if (uses && st.d) {
    const left = 1 - st.d / uses;
    bar.style.width = `${Math.round(left * 100)}%`;
    bar.style.background = left > 0.5 ? '#6c3' : left > 0.2 ? '#dc3' : '#e43';
  }
  const info=ITEMS[st.id], hint=notes[st.id]||GEAR[st.id]?.hint||(['beef','mutton','chicken'].includes(st.id)?'Сырое мясо, риск отравления':info?.food?'Удерживайте для еды':'');
  el.dataset.hint=[hint,info?.food?'Голод +'+info.food+' · Насыщение +'+info.sat:'',uses?'Прочность '+(uses-(st.d||0))+'/'+uses:''].filter(Boolean).join(' · ');
  el.setAttribute('aria-label', `${ITEMS[st.id]?.title ?? st.id}${st.n > 1 ? ` × ${st.n}` : ''}`);
}

export class InventoryUI {
  // onAction(a) — действие над инвентарём; onClose() — окно закрыто; onSettings() — открыть настройки
  constructor({ root, nick, skin = null, hand, isTouch, binds, onAction, onClose, onSettings }) {
    this.root = root;
    this.binds = binds;
    this.isTouch = isTouch;
    this.onAction = onAction;
    this.onClose = onClose;
    this.onSettings = onSettings;
    this.nick = nick;
    this.skin = skin;
    this.hand = hand;
    this.open = false;
    this.tab = 'bag';
    this.creative = false;
    this.inv = null;
    this.noteUntil = 0;
    this.station = null;
    this.ac = new AbortController();
    this.#build();
    this.#bind();
  }

  #build() {
    const r = this.root;
    r.className = 'inv-screen';
    r.innerHTML = `
      <div class="inv-window" role="dialog" aria-label="Инвентарь">
        <nav class="inv-tabs">
          <button type="button" data-tab="bag" title="Рюкзак">${ICONS.bag}</button>
          <button type="button" data-tab="recipes" title="Рецепты">${ICONS.book}</button>
          <button type="button" data-tab="blocks" title="Все блоки (творчество)">${ICONS.cube}</button>
          <button type="button" data-tab="settings" title="Настройки">${ICONS.gear}</button>
        </nav>
        <div class="inv-body">
          <button type="button" class="inv-close" aria-label="Закрыть">✕</button>
          <section class="inv-page chest-page" data-page="chest" hidden>
            <h3>Сундук</h3><div class="inv-main chest-grid"></div>
            <h3>Рюкзак</h3><div class="inv-main chest-bag"></div><div class="inv-pockets chest-pockets"></div><div class="inv-bar"></div>
            <div class="chest-help"></div>
          </section>
          <section class="inv-page" data-page="bag">
            <div class="inv-top">
              <div class="inv-avatar"><canvas></canvas></div>
              <div class="inv-armor"></div>
              <div class="inv-craft">
                <h3>Создание</h3>
                <div class="inv-craft-row">
                  <div class="inv-grid2"></div>
                  <span class="inv-arrow" aria-hidden="true">➜</span>
                  <div class="inv-result"></div>
                </div>
                <button type="button" class="inv-book" title="Рецепты">${ICONS.book}</button>
              </div>
            </div>
            <div class="inv-main"></div>
            <div class="inv-pockets"></div>
            <div class="inv-bar"></div>
          </section>
          <section class="inv-page" data-page="recipes" hidden>
            <h3>Рецепты (сетка 2×2, можно зеркально и в любом месте сетки)</h3>
            <div class="inv-recipes"></div>
          </section>
          <section class="inv-page inv-station" data-page="station" hidden>
            <h3 class="station-title"></h3>
            <div class="station-recipes"></div>
            <p class="station-note">Материалы берутся из панели, рюкзака и карманов. Создание проверяется игрой.</p>
          </section>
          <section class="inv-page" data-page="blocks" hidden>
            <h3>Все блоки и предметы — возьмите и положите на панель</h3>
            <div class="inv-catalog"></div>
            <div class="inv-bar"></div>
          </section>
        </div>
      </div>
      <div class="inv-cursor" hidden><img alt=""><b></b></div>
      <div class="inv-tip" hidden></div>`;
    const q = (s) => r.querySelector(s);
    this.el = { window: q('.inv-window'), cursor: q('.inv-cursor'), tip: q('.inv-tip'), canvas: q('.inv-avatar canvas'), stationTitle: q('.station-title'), stationRecipes: q('.station-recipes') };
    const armor = q('.inv-armor');
    WORN_ICONS.forEach((icon, k) => {
      const s = slotEl(ARMOR_START + k, 'armor');
      s.dataset.empty = `${WORN_NAMES[k]} — сюда надевают: ${Object.values(GEAR).filter((g) => g.at === k).map((g) => g.title.toLowerCase()).join(', ')}`;
      s.insertAdjacentHTML('beforeend', `<span class="ghost">${ICONS[icon]}</span>`);
      armor.append(s);
    });
    const grid = q('.inv-grid2');
    for (let k = 0; k < 4; k++) grid.append(slotEl(CRAFT_START + k));
    q('.inv-result').append(slotEl(RESULT, 'result'));
    const main = q('[data-page=bag] .inv-main');
    for(let i=0;i<27;i++){
      q('.chest-grid').append(slotEl(36+i));
      q('.chest-bag').append(slotEl(9+i));
    }
    q('.chest-help').dataset.keys=this.isTouch?'Удерживайте для разделения стопки':'{invMove} + {invTake} — перенести    ·    {invHalf} — разделить';
    for (let i = MAIN_START; i < MAIN_END; i++) main.append(slotEl(i));
    // Карманы видны, пока надеты штаны с карманами
    for (let i = POCKET_START; i < POCKET_END; i++) {
      q('[data-page=bag] .inv-pockets').append(slotEl(i, 'pocket'));
      q('.chest-pockets').append(slotEl(CHEST_POCKETS + i - POCKET_START, 'pocket'));
    }
    for (const bar of r.querySelectorAll('.inv-bar')) for (let i = 0; i < HOTBAR; i++) bar.append(slotEl(i));
    this.slotEls = [...r.querySelectorAll('[data-slot]')];
    // Каталог творческого режима
    for(const selector of ['.inv-catalog','.station-recipes','.inv-recipes']){
      const list=q(selector),bar=document.createElement('div');
      bar.className='farm-filter';
      bar.innerHTML='<input type="search" aria-label="Поиск" placeholder="Поиск…"><select aria-label="Раздел">'+categories.map(c=>'<option>'+c+'</option>').join('')+'</select>'+(selector==='.inv-catalog'?'':'<label><input type="checkbox"> Есть</label>');
      list.before(bar);
      list.filterFarm=()=>{
       const term=bar.firstChild.value.toLowerCase().trim(),kind=bar.children[1].selectedIndex,only=bar.querySelector('[type=checkbox]')?.checked;
       for(const row of list.children){
         const id=row.dataset.product||row.dataset.item;
         const missing=row.querySelector('button')?.disabled||row.dataset.missing==='1';
         row.hidden=!!((term&&!((ITEMS[id]?.title||row.textContent).toLowerCase().includes(term)))||(kind&&(!id||category(id)!==kind))||(only&&(!id||missing)))
       }
      };
      bar.addEventListener('input',list.filterFarm);
    }
    const cat = q('.inv-catalog');
    for (const id of ITEM_IDS) {
      const s = slotEl(null, 'catalog');
      s.dataset.item = id;
      fillSlot(s, { id, n: 1 });
      cat.append(s);
    }
    // Рецепты (под названием — подсказка рецепта, что с этим делать, если есть)
    const rec = q('.inv-recipes');
    for (const { pattern, out, hint } of RECIPES) {
      const row = document.createElement('div');
      row.className = 'inv-recipe';row.dataset.product=out.id;row.pattern=pattern.flat().filter(Boolean);
      const g = document.createElement('div');
      g.className = 'inv-grid2 mini';
      for (let y = 0; y < 2; y++) for (let x = 0; x < 2; x++) {
        const s = slotEl(null);
        const id = pattern[y]?.[x] ?? null;
        fillSlot(s, id ? { id, n: 1 } : null);
        g.append(s);
      }
      const res = slotEl(null, 'result');
      fillSlot(res, out);
      const text = document.createElement('div');
      text.className = 'inv-recipe-text';
      const name = document.createElement('span');
      name.textContent = `${ITEMS[out.id].title}${out.n > 1 ? ` × ${out.n}` : ''}`;
      text.append(name);
      if (hint) {
        const note = document.createElement('small');
        note.dataset.keys = hint; // текст с текущими клавишами впишет binds.fill
        text.append(note);
      }
      row.append(g, Object.assign(document.createElement('span'), { className: 'inv-arrow', textContent: '➜' }), res, text);
      rec.append(row);
    }
    // Подсказки: что делается без сетки создания (вода, костёр, уголь). Без предмета — значок капли
    if (HOW_TO.length) rec.append(Object.assign(document.createElement('h3'), { className: 'inv-howto-head', textContent: 'Как добыть и пользоваться' }));
    for (const { icon, text } of HOW_TO) {
      const row = document.createElement('div');
      row.className = 'inv-howto';
      const s = slotEl(null, ITEMS[icon] ? '' : 'drop');
      fillSlot(s, ITEMS[icon] ? { id: icon, n: 1 } : null);
      const note = document.createElement('p');
      note.dataset.keys = text;
      row.append(s, note);
      rec.append(row);
    }
    this.binds.fill(r);
  }

  #bind() {
    const sig = { signal: this.ac.signal };
    const r = this.root;
    r.addEventListener('contextmenu', (e) => e.preventDefault(), sig);
    r.querySelector('.inv-close').addEventListener('click', () => this.close(), sig);
    r.querySelector('.inv-book').addEventListener('click', () => this.showTab('recipes'), sig);
    r.addEventListener('click', (e) => {
      const button = e.target.closest('[data-station-recipe]');
      if (!button || !this.station || button.disabled) return;
      this.onAction({ op: 'stationCraft', recipe: button.dataset.stationRecipe, x: this.station.x, y: this.station.y, z: this.station.z });
    }, sig);
    for (const b of r.querySelectorAll('.inv-tabs button')) {
      b.addEventListener('click', () => (b.dataset.tab === 'settings' ? this.onSettings() : this.showTab(b.dataset.tab)), sig);
    }
    // Нажатие на ячейку (мышь — сразу; палец — по отпусканию: касание или удержание)
    r.addEventListener('pointerdown', (e) => {
      this.#moveCursor(e.clientX, e.clientY);
      if (e.pointerType !== 'touch') return this.#grab(e, e.target);
      const el = e.target.closest('.islot');
      if (!el) {
        if (this.inv?.cursor && e.target === r) this.onAction({ op: 'drop', slot: 'cursor', all: true }); // мимо окна — выбросить
        return;
      }
      e.preventDefault();
      this.#startDrag(el);
      if(this.touch)clearTimeout(this.touch.timer);
      this.touch = { el, id: e.pointerId, timer: setTimeout(() => { this.touch.long = true; this.#press(el, 'right', false); navigator.vibrate?.(15); }, HOLD_MS), long: false };
    }, sig);
    // «Взять» и «половина» могут стоять и на клавише или колесе — тогда по ячейке под указателем
    this.binds.listen(window, (acts, e) => {
      if (this.open && e.type !== 'mousedown' && !typing(e)) this.#grab(e, document.elementFromPoint(this.cx ?? -1, this.cy ?? -1));
    }, { ...sig, ctx: 'window' });
    r.addEventListener('pointerup', (e) => {
      const t = this.touch;
      const dest=document.elementFromPoint(e.clientX,e.clientY)?.closest('.islot');
      if(t&&t.id!==e.pointerId)return;
      if(t){clearTimeout(t.timer);if(!t.long)this.#press(t.el,'left',false);this.touch=null;}
      if(this.chest&&this.dragSlot&&dest&&dest!==this.dragSlot&&this.root.contains(dest))this.#press(dest,'left',false);
      this.dragSlot=null;
    }, sig);
    r.addEventListener('pointercancel', () => {
      this.dragSlot=null;
      if (this.touch) clearTimeout(this.touch.timer);
      this.touch = null;
    }, sig);
    r.addEventListener('pointermove', (e) => {
      this.#moveCursor(e.clientX, e.clientY);
      if (e.pointerType !== 'mouse') return;
      const el = e.target.closest('.islot');
      this.#tip(el, e.clientX, e.clientY);
      if (this.preview) this.preview.look(e.clientX, e.clientY);
    }, sig);
    window.addEventListener('keydown', (e) => { if (this.open && typing(e)) e.stopPropagation(); }, { ...sig, capture: true });
    // Закрывают те же клавиши, что открывают инвентарь и ставят паузу, — если в самом окне они не значат другое
    this.binds.listen(window, (acts, e) => {
      if (!this.open || typing(e) || !acts.some((a) => a === 'inventory' || a === 'pause') || this.binds.match(e, 'window').length) return;
      e.preventDefault();
      e.stopPropagation();
      this.close();
    }, { ...sig, capture: true });
  }

  // «Взять» или «половина» — кнопкой мыши или клавишей: ячейка под указателем, а мимо окна — выбросить (стопку или штуку)
  #grab(e, target) {
    const acts = this.binds.match(e, 'window');
    const button = acts.includes('invHalf') ? 'right' : acts.includes('invTake') ? 'left' : null;
    if (!button) return;
    if (target === this.root && this.inv?.cursor) return this.onAction({ op: 'drop', slot: 'cursor', all: button === 'left' });
    const el = target?.closest('.islot');
    if (!el) return;
    e.preventDefault();
    const move = this.binds.down('invMove');
    if (e.type === 'pointerdown' && button === 'left' && !move) this.#startDrag(el);
    this.#press(el, button, move);
  }

  // В сундуке стопку можно и перетащить: отпустили над другой ячейкой — положили
  #startDrag(el) {
    if (!this.chest || this.inv.cursor) return;
    const i = Number(el.dataset.slot);
    if (this.#stackAt(el, i)) this.dragSlot = el;
  }

  // Стопка в ячейке окна: в сундуке номера с 36 — его ячейки, с CHEST_POCKETS — карманы
  #stackAt(el, i) {
    if (!el.closest('.chest-page') || i < 36) return this.inv.slots[i];
    return i >= CHEST_POCKETS ? this.inv.slots[i - CHEST_POCKETS + POCKET_START] : this.chest?.slots[i - 36];
  }

  #press(el, button, shift) {
    if (el.dataset.item) {
      // Каталог: полная стопка в руку
      this.onAction({ op: 'creative', id: el.dataset.item });
      return;
    }
    if (el.dataset.slot === undefined) return;
    const slot = Number(el.dataset.slot);
    if(this.chest)return this.onAction({chest:true,token:this.chest.token,slot,button,op:shift?'shift':'click'});
    this.onAction(shift ? { op: 'shift', slot } : { op: 'click', slot, button });
  }

  #moveCursor(x, y) {
    this.cx = x;
    this.cy = y;
    this.el.cursor.style.transform = `translate(${x}px, ${y}px)`;
  }

  #tip(el, x, y) {
    const tip = this.el.tip;
    const label = el?.getAttribute('aria-label') ?? el?.dataset.empty;
    if (performance.now() < this.noteUntil) return this.#tipAt(x, y);
    if (!label || this.inv?.cursor) {
      tip.hidden = true;
      return;
    }
    tip.textContent = label+(el.dataset.hint&&el.hasAttribute('aria-label')?' — '+el.dataset.hint:'');
    this.#tipAt(x, y);
  }

  // Подсказка у указателя, когда действие не получилось
  note(text) {
    this.el.tip.textContent = text;
    this.noteUntil = performance.now() + NOTE_MS;
    this.#tipAt(this.cx ?? innerWidth / 2, this.cy ?? innerHeight / 2);
  }

  #tipAt(x, y) {
    const tip = this.el.tip;
    tip.hidden = false;
    tip.style.transform = `translate(${Math.max(2,Math.min(x+14,innerWidth-tip.offsetWidth-8))}px, ${Math.max(2,y-tip.offsetHeight-5)}px)`;
  }

  showTab(tab) {
    if (tab === 'blocks' && !this.creative) tab = 'bag';
    this.tab = tab;
    for (const b of this.root.querySelectorAll('.inv-tabs button')) b.classList.toggle('active', b.dataset.tab === tab);
    for (const p of this.root.querySelectorAll('.inv-page')) p.hidden = p.dataset.page !== tab;
  }

  setCreative(on) {
    this.creative = on;
    this.root.querySelector('.inv-tabs [data-tab="blocks"]').hidden = !on;
    if (!on && this.tab === 'blocks') this.showTab('bag');
  }

  // Новое состояние инвентаря (после своего действия или ответа сервера)
  render(inv) {
    this.inv = inv;
    if (!this.open) return;
    if(performance.now()>=this.noteUntil)this.el.tip.hidden=true;
    for (const el of this.slotEls){
      fillSlot(el,this.#stackAt(el,Number(el.dataset.slot)));
    }
    this.root.classList.toggle('with-pockets',gearOf(inv).pockets);
    if(!this.chest){
      const rec=this.root.querySelector('.inv-recipes');
      for(const row of rec.children)if(row.pattern)row.dataset.missing=row.pattern.some(id=>countItem(inv,id)+(id==='cobblestone'?countItem(inv,'stone'):0)<row.pattern.filter(a=>a===id).length)?'1':'0';
      rec.filterFarm();this.#updateStation()
    }
    const c = this.el.cursor;
    c.hidden = !inv.cursor;
    if (inv.cursor) {
      const url = itemIcon(inv.cursor.id);
      const img = c.querySelector('img');
      if (img.getAttribute('src') !== url) img.src = url;
      c.querySelector('b').textContent = inv.cursor.n > 1 ? String(inv.cursor.n) : '';
      this.el.tip.hidden = true;
    }
  }

  show(inv) {
    this.open = true;
    this.station = null;
    this.tab = 'bag';
    this.root.hidden = false;
    this.showTab('bag');
    this.render(inv);
    try {
      this.preview ??= new AvatarPreview(this.el.canvas, this.nick, this.skin, this.hand);
      this.preview.start();
    } catch {
      this.el.canvas.hidden = true; // нет второго WebGL-контекста — окно работает без фигурки
    }
  }

  showChest(chest,inv){
    const n=chest.slots.length;
    const page=this.root.querySelector('.chest-page');
    page.querySelector('h3').textContent=n===3?'Каменная печь':n===18?'Бочка':'Сундук';
    page.classList.toggle('stove',n===3);
    page.querySelectorAll('.chest-grid .islot').forEach((el,i)=>{el.hidden=i>=n;el.title=n===3?['Сырьё','Топливо','Результат'][i]||'':''});
    let gauge=page.querySelector('.gauge');
    if(!gauge){gauge=document.createElement('div');gauge.className='gauge';page.querySelector('.chest-grid').after(gauge)}
    gauge.hidden=n!==3;
    if(n===3){gauge.classList.toggle('burn',chest.heat>0);gauge.textContent=!chest.slots[0]&&!chest.slots[2]?'Положите руду или еду слева, топливо в центре':'Топливо '+Math.ceil(chest.heat)+' с   ·   Готово '+Math.floor(chest.progress*12.5)+'%';gauge.style.setProperty('--p',chest.progress*12.5+'%')}
    this.open=true;this.chest=chest;this.root.hidden=false;
    this.root.classList.add('with-chest');this.showTab('chest');this.render(inv);
  }

  showStation(station, inv) {
    this.open = true;
    this.station = station;
    this.root.hidden = false;
    this.el.stationTitle.textContent = station.station === 'furnace' ? 'Печь' : 'Верстак';
    this.#buildStationRecipes(station.station);
    this.showTab('station');
    this.render(inv);
    try {
      this.preview ??= new AvatarPreview(this.el.canvas, this.nick, this.skin, this.hand);
      this.preview.start();
    } catch {
      this.el.canvas.hidden = true;
    }
  }

  #buildStationRecipes(station) {
    const root = this.el.stationRecipes;
    root.replaceChildren();
    for (const recipe of STATION_RECIPES.filter((r) => r.station === station)) {
      const row = document.createElement('div');
      row.className = 'station-recipe';row.dataset.product=recipe.out.id;
      const output = slotEl(null, 'result');
      fillSlot(output, recipe.out);
      const details = document.createElement('div');
      details.className = 'station-recipe-details';
      details.append(Object.assign(document.createElement('b'), { textContent: recipe.title }));
      details.append(Object.assign(document.createElement('small'), {
        textContent: recipe.needs.map(([id, n]) => `${n} × ${ITEMS[id]?.title ?? id}`).join('  ·  '),
      }));
      if (isGear(recipe.out.id)) details.append(Object.assign(document.createElement('i'), { textContent: GEAR[recipe.out.id].hint }));
      const button = Object.assign(document.createElement('button'), { type: 'button', textContent: 'Создать' });
      button.dataset.stationRecipe = recipe.id;
      row.append(output, details, button);
      root.append(row);
    }
  }

  #updateStation() {
    if (!this.station || !this.inv) return;
    for (const button of this.el.stationRecipes.querySelectorAll('[data-station-recipe]')) {
      const recipe=STATION_RECIPES.find(a=>a.id===button.dataset.stationRecipe);
      const el=button.parentElement.querySelector('small');el.replaceChildren();
      for(const [id,n] of recipe.needs){
         const span=document.createElement('span');span.textContent=n+' × '+ITEMS[id].title+'  ';
         if(!this.creative&&countFor(this.inv,recipe,id)<n)span.style.color='#ffad88';
         el.append(span)
      }
      button.disabled = !canCraftStation(this.inv, this.station.station, button.dataset.stationRecipe, this.creative);
    }this.el.stationRecipes.filterFarm()
  }

  close() {
    if (!this.open) return;
    if(this.touch)clearTimeout(this.touch.timer);
    this.touch=this.dragSlot=this.chest=null;
    this.root.classList.remove('with-chest');
    this.open = false;
    this.station = null;
    this.root.hidden = true;
    this.el.tip.hidden = true;
    this.noteUntil = 0;
    this.preview?.stop();
    this.onClose();
  }

  dispose() {
    this.ac.abort();
    this.preview?.dispose();
    this.root.hidden = true;
    this.root.replaceChildren();
  }
}

// Фигурка игрока в окне: свой маленький рендерер, поворачивается к указателю
class AvatarPreview {
  constructor(canvas, nick, skin, hand) {
    this.hand = hand;
    this.canvas = canvas;
    this.renderer = new THREE.WebGLRenderer({ canvas, alpha: true, antialias: false, powerPreference: 'low-power' });
    this.scene = new THREE.Scene();
    this.camera = new THREE.PerspectiveCamera(30, 1, 0.1, 20);
    this.camera.position.set(0, 1.0, 4.3);
    this.camera.lookAt(0, 0.95, 0);
    this.avatar = new Avatar(skin?.canvas ?? skinCanvas(nickColor(nick)), skin?.slim ?? false);
    this.avatar.setLight(1);
    this.scene.add(this.avatar.root);
    this.target = { yaw: 0, pitch: 0 };
    this.cur = { yaw: 0, pitch: 0 };
    this.raf = 0;
    this.lastFrame = 0;
  }

  look(x, y) {
    const r = this.canvas.getBoundingClientRect();
    const dx = (x - (r.left + r.width / 2)) / window.innerWidth, dy = (y - (r.top + r.height * 0.2)) / window.innerHeight;
    this.target.yaw = Math.max(-0.9, Math.min(0.9, dx * 2.2));
    this.target.pitch = Math.max(-0.5, Math.min(0.5, dy * 1.6));
  }

  start() {
    const r = this.canvas.getBoundingClientRect();
    const w = Math.max(1, Math.round(r.width)), h = Math.max(1, Math.round(r.height));
    this.renderer.setPixelRatio(1);
    this.renderer.setSize(w, h, false);
    this.camera.aspect = w / h;
    this.camera.updateProjectionMatrix();
    const frame = () => {
      this.raf = requestAnimationFrame(frame);
      const now = performance.now();
      if (now - this.lastFrame < 1000 / 24) return;
      this.lastFrame = now;
      this.cur.yaw += (this.target.yaw - this.cur.yaw) * 0.15;
      this.cur.pitch += (this.target.pitch - this.cur.pitch) * 0.15;
      // Модель смотрит в −Z, камера стоит в +Z: разворот лицом к ней. За курсором игрок поворачивается чуть-чуть
      const id = this.hand?.selected();
      if (this.shown !== id) {
        this.mesh?.material.dispose();
        this.avatar.hand.clear();
        this.mesh = id && this.hand.items.handMesh(id);
        if (this.mesh) this.avatar.hand.add(this.mesh);
        this.shown = id;
      }
      this.avatar.wear(this.hand?.worn());
      this.avatar.pose(Math.PI + this.cur.yaw * 0.12, -this.cur.pitch * 0.4, 0, 0, 0, this.cur.yaw * 0.25);
      this.renderer.render(this.scene, this.camera);
    };
    cancelAnimationFrame(this.raf);
    frame();
  }

  stop() {
    cancelAnimationFrame(this.raf);
  }

  dispose() {
    this.stop();
    this.mesh?.material.dispose();
    this.avatar.dispose?.();
    this.renderer.dispose();
  }
}
