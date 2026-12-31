//! Экран «Мои миры»: карточки с картинками, меню «…», новый мир и переименование. Меры — точки концепта 1920 × 1080.

use std::path::Path;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Condvar, Mutex, PoisonError};

use dreamland_art::front::Sign;
use dreamland_art::models::read_png;
use dreamland_art::paper::Spot;
use dreamland_art::preview::{cover, round, stub};
use dreamland_art::shelf::Picture;

use super::pause::{Act, Question};
use super::*;
use crate::board::{
    self, BRIGHT, CHOSEN, CREAM, Face, HOVER, PLAIN, Plank, SAND, TROUBLE, WALL, plank, sheet, sign_size, slab, title_width,
};
use crate::field::Edit;
use crate::ui::{Area, Id, Roam};

const CARD: f32 = 172.0;
const STEP: f32 = 188.0;
/// Части карточки, на которых стоит выбор: слева направо
const PARTS: [&str; 3] = ["мир", "играть", "ещё"];
const LEFT: [[f32; 2]; 6] = [[0.66, 0.0], [1.0, 0.17], [0.42, 0.5], [1.0, 0.83], [0.66, 1.0], [0.0, 0.5]];

const fn face(top: u32, edge: u32, from: u32, to: u32) -> Face {
    Face { top: rgb(top), edge: rgb(edge), from: rgb(from), to: rgb(to) }
}
const BACK: Face = face(0xc6_d4b0, 0x9f_b189, 0x0f_2a1c, 0x08_2219);
const ROW: Face = face(0xa2_ba98, 0x8b_a883, 0x12_3326, 0x0a_271c);
const PLAY: Face = face(0xc8_d8b3, 0x8c_a585, 0x0f_2f20, 0x06_1c13);

struct Plan {
    k: f32,
    panel: Area,
    /// Где видны карточки; справа от них полоса прокрутки
    view: Area,
    /// Ширина карточки, а в ней — картинки, «Играть» и «…»
    wide: f32,
    parts: [f32; 3],
}

impl Plan {
    fn new([w, h]: [f32; 2]) -> Self {
        let k = (w / 1920.0).min(h / 1080.0).max(0.5);
        let panel = [96.0 * k, 86.0 * k, w - 192.0 * k, h - 166.0 * k];
        let (wide, top) = (panel[2] - 93.0 * k, panel[1] + 152.0 * k);
        let view = [panel[0] + 46.0 * k, top, wide + 34.0 * k, panel[1] + panel[3] - 26.0 * k - top];
        let part = |most: f32, share: f32| (most * k).min(share * wide);
        Self { k, panel, view, wide, parts: [part(483.0, 0.31), part(301.0, 0.2), part(83.0, 0.08)] }
    }

    fn card(&self, n: usize, shift: f32) -> Area {
        [self.view[0], self.view[1] + n as f32 * STEP * self.k - shift, self.wide, CARD * self.k]
    }

    fn more(&self, [x, y, w, h]: Area) -> Area {
        let (k, side) = (self.k, self.parts[2]);
        [x + w - 31.0 * k - side, y + (h - 71.0 * k) / 2.0, side, 71.0 * k]
    }

    fn play(&self, card: Area) -> Area {
        let [x, y, _, h] = self.more(card);
        [x - 29.0 * self.k - self.parts[1], y, self.parts[1], h]
    }

    /// Картинка внутри карточки
    fn view_of(&self, [x, y, ..]: Area) -> Area {
        let pad = 7.0 * self.k;
        [x + pad, y + pad, self.parts[0], (CARD - 14.0) * self.k]
    }
}

enum Deed {
    Back,
    New,
    Select(usize),
    Play(usize),
    More(usize),
}

impl Menu {
    /// Список миров; `live` — слышит мышь и клавиши, иначе поверх него открыто окошко
    pub(super) fn worlds(&mut self, ui: &mut Ui, live: bool) {
        let p = Plan::new(ui.size);
        board::back(ui, p.panel, p.k, 0.92);
        ui.panel = p.panel;
        let more = self.more.clone();
        let deed = if live && more.is_none() {
            ui.roam(Roam::Seen);
            self.steer(ui, &p);
            self.board(ui, &p)
        } else {
            ui.mute(|ui| self.board(ui, &p));
            None
        };
        if let (true, Some((id, fresh))) = (live, more) {
            self.more_menu(ui, &p, &id, fresh);
        }
        match deed {
            Some(Deed::Back) => self.back(),
            Some(Deed::New) => self.show_new(None),
            Some(Deed::Select(n)) => self.selected = Some(self.worlds[n].id.clone()),
            Some(Deed::Play(n)) => {
                self.selected = Some(self.worlds[n].id.clone());
                self.play_selected();
            }
            Some(Deed::More(n)) => self.more = Some((self.worlds[n].id.clone(), true)),
            None => {}
        }
    }

    /// Номер выбранного мира
    pub(super) fn chosen(&self) -> usize {
        self.worlds.iter().position(|w| self.selected.as_ref() == Some(&w.id)).unwrap_or(0)
    }

    /// Куда ставить выбор при открытии: выбранный мир, а если миров нет — «Создать мир»
    pub(super) fn first_stop(&self) -> Id {
        self.worlds.get(self.chosen()).map_or(id("создать мир"), |w| id((PARTS[0], &w.id)))
    }

    /// Докрутить так, чтобы карточка была видна целиком
    pub(super) fn reveal(&self, ui: &mut Ui, n: usize) {
        let p = Plan::new(ui.size);
        let top = n as f32 * STEP * p.k;
        let at = ui.scroll_place(id("миры"));
        ui.scroll_to(id("миры"), at.clamp((top + CARD * p.k - p.view[3]).max(0.0).min(top), top));
    }

    /// Стрелки: вверх и вниз — по карточкам в том же столбце, вбок — по кнопкам карточки
    fn steer(&mut self, ui: &mut Ui, p: &Plan) {
        if self.worlds.is_empty() || ui.events.keys.is_empty() {
            return;
        }
        let part = |f: Id, w: &WorldInfo| PARTS.iter().position(|part| f == id((*part, &w.id)));
        let at = ui.focus.and_then(|f| self.worlds.iter().enumerate().find_map(|(i, w)| Some((i, part(f, w)?))));
        let (page, last) = ((p.view[3] / (STEP * p.k)).floor().max(1.0) as isize, self.worlds.len() as isize - 1);
        let chosen = self.chosen();
        let (mut to, mut up) = (None, false);
        ui.events.keys.retain(|key| {
            let Some((i, c)) = at else {
                // В шапке: вниз — к выбранному миру
                if *key == Key::Down {
                    to = Some((chosen, 0));
                }
                return !matches!(key, Key::Down | Key::Up);
            };
            let row = i as isize;
            let (row, c) = match key {
                Key::Up if i == 0 => {
                    up = true;
                    return false;
                }
                Key::Up => (row - 1, c),
                Key::Down => (row + 1, c),
                Key::PageUp => (row - page, c),
                Key::PageDown => (row + page, c),
                Key::Edit(Edit::Home) => (0, c),
                Key::Edit(Edit::End) => (last, c),
                Key::Edit(Edit::Left) => (row, c.saturating_sub(1)),
                Key::Edit(Edit::Right) => (row, (c + 1).min(2)),
                _ => return true,
            };
            to = Some((row.clamp(0, last) as usize, c));
            false
        });
        if up {
            ui.pick(id(if at.is_some_and(|a| a.1 == 0) { "назад" } else { "создать мир" }));
        } else if let Some((i, c)) = to {
            ui.pick(id((PARTS[c], &self.worlds[i].id)));
            self.reveal(ui, i);
        }
    }

    fn board(&mut self, ui: &mut Ui, p: &Plan) -> Option<Deed> {
        let mut deed = header(ui, p);
        let k = p.k;
        let [x, y, w, h] = p.view;
        if !self.error.is_empty() {
            let line = font((19.0 * k).max(12.0), 600, TROUBLE, &[]);
            ui.label([x, p.panel[1] + 124.0 * k, p.wide, 26.0 * k], &self.error, &line, To::Middle);
        }
        if self.worlds.is_empty() {
            let big = font((34.0 * k).max(16.0), 700, CREAM, PRESSED);
            ui.label([x, y + 0.36 * h, p.wide, 48.0 * k], "У тебя пока нет миров", &big, To::Middle);
            let small = font((22.0 * k).max(12.0), 600, SAND, &[]);
            ui.label([x, y + 0.36 * h + 56.0 * k, p.wide, 32.0 * k], "Создай первый — кнопка справа вверху", &small, To::Middle);
            return deed;
        }

        let tall = (self.worlds.len() as f32 * STEP - (STEP - CARD)) * k;
        let shift = ui.scroll_soft(id("миры"), p.view, tall, k);
        let size = {
            let [_, _, w, h] = p.view_of(p.card(0, 0.0));
            let zoom = ui.scale.min(1000.0 / w);
            [(w * zoom).round() as u32, (h * zoom).round() as u32]
        };
        let size = self.previews.settle(size, ui.now);
        let shown = |card: Area| card[1] < y + h && card[1] + card[3] > y;
        let want: Vec<Shot> = self
            .worlds
            .iter()
            .enumerate()
            .filter(|(n, _)| shown(p.card(*n, shift)))
            .map(|(_, w)| Shot { id: w.id.clone(), stamp: w.preview as u64, size })
            .collect();
        self.previews.update(ui, &self.root, &want);

        let (mut tip, now) = (None, Local::now());
        ui.clip([x - 4.0, y - 2.0, w + 4.0, h + 4.0]);
        for (n, world) in self.worlds.iter().enumerate() {
            let card = p.card(n, shift);
            let (play, more) = (p.play(card), p.more(card));
            let names = PARTS.map(|part| id((part, &world.id)));
            let t = ui.touch(names[0], card, true);
            let nested = ui.over(play) || ui.over(more);
            if t.double && !nested || t.click && !ui.events.up[0] {
                deed = Some(Deed::Play(n));
            } else if t.click {
                deed = Some(Deed::Select(n));
            }
            if !shown(card) {
                ui.touch(names[1], play, true);
                ui.touch(names[2], more, true);
                continue;
            }
            let chosen = self.selected.as_ref() == Some(&world.id);
            slab(
                ui,
                card,
                if chosen {
                    &CHOSEN
                } else if t.hover {
                    &HOVER
                } else {
                    &ROW
                },
                k,
            );
            self.previews.show(ui, world, p.view_of(card), size, k);

            // Название и сведения
            let left = card[0] + p.parts[0] + 40.0 * k;
            let room = play[0] - 24.0 * k - left;
            let big = font((40.0 * k).max(15.0), 700, CREAM, PRESSED);
            let about = about(world, now);
            let mut small = font((25.0 * k).max(12.0), 600, SAND, &[]);
            while small.size > 11.0 && ui.measure(&about, &small, None)[0] > room {
                small.size -= 0.5;
            }
            let short = ui.shorten(&world.name, &big, room);
            ui.label([left, card[1] + 32.0 * k, room, 56.0 * k], short.as_deref().unwrap_or(&world.name), &big, To::Left);
            ui.label([left, card[1] + 93.0 * k, room, 38.0 * k], &about, &small, To::Left);
            if short.is_some() && (t.hover && !nested || t.focus) {
                tip = Some((world.name.clone(), [left, card[1]]));
            }

            let look =
                Plank {
                    face: if chosen { BRIGHT } else { PLAY }, lit: BRIGHT, ..plank("Играть").sign(Sign::Play).size(29.0)
                };
            if look.show(ui, names[1], play, k) {
                deed = Some(Deed::Play(n));
            }
            let look = Plank { face: if chosen { BACK } else { PLAY }, lit: BRIGHT, ..plank("") };
            if look.show(ui, names[2], more, k) {
                deed = Some(Deed::More(n));
            }
            dots(ui, more, k);
        }
        ui.unclip();
        // Выбор пришёл на карточку или её кнопку — выбран её мир
        if let Some(f) = ui.focus
            && let Some(w) = self.worlds.iter().find(|w| PARTS.iter().any(|part| f == id((*part, &w.id))))
            && self.selected.as_ref() != Some(&w.id)
        {
            self.selected = Some(w.id.clone());
        }
        if let Some((name, [left, top])) = tip {
            let f = font((22.0 * k).max(13.0), 600, CREAM, &[]);
            let wide = ui.measure(&name, &f, None)[0] + 28.0 * k;
            let area = [left.min(x + p.wide - wide), (top - 22.0 * k).max(y), wide, 44.0 * k];
            slab(ui, area, &PLAIN, k);
            ui.label(area, &name, &f, To::Middle);
        }
        deed
    }

    /// «Переименовать» и «Удалить» у кнопки «…»
    fn more_menu(&mut self, ui: &mut Ui, p: &Plan, world: &str, fresh: bool) {
        let Some(n) = self.worlds.iter().position(|w| w.id == world) else {
            self.more = None;
            return;
        };
        let k = p.k;
        let [bx, by, bw, bh] = p.more(p.card(n, ui.scroll_place(id("миры"))));
        let (w, row, pad) = ((290.0 * k).max(180.0), (60.0 * k).max(36.0), 8.0 * k);
        let h = 2.0 * row + 3.0 * pad;
        let below = by + bh + 8.0 * k;
        let y = if below + h < ui.size[1] - 8.0 { below } else { by - 8.0 * k - h };
        let area = [bx + bw - w, y, w, h];
        ui.above();
        ui.roam(Roam::Mouse);
        if fresh {
            self.more = Some((world.to_owned(), false));
            ui.choose(id("переименовать"));
        }
        board::back(ui, area, k, 0.99);
        let mut act = None;
        for (i, (name, text)) in [("переименовать", "Переименовать"), ("удалить", "Удалить")].into_iter().enumerate()
        {
            let line = [area[0] + pad, y + pad + i as f32 * (row + pad), w - 2.0 * pad, row];
            let lit = if i == 1 { board::DANGER } else { CHOSEN };
            if (Plank { lit, ..plank(text).size(24.0) }).show(ui, id(name), line, k) {
                act = Some(i);
            }
        }
        let escape = ui.events.keys.contains(&Key::Escape);
        let aside = ui.pressed() && !ui.over(area);
        if escape || aside || act.is_some() {
            ui.events.keys.retain(|k| *k != Key::Escape);
            self.more = None;
            ui.hand(id((PARTS[2], world)));
        }
        match act {
            Some(0) => self.show_new(Some(world.to_owned())),
            Some(_) => {
                self.question = Some(Question {
                    title: "Удалить мир?",
                    name: self.worlds[n].name.clone(),
                    text: "Постройки, вещи и весь прогресс будут потеряны.".into(),
                    yes: "Удалить",
                    act: Act::Delete(world.to_owned()),
                    back: Page::Worlds,
                });
                self.show(Page::Ask);
            }
            None => {}
        }
    }

    pub(super) fn new_world(&mut self, ui: &mut Ui) {
        let (mut go, mut back) = (false, false);
        let rename = self.renaming.is_some();
        sheet(ui, "новый мир", 620.0, WALL, Roam::Seen, |f| {
            f.title(if rename { "Переименовать" } else { "Новый мир" }, 6.0);
            f.space(12.0);
            f.rule(rgb(0x9d_a874));
            f.space(18.0);
            go |= f.field("название", "Название", &mut self.name, "Новый мир");
            if !rename {
                f.space(14.0);
                let modes = ["Выживание — блоки добываются", "Творчество — все блоки сразу"];
                if let Some(n) = f.select("режим", "Режим", &modes, usize::from(self.creative)) {
                    self.creative = n == 1;
                }
                f.space(14.0);
                if let Some(n) = f.select("сложность", "Сложность", &LEVELS, self.level) {
                    self.level = n;
                }
                f.space(14.0);
                go |= f.field("зерно", "Зерно мира, если нужно", &mut self.seed, "случайное");
            }
            if !self.error.is_empty() {
                f.space(12.0);
                f.text(&self.error, 18.0, TROUBLE, To::Middle);
            }
            f.space(26.0);
            let name = if rename { "Сохранить" } else { "Создать и играть" };
            let row = [
                ("создать", Plank { face: BRIGHT, lit: BRIGHT, ..plank(name).size(23.0) }),
                ("назад", plank("Отмена").size(23.0)),
            ];
            match f.planks(62.0, &row) {
                Some(0) => go = true,
                Some(_) => back = true,
                None => {}
            }
        });
        if back {
            self.back();
        } else if go {
            self.submit_new();
        }
    }
}

/// Сведения о мире одной строкой: «Выживание • Сегодня, 17:03 · 17 КБ»
fn about(w: &WorldInfo, now: DateTime<Local>) -> String {
    let rest: Vec<String> = [when(w.last_played, now), Some(size_text(w.size))].into_iter().flatten().collect();
    let mode = w.creative.map(|c| if c { "Творчество • " } else { "Выживание • " });
    format!("{}{}", mode.unwrap_or_default(), rest.join(" · "))
}

/// «Сегодня, 14:05», «Вчера, 9:30», «5 декабря, 18:00», «5 декабря 2025, 18:00»
fn when(ms: f64, now: DateTime<Local>) -> Option<String> {
    const MONTHS: [&str; 12] =
        ["января", "февраля", "марта", "апреля", "мая", "июня", "июля", "августа", "сентября", "октября", "ноября", "декабря"];
    let at = Local.timestamp_millis_opt(ms as i64).single().filter(|_| ms > 0.0)?;
    let (d, month) = (at.day(), MONTHS[at.month0() as usize]);
    let day = match (now.date_naive() - at.date_naive()).num_days() {
        0 => "Сегодня".into(),
        1 => "Вчера".into(),
        _ if at.year() == now.year() => format!("{d} {month}"),
        _ => format!("{d} {month} {}", at.year()),
    };
    Some(format!("{day}, {}:{:02}", at.hour(), at.minute()))
}

/// Шапка: «Назад», заголовок и «Создать мир»
fn header(ui: &mut Ui, p: &Plan) -> Option<Deed> {
    let k = p.k;
    let [x, y, w, _] = p.panel;
    let mut deed = None;
    let (back, new) = ([x + 53.0 * k, y + 33.0 * k, 207.0 * k, 64.0 * k], [x + w - 422.0 * k, y + 33.0 * k, 368.0 * k, 65.0 * k]);
    for (name, text, area, face, lit) in
        [("назад", "Назад", back, BACK, CHOSEN), ("создать мир", "Создать мир", new, BRIGHT, BRIGHT)]
    {
        let t = ui.touch(id(name), area, true);
        slab(
            ui,
            area,
            if t.focus {
                &lit
            } else if t.hover && name == "назад" {
                &HOVER
            } else {
                &face
            },
            k,
        );
        if t.focus {
            ui.outline(area, 2.0, forms::GOLD, 8.0 * k);
        }
        let [ax, ay, aw, ah] = area;
        let ay = ay + if t.held { 2.0 * k } else { 0.0 };
        let f = font((28.0 * k).max(13.0), 700, CREAM, PRESSED);
        if name == "назад" {
            ui.shape("назад", &LEFT, [ax + 40.0 * k, ay + (ah - 24.0 * k) / 2.0, 15.0 * k, 24.0 * k], &Look::fill(CREAM));
            ui.label([ax + 75.0 * k, ay, aw - 80.0 * k, ah], text, &f, To::Left);
        } else {
            let (side, thick) = (28.0 * k, (5.0 * k).max(2.0));
            let (cx, cy) = (ax + 59.0 * k + side / 2.0, ay + ah / 2.0);
            ui.fill([cx - side / 2.0, cy - thick / 2.0, side, thick], CREAM);
            ui.fill([cx - thick / 2.0, cy - side / 2.0, thick, side], CREAM);
            ui.label([ax + 111.0 * k, ay, aw - 118.0 * k, ah], text, &f, To::Left);
        }
        if t.click {
            deed = Some(if name == "назад" { Deed::Back } else { Deed::New });
        }
    }
    // Заголовок — по центру окна, а в узком окне — между кнопками
    let text = "Мои миры";
    let (from, to) = (back[0] + back[2] + 14.0 * k, new[0] - 14.0 * k);
    let cell = (8.0 * k).min((to - from) / title_width(text));
    let half = title_width(text) * cell / 2.0;
    let middle = x + w / 2.0;
    let middle = if middle - half < from || middle + half > to { (from + to) / 2.0 } else { middle };
    board::title(ui, text, [middle, y + 65.0 * k], cell);
    let b = ui.border(2.0);
    ui.fill([x + 47.0 * k, y + 123.0 * k, w - 95.0 * k, b], rgb(0x92_a885));
    deed
}

fn dots(ui: &mut Ui, [x, y, w, h]: Area, k: f32) {
    let r = 9.0 * k;
    for n in [-1.0, 0.0, 1.0] {
        let at = [x + w / 2.0 + n * 18.0 * k - r / 2.0, y + (h - r) / 2.0, r, r];
        ui.circle(at, &Look::fill(CREAM).round(r / 2.0));
    }
}

// --- Картинки миров ---

/// Чья картинка, от какой записи и какого размера: соседние миры перепутать нельзя
#[derive(Clone, PartialEq, Eq, Debug)]
struct Shot {
    id: String,
    stamp: u64,
    size: [u32; 2],
}

struct Slot {
    shot: Shot,
    spot: Spot,
}

#[derive(Default)]
struct Queue {
    want: Vec<Shot>,
    doing: Option<Shot>,
    over: bool,
}

/// Читает и уменьшает картинки в стороне. Очередь каждый кадр новая — только то, что сейчас на экране
struct Worker {
    queue: Arc<(Mutex<Queue>, Condvar)>,
    done: Receiver<(Shot, Picture)>,
}

impl Worker {
    fn new(root: &Path) -> Self {
        let queue = Arc::new((Mutex::new(Queue::default()), Condvar::new()));
        let (tell, done) = channel();
        let (line, root) = (queue.clone(), root.to_owned());
        let work = move || {
            loop {
                let mut q = line.0.lock().unwrap_or_else(PoisonError::into_inner);
                q.doing = None;
                while q.want.is_empty() && !q.over {
                    q = line.1.wait(q).unwrap_or_else(PoisonError::into_inner);
                }
                if q.over {
                    return;
                }
                let shot = q.want.remove(0);
                q.doing = Some(shot.clone());
                drop(q);
                let p = make(&root, &shot);
                if tell.send((shot, p)).is_err() {
                    return;
                }
            }
        };
        if let Err(e) = std::thread::Builder::new().name("картинки миров".into()).spawn(work) {
            log::warn!("Картинки миров не загрузятся: {e}");
        }
        Self { queue, done }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.queue.0.lock().unwrap_or_else(PoisonError::into_inner).over = true;
        self.queue.1.notify_all();
    }
}

fn make(root: &Path, shot: &Shot) -> Picture {
    let [w, h] = shot.size;
    let file = (shot.stamp > 0).then(|| std::fs::read(root.join(&shot.id).join(worlds::PREVIEW)).ok()).flatten();
    let saved = file.and_then(|f| read_png(&f)).filter(|p| p.width > 0 && p.height > 0);
    let seed = shot.id.bytes().fold(2_166_136_261_u32, |h, b| (h ^ u32::from(b)).wrapping_mul(16_777_619));
    let mut p = saved.map_or_else(|| stub(seed ^ seed >> 15, w, h), |p| cover(&p, w, h));
    round(&mut p, h as f32 * 0.04);
    p
}

#[derive(Default)]
pub(super) struct Previews {
    slots: Vec<Slot>,
    epoch: u32,
    worker: Option<Worker>,
    /// Размер, который просят, с какого времени, и который рисуют: пока окно тянут за край, картинки не пересчитываются
    asked: ([u32; 2], f64),
    size: [u32; 2],
}

impl Previews {
    /// Экран закрыт: поток больше не нужен, готовые картинки остаются
    pub fn rest(&mut self) {
        self.worker = None;
    }

    fn settle(&mut self, want: [u32; 2], now: f64) -> [u32; 2] {
        if self.asked.0 != want {
            self.asked = (want, now);
        }
        if self.size == [0; 2] || now - self.asked.1 > 0.2 {
            self.size = want;
        }
        self.size
    }

    fn update(&mut self, ui: &mut Ui, root: &Path, want: &[Shot]) {
        if self.epoch != ui.paper.atlas.epoch {
            self.slots.clear();
            self.epoch = ui.paper.atlas.epoch;
        }
        let missing: Vec<Shot> = want.iter().filter(|w| !self.slots.iter().any(|s| s.shot == **w)).cloned().collect();
        if ui.at_once {
            for shot in missing {
                let p = make(root, &shot);
                self.put(ui, shot, &p, want);
            }
            return;
        }
        if missing.is_empty() && self.worker.is_none() {
            return;
        }
        let worker = self.worker.get_or_insert_with(|| Worker::new(root));
        let done: Vec<(Shot, Picture)> = worker.done.try_iter().collect();
        let mut q = worker.queue.0.lock().unwrap_or_else(PoisonError::into_inner);
        let busy = q.doing.clone();
        q.want = missing.into_iter().filter(|s| busy.as_ref() != Some(s) && !done.iter().any(|d| d.0 == *s)).collect();
        if !q.want.is_empty() {
            worker.queue.1.notify_one();
        }
        drop(q);
        for (shot, p) in done {
            self.put(ui, shot, &p, want);
        }
    }

    /// Положить картинку на место той, что давно не видна; первые шестнадцать — на новые места
    fn put(&mut self, ui: &mut Ui, shot: Shot, p: &Picture, want: &[Shot]) {
        const MOST: usize = 16;
        if self.slots.iter().any(|s| s.shot == shot) {
            return;
        }
        let old = self.slots.iter().position(|s| s.spot.size == shot.size && !want.contains(&s.shot));
        if let Some(i) = old.filter(|_| self.slots.len() >= MOST) {
            let Slot { spot, .. } = self.slots.remove(i);
            ui.restore(spot, p);
            self.slots.push(Slot { shot, spot });
        } else if let Some(spot) = ui.paper.atlas.picture(p) {
            self.slots.push(Slot { shot, spot });
        }
    }

    /// Нарисовать картинку мира; ещё не готова — тёмное место
    fn show(&self, ui: &mut Ui, w: &WorldInfo, area: Area, size: [u32; 2], k: f32) {
        let stamp = w.preview as u64;
        let mine = || self.slots.iter().filter(|s| s.shot.id == w.id && s.shot.stamp == stamp);
        let r = area[3] * 0.04;
        match mine().find(|s| s.shot.size == size).or_else(|| mine().next()) {
            Some(s) => {
                ui.turned(s.spot, area, 0.0, None);
                if stamp == 0 {
                    // Снимка ещё нет: на заглушке — знак мира
                    let [sw, sh] = sign_size(ui, Sign::Single, 2.0 * k);
                    let [x, y, w, h] = area;
                    ui.fade(0.75);
                    if let Some(spot) =
                        ui.stored("мир без снимка", [(sw * ui.scale) as u32, (sh * ui.scale) as u32], |w, h| {
                            dreamland_art::front::sign(Sign::Single, w, h)
                        })
                    {
                        ui.picture(spot, [x + (w - sw) / 2.0, y + (h - sh) / 2.0, sw, sh], false);
                    }
                    ui.unfade();
                }
            }
            None => ui.rect(area, &Look::fill(rgb(0x0a_2118)).round(r)),
        }
        ui.inset(area, 1.0, rgba(0xa8_b98c, 0.55), r);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_read_like_speech() {
        let at = |y, m, d, h, min| Local.with_ymd_and_hms(y, m, d, h, min, 0).unwrap();
        let now = at(2026, 12, 31, 18, 0);
        let text = |t: DateTime<Local>| when(t.timestamp_millis() as f64, now).unwrap();
        assert_eq!(text(at(2026, 12, 31, 17, 3)), "Сегодня, 17:03");
        assert_eq!(text(at(2026, 12, 30, 9, 30)), "Вчера, 9:30");
        assert_eq!(text(at(2026, 12, 28, 12, 40)), "28 декабря, 12:40");
        assert_eq!(text(at(2025, 3, 5, 8, 5)), "5 марта 2025, 8:05");
        assert_eq!(when(0.0, now), None);
    }

    /// На 1080p видно ровно четыре карточки; части карточки не налезают друг на друга ни в каком окне
    #[test]
    fn four_cards_fit() {
        let p = Plan::new([1920.0, 1080.0]);
        assert_eq!((p.view[1], p.view[3], p.k), (238.0, 736.0, 1.0));
        assert_eq!((p.view[3] + STEP - CARD) / STEP, 4.0);
        for size in [[1280.0, 720.0], [1920.0, 1080.0], [2560.0, 1080.0], [3440.0, 1440.0], [800.0, 500.0], [1024.0, 768.0]] {
            let p = Plan::new(size);
            let card = p.card(0, 0.0);
            let (view, play, more) = (p.view_of(card), p.play(card), p.more(card));
            assert!(play[0] - (view[0] + view[2]) > 0.2 * p.wide, "{size:?}: названию мало места");
            assert!(play[0] + play[2] < more[0] && more[0] + more[2] < card[0] + card[2], "{size:?}");
            // В самом маленьком окне надписи уже не уменьшить: четвёртая карточка видна наполовину
            let least = if p.k > 0.5 { 3.9 } else { 3.5 };
            assert!((p.view[3] + (STEP - CARD) * p.k) / (STEP * p.k) > least, "{size:?}");
        }
    }
}
