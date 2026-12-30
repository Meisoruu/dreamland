//! Отладка, как в прежней игре: пещеры на экране F3 (F4, Alt+B/N/T) и панель животных и врагов (F9). Клип и лицо
//! овцы меняются только на этом экране, состояние — у всех (команда хоста).

use dreamland_core::blocks::shapes::Blocks;
use dreamland_core::blocks::{AIR, Id, LAVA, MAGMA, is_lava, is_water_source, tables};
use dreamland_core::math::{Point, floor};
use dreamland_core::mobs::cow::{CowAnimation, Expression, grown};
use dreamland_core::mobs::enemies::{Kind, State as FoeState, skeletons};
use dreamland_core::mobs::sheep::State;
use dreamland_core::mobs::sheep::clips::{CLIPS, Clip};
use dreamland_core::mobs::sheep::faces::Face;
use dreamland_core::mobs::sheep::rig::Hitbox;
use dreamland_core::protocol::Cell;
use dreamland_core::protocol::from_client::FromClient;
use dreamland_core::world::caves::{CAVE_BIOMES, VEINS};
use dreamland_core::world::places::Place;
use dreamland_core::world::search::PLACE_FAR;
use glam::{DAffine3, DQuat, DVec3};

use crate::binds::Binds;
use crate::creatures::Beast;
use crate::figure::at;
use crate::light::Rgb;
use crate::mobs::cow::{self, Puppet};
use crate::props::hex;
use crate::session::Session;
use crate::ui::{Area, Font, Look, To, Ui, font, id, rgb, rgba};
use crate::world::World;

/// Клавиши F7 и F8 — о ближайшей овце не дальше
const NEAR: f64 = 16.0;
/// Экран пещер обновляется раз в столько секунд
const CAVES_EVERY: f64 = 0.6;
/// Что искать: шесть видов пещер, каньон, шахта
const CANYON: usize = 6;
const MINE: usize = 7;

/// Здесь можно встать
fn safe(w: &World, x: i32, y: i32, z: i32) -> bool {
    let (t, b) = (tables(), w.get(x, y - 1, z));
    let floor = t.solid[b as usize] != 0 && t.models[b as usize].is_empty() && b != MAGMA;
    floor && w.get(x, y, z) == AIR && w.get(x, y + 1, z) == AIR
}

#[derive(Debug, Default)]
pub struct Caves {
    /// 0 — нет, сводка, карта, разрез, руды
    mode: u8,
    choice: usize,
    found: Option<Cell>,
    hint: String,
    text: String,
    until: f64,
}

impl Caves {
    pub fn press(&mut self, act: &str, s: &mut Session) {
        if s.world.generator.caves.is_none() {
            return;
        }
        self.until = 0.0;
        if act == "caves" {
            self.mode = (self.mode + 1) % if s.host { 5 } else { 2 };
        }
        if self.mode == 0 || !s.host {
            return;
        }
        match act {
            "caveKind" => {
                self.choice = (self.choice + 1) % 8;
                self.found = None;
            }
            "caveFind" => self.search(s),
            "caveGo" => {
                if let Some([x, y, z]) = self.found.filter(|&[x, y, z]| safe(&s.world, x, y, z)) {
                    s.send(FromClient::CaveVisit([x, y, z]));
                }
            }
            _ => {}
        }
    }

    fn search(&mut self, s: &Session) {
        let (w, p, g) = (&s.world, s.player.pos, &s.world.generator);
        let Some(caves) = &g.caves else { return };
        self.found = None;
        let mine = (self.choice == MINE).then(|| g.locate(Place::Mine, p.x, p.z, PLACE_FAR));
        let mine = match mine {
            Some(None) => return,
            Some(Some(m)) => Some((m.x, m.y, m.z)),
            None => None,
        };
        let mut best = f64::INFINITY;
        for (cx, cz) in w.chunks_ready() {
            for (x, z) in (0..256).map(|i| (cx * 16 + (i & 15), cz * 16 + (i >> 4))) {
                let d = (f64::from(x) - p.x).powi(2) + (f64::from(z) - p.z).powi(2);
                if d >= best || mine.is_some_and(|(a, _, b)| f64::from(x - a).hypot(f64::from(z - b)) > 3.0) {
                    continue;
                }
                let h = g.column(x, z).h;
                if self.choice == CANYON && caves.field(g, x, z, h).name != "Каньон" {
                    continue;
                }
                for y in mine.map_or(3..=h - 3, |(_, y, _)| y + 1..=y + 1) {
                    let wrong = self.choice < CANYON && usize::from(caves.climate(g, x, y, z).id) != self.choice;
                    let far = d + (f64::from(y) - p.y).powi(2);
                    if safe(w, x, y, z) && !wrong && far < best {
                        best = far;
                        self.found = Some([x, y, z]);
                    }
                }
            }
        }
        self.hint = match (self.found, mine) {
            (Some([x, y, z]), _) => format!("{x} {y} {z}"),
            (None, Some((x, y, z))) => format!("Шахта вне загруженной области {x} {y} {z}"),
            _ => "В загруженных чанках нет безопасной точки".into(),
        };
    }

    /// Вместо обычного экрана F3; None — пещеры не включены
    pub fn text(&mut self, s: &Session, binds: &Binds, now: f64) -> Option<&str> {
        if self.mode == 0 {
            return None;
        }
        if now >= self.until {
            self.until = now + CAVES_EVERY;
            self.text = self.write(s, binds);
        }
        Some(&self.text)
    }

    fn write(&self, s: &Session, binds: &Binds) -> String {
        let (w, g) = (&s.world, &s.world.generator);
        let p = s.player.pos;
        let [x, y, z] = [floor(p.x), floor(p.y), floor(p.z)];
        let h = g.column(x, z).h;
        let Some(caves) = &g.caves else { return String::new() };
        let c = caves.climate(g, x, y, z);
        let hall = caves.field(g, x, z, h).name;
        let level = match () {
            () if y < 6 => "нижний",
            () if y < 10 => "глубинный",
            () if h - y < 6 => "поверхностный",
            () => "средний",
        };
        let mode = ["", "Сводка", "Карта", "Разрез", "Руды"][usize::from(self.mode)];
        let name = CAVE_BIOMES.get(usize::from(c.id)).copied().unwrap_or("—");
        let (chunks, bytes) = w.weight();
        let mut out = format!(
            "{} · Пещеры · {mode}\nГлубина {} · {name} · {level}\nСвет {} + {} · влажность {:.2} · температура {:.2}\n{}\n\
             {chunks} цельных чанков · массивы {:.1} МиБ · источников в чанке {}",
            binds.label("caves", false),
            (h - y).max(0),
            w.light(x, y, z),
            w.block_light(x, y, z),
            c.m,
            c.t,
            if hall.is_empty() { "Вне зала" } else { hall },
            bytes as f64 / 1_048_576.0,
            w.count(x, z, |b| is_water_source(b) || b == LAVA),
        );
        if !s.host {
            return out;
        }
        let kind = CAVE_BIOMES.get(self.choice).copied().unwrap_or(["Каньон", "Шахта"][usize::from(self.choice == MINE)]);
        let keys = binds.text(&format!("{{caveKind}}: {kind} · {{caveFind}}: поиск · {{caveGo}}: перейти"));
        out += &format!("\n{keys}\n{}", self.hint);
        if self.mode < 2 {
            return out;
        }
        let solid = |b: Id| tables().solid[b as usize] != 0;
        for j in (-12..=12).rev() {
            out.push('\n');
            for i in -24..=24 {
                let (dy, dz) = if self.mode == 3 { (j, 0) } else { (0, -j) };
                let b = w.loaded(x + i, y + dy, z + dz);
                out.push(match b {
                    _ if i == 0 && j == 0 => '@',
                    None => ' ',
                    Some(b) if VEINS.iter().any(|v| v.0 == b) => '*',
                    _ if self.mode == 4 => '·',
                    Some(b) if is_lava(b) => '!',
                    Some(b) if is_water_source(b) => '~',
                    Some(b) if solid(b) => '█',
                    _ => '·',
                });
            }
        }
        out
    }
}

/// Следующее лицо или клип ближайшей овцы — только у себя; `back` — снова как у всех
pub fn cycle(s: &mut Session, binds: &Binds, face: bool, back: bool) -> Option<i32> {
    let Some(id) = s.herd.nearest(s.player.pos, NEAR) else {
        s.say("Рядом нет овец (ближе 16 блоков).");
        return None;
    };
    let b = s.herd.list.get(&id)?;
    let text = if face {
        let next = (b.body.show.forced.map_or(b.face, |f| f.0) as usize + 1) % Face::ALL.len();
        let shown = s.herd.set_face(id, (!back).then(|| Face::ALL[next]))?;
        if back {
            format!("Овца {id}: лицо снова как у всех ({}).", shown.name())
        } else {
            let more = "{sheepFace} — дальше, {sheepFaceOff} — как было (видно только вам; всем — /face имя).";
            format!("Овца {id}: лицо «{}». {}", shown.name(), binds.text(more))
        }
    } else {
        let next = b.forced.map_or(0, |(c, _)| (c as usize + 1) % Clip::BASE);
        let shown = s.herd.set_clip(id, (!back).then(|| Clip::ALL[next]), 4.0)?;
        if back {
            format!("Овца {id}: снова как у всех ({}).", CLIPS.list[shown as usize].name)
        } else {
            let more = "{sheepAnim} — дальше, {sheepAnimOff} — как у всех (видно только вам).";
            format!("Овца {id}: клип «{}». {}", CLIPS.list[shown as usize].name, binds.text(more))
        }
    };
    s.say(text);
    Some(id)
}

/// Что играет у животного: основной клип и верхний слой
fn playing(id: i32, b: &Beast, now: f64) -> String {
    if let Some(cow) = &b.cow {
        return format!("№{id} {}", cow.about(now).lines().next().unwrap_or_default());
    }
    let [base, upper] = b.body.clips();
    let name = |c: Option<usize>| c.map(|c| CLIPS.list[c].name.as_str());
    let upper = name(upper).map_or(String::new(), |u| format!(" + {u}"));
    format!("№{id} {} · {}{upper}", State::ALL[b.state].name(), name(base).unwrap_or("—"))
}

/// Подпись над животным
pub fn tag(ui: &mut Ui, s: &Session, id: i32) {
    let Some(b) = s.herd.list.get(&id) else { return };
    let Some([x, y]) = s.on_screen(Point::new(b.at.x, b.at.y + 1.75, b.at.z), ui.size) else { return };
    let f = Font { line: 1.4, ..font(13.0, 600, rgb(0xff_e9a8), &[]) };
    let text = playing(id, b, s.herd.clock);
    let [w, h] = ui.measure(&text, &f, None);
    let area = [(x - w / 2.0 - 8.0).round(), (y - h - 4.0).round(), w + 16.0, h + 4.0];
    ui.rect(area, &Look::fill(rgba(0x14_141e, 0.72)).round(6.0));
    ui.text([area[0] + 8.0, area[1] + 2.0], &text, &f);
}

/// Панель F9: выбрать овцу, включить ей состояние, клип или лицо; создать врага и показать, что он видит
#[derive(Debug)]
pub struct Panel {
    pub open: bool,
    id: Option<i32>,
    state: usize,
    clip: usize,
    face: usize,
    seconds: u32,
    boxes: bool,
    /// Скелет выбранной коровы
    bones: bool,
    paths: bool,
    ranges: bool,
    /// Просили мир без агрессии, сервер ещё не ответил
    asked: Option<bool>,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            open: false,
            id: None,
            state: 0,
            clip: 0,
            face: 0,
            seconds: 4,
            boxes: false,
            bones: false,
            paths: false,
            ranges: false,
            asked: None,
        }
    }
}

const FOES: [Kind; 4] = [Kind::Dusk, Kind::Rustle, Kind::Crag, Kind::Skeleton];
const INK: [u8; 4] = rgb(0xee_eeee);
const DIM: [u8; 4] = rgb(0x99_aaaa);
const TEXT: Font = Font { line: 1.5, ..font(13.0, 400, INK, &[]) };
const WIDTH: f32 = 360.0;

/// Строка панели: кнопки и подписи одна за другой, не влезла — на следующую
pub(crate) struct Flow {
    pub left: f32,
    pub x: f32,
    pub y: f32,
}

impl Flow {
    fn place(&mut self, w: f32) -> Area {
        if self.x + w > self.left + WIDTH - 24.0 && self.x > self.left {
            self.line();
        }
        let area = [self.x, self.y, w, 25.0];
        self.x += w + 5.0;
        area
    }

    pub fn line(&mut self) {
        (self.x, self.y) = (self.left, self.y + 30.0);
    }

    fn label(&mut self, ui: &mut Ui, text: &str, f: &Font) {
        let w = ui.measure(text, f, None)[0];
        let area = self.place(w);
        ui.label(area, text, f, To::Left);
    }

    pub fn button(&mut self, ui: &mut Ui, text: &str, on: bool) -> bool {
        let w = ui.measure(text, &TEXT, None)[0] + 16.0;
        let area = self.place(w);
        let t = ui.touch(id(("отладка", text)), area, false);
        let fill = if t.hover && on { rgb(0x3b_4256) } else { rgb(0x2c_3140) };
        ui.rect(area, &Look::fill(fill).edge(1.0, rgb(0x4a_5168)).round(6.0));
        ui.label(area, text, &Font { color: if on { INK } else { DIM }, ..TEXT }, To::Middle);
        t.click && on
    }

    pub fn tick(&mut self, ui: &mut Ui, text: &str, value: bool, on: bool) -> bool {
        let w = ui.measure(text, &TEXT, None)[0] + 19.0;
        let area = self.place(w);
        let mark = [area[0], area[1] + 6.0, 13.0, 13.0];
        let t = ui.touch(id(("отладка", text)), area, false);
        ui.rect(mark, &Look::fill(if value { rgb(0x6f_a8ff) } else { rgb(0x2c_3140) }).edge(1.0, rgb(0x9a_a0b0)).round(2.0));
        ui.text([area[0] + 18.0, area[1] + 3.0], text, &Font { color: if on { INK } else { DIM }, ..TEXT });
        t.click && on
    }

    fn list(&mut self, ui: &mut Ui, name: &str, rows: &[&str], at: &mut usize) {
        let area = self.place(120.0);
        let [x, y, w, h] = area;
        ui.rect(area, &Look::fill(rgb(0x2c_3140)).edge(1.0, rgb(0x4a_5168)).round(6.0));
        ui.label([x + 8.0, y, w - 26.0, h], rows.get(*at).copied().unwrap_or_default(), &TEXT, To::Left);
        ui.shape("стрелка", &crate::forms::ARROW, [x + w - 15.0, y + h / 2.0 - 2.5, 8.0, 5.0], &Look::fill(INK));
        if let Some(n) = ui.list(id(("отладка", name)), area, rows, *at, &TEXT, rgb(0x2c_3140)) {
            *at = n;
        }
    }

    pub fn note(&mut self, ui: &mut Ui, text: &str) {
        self.label(ui, text, &TEXT);
    }

    /// Заголовок и клавиша справа от него
    pub fn title(&mut self, ui: &mut Ui, title: &str, key: &str) {
        ui.text([self.left, self.y], title, &Font { weight: 700, ..TEXT });
        let small = Font { size: 12.0, color: DIM, ..TEXT };
        ui.label([self.left, self.y, WIDTH - 24.0, 20.0], key, &small, To::Right);
        self.y += 26.0;
    }

    /// Сведения на светлой подложке
    pub fn info(&mut self, ui: &mut Ui, text: &str) {
        let f = Font { line: 1.45, mono: true, ..font(12.0, 400, INK, &[]) };
        let wide = WIDTH - 24.0;
        let h = ui.measure(text, &f, Some(wide - 16.0))[1];
        ui.rect([self.left, self.y, wide, h + 12.0], &Look::fill(rgba(0xff_ffff, 0.06)).round(6.0));
        ui.block([self.left + 8.0, self.y + 6.0], text, &f, wide - 16.0);
        (self.x, self.y) = (self.left, self.y + h + 18.0);
    }
}

/// Клип, лицо, пауза, кадр и скорость коровы — только на этом экране. `studio` — просмотрщик: сервера у него нет
pub(crate) fn cow_controls(ui: &mut Ui, f: &mut Flow, cow: &mut Puppet, now: f64, studio: bool) {
    f.note(ui, "Клип:");
    let mut clips = vec!["как у всех"];
    clips.extend(CowAnimation::ALL.map(CowAnimation::name));
    let from = usize::from(studio);
    let was = cow.studio.anim.map_or(0, |a| a as usize + 1);
    let mut at = was.saturating_sub(from);
    f.list(ui, "клип коровы", &clips[from..], &mut at);
    if at + from != was {
        cow.studio.speed = 1.0;
        cow.try_on((at + from).checked_sub(1).map(|n| CowAnimation::ALL[n]), now);
    }
    f.note(ui, "Лицо:");
    let mut faces = vec!["как в клипе"];
    faces.extend(Expression::ALL.map(Expression::name));
    let mut face = cow.studio.face.map_or(0, |e| e as usize + 1);
    f.list(ui, "лицо коровы", &faces, &mut face);
    cow.studio.face = face.checked_sub(1).map(|n| Expression::ALL[n]);
    f.line();
    let mut step = 0;
    if f.button(ui, "◀ кадр", true) {
        step = -1;
    }
    let mine = cow.studio.anim.is_some();
    let stopped = mine && cow.studio.speed == 0.0;
    if f.button(ui, if stopped { "идёт" } else { "пауза" }, true) {
        if !mine {
            cow.frame_step(0, now);
        }
        cow.studio.speed = if stopped { 1.0 } else { 0.0 };
    }
    if f.button(ui, "кадр ▶", true) {
        step = 1;
    }
    if step != 0 {
        cow.frame_step(step, now);
    }
    for (name, k) in [("×¼", 0.25), ("×½", 0.5), ("×1", 1.0), ("×2", 2.0)] {
        if f.button(ui, name, mine) {
            cow.studio.speed = k;
        }
    }
}

impl Panel {
    /// F9: открыть или закрыть. Открыта — курсор свободен
    pub fn toggle(&mut self, s: &mut Session) {
        self.open = !self.open;
        s.loose = self.open;
        s.send(FromClient::EnemyDebug { open: self.open, aggressive: None, spawn: None });
        if self.open && self.id.is_none_or(|id| !s.herd.list.contains_key(&id)) {
            self.id = s.aimed_beast().or_else(|| s.herd.nearest(s.player.pos, f64::INFINITY));
        }
    }

    /// Номер овцы, над которой висит подпись
    pub fn watched(&self) -> Option<i32> {
        self.id.filter(|_| self.open)
    }

    pub fn draw(&mut self, ui: &mut Ui, s: &mut Session, binds: &Binds) {
        if !self.open {
            return;
        }
        let left = ui.size[0] - 12.0 - WIDTH;
        let name = id("панель отладки");
        let tall = ui.height(name).unwrap_or(480.0);
        let box_ = [left, 12.0, WIDTH, tall.min(ui.size[1] * 0.88)];
        ui.rect(box_, &Look::fill(rgba(0x12_141c, 0.88)).round(10.0));
        // Щелчок мимо панели возвращает курсор игре
        if ui.pressed() && !ui.over(box_) && !ui.list_shown() {
            s.loose = false;
        }
        let up = ui.scroll(name, box_, tall);
        let mut f = Flow { left: left + 12.0, x: left + 12.0, y: 22.0 - up };
        self.foes(ui, s, binds, &mut f);
        self.flock(ui, s, binds, &mut f);
        let end = f.y + up - 12.0 + 6.0;
        ui.unclip();
        ui.keep_height(name, end);
    }

    fn foes(&mut self, ui: &mut Ui, s: &mut Session, binds: &Binds, f: &mut Flow) {
        f.title(ui, "Противники", &binds.text("{mobs}"));
        for kind in FOES {
            if f.button(ui, kind.species(false).name, s.host) {
                s.send(FromClient::EnemyDebug { open: true, aggressive: None, spawn: Some(kind) });
            }
        }
        f.line();
        self.boxes ^= f.tick(ui, "Хитбоксы", self.boxes, true);
        self.paths ^= f.tick(ui, "Путь", self.paths, true);
        self.ranges ^= f.tick(ui, "Обзор", self.ranges, true);
        if self.asked == Some(s.foes.aggressive) {
            self.asked = None;
        }
        let calm = !self.asked.unwrap_or(s.foes.aggressive);
        if f.tick(ui, "Без агрессии", calm, s.host) {
            self.asked = Some(calm);
            s.send(FromClient::EnemyDebug { open: true, aggressive: Some(calm), spawn: None });
        }
        f.line();
        let mut text = format!("Активно: {} · ИИ {} мс", s.foes.count, s.foes.ms);
        for (id, m) in &s.foes.list {
            let to = match m.target {
                0 => "—".into(),
                t if t < 0 => format!("овца {}", -t),
                t => format!("игрок {t}"),
            };
            text += &format!("\n#{id} {} {} HP · {} → {to}", m.species().name, m.hp, m.state.key());
        }
        f.info(ui, &text);
    }

    fn flock(&mut self, ui: &mut Ui, s: &mut Session, binds: &Binds, f: &mut Flow) {
        f.title(ui, "Животные — отладка", &binds.text("{mobs} — закрыть"));
        f.label(ui, "Овца:", &TEXT);
        if f.button(ui, "под прицелом", true) && s.aimed_beast().is_some() {
            self.id = s.aimed_beast();
        }
        if f.button(ui, "ближайшая", true) {
            self.id = s.herd.nearest(s.player.pos, f64::INFINITY);
            if self.id.is_none() {
                s.say("Рядом нет овец.");
            }
        }
        let step = i32::from(f.button(ui, "▶", true)) - i32::from(f.button(ui, "◀", true));
        if step != 0 {
            let near = s.herd.by_distance(s.player.pos);
            let at = near.iter().position(|&id| Some(id) == self.id);
            let next = at.map_or(0, |i| i as i32 + step).rem_euclid(near.len().max(1) as i32);
            self.id = near.get(next as usize).copied().or(self.id);
        }
        f.line();
        let info = self.id.and_then(|id| s.herd.list.get(&id).map(|b| about(id, b, s.herd.clock, s.player.pos)));
        f.info(ui, info.as_deref().unwrap_or("Овца не выбрана (или ушла)."));
        let picked = self.id.filter(|id| s.herd.list.contains_key(id));
        let clock = s.herd.clock;
        if let Some((id, cow)) = picked.and_then(|id| Some((id, s.herd.list.get_mut(&id)?.cow.as_mut()?))) {
            let mut order = None;
            cow_controls(ui, f, cow, clock, false);
            f.line();
            f.note(ui, "У всех (хост):");
            for name in ["Eat_Loop", "LieDown", "Moo", "Curious", "Hurt", "Run"] {
                if f.button(ui, name, s.host) {
                    order = Some(format!("/sheepstate {id} {name}"));
                }
            }
            f.line();
            self.boxes ^= f.tick(ui, "Хитбокс", self.boxes, true);
            self.bones ^= f.tick(ui, "Скелет", self.bones, true);
            f.line();
            if let Some(order) = order {
                s.command(&order);
            }
            return;
        }
        f.label(ui, "Состояние:", &TEXT);
        f.list(ui, "состояние", &State::ALL.map(State::name), &mut self.state);
        if f.button(ui, "включить", true)
            && let Some(id) = picked
        {
            s.command(&format!("/sheepstate {id} {}", State::ALL[self.state].name()));
        }
        f.line();
        f.label(ui, "Клип:", &TEXT);
        let clips: Vec<&str> = CLIPS.list[..Clip::BASE].iter().map(|c| c.name.as_str()).collect();
        f.list(ui, "клип", &clips, &mut self.clip);
        self.seconds -= u32::from(f.button(ui, "−", self.seconds > 1));
        f.label(ui, &format!("{} с", self.seconds), &TEXT);
        self.seconds += u32::from(f.button(ui, "+", self.seconds < 60));
        if f.button(ui, "проиграть", true)
            && let Some(id) = picked
        {
            s.herd.set_clip(id, Some(Clip::ALL[self.clip]), self.seconds.into());
            s.say(format!("Овца {id}: клип «{}» (у вас).", clips[self.clip]));
        }
        if f.button(ui, "как у всех", true)
            && let Some(id) = picked
        {
            s.herd.set_clip(id, None, 0.0);
        }
        f.line();
        f.label(ui, "Лицо:", &TEXT);
        f.list(ui, "лицо", &Face::ALL.map(Face::name), &mut self.face);
        let set = f.button(ui, "поставить", true);
        if (f.button(ui, "снять", true) || set)
            && let Some(id) = picked
        {
            let face = Face::ALL[self.face];
            s.herd.set_face(id, set.then_some(face));
            if set {
                s.say(format!("Овца {id}: лицо «{}» (у вас).", face.name()));
            }
        }
        f.line();
        let note = "Клип и лицо — только у вас; состояние — у всех (команда хоста).";
        let small = Font { size: 12.0, color: DIM, ..TEXT };
        f.y += ui.block([f.left, f.y], note, &small, WIDTH - 24.0) + 10.0;
    }

    /// Хитбоксы, путь и обзор врагов — линиями поверх мира
    pub fn lines(&self, s: &Session, mut line: impl FnMut([f64; 3], [f64; 3], Rgb)) {
        const ARC: i32 = 48;
        if !self.open {
            return;
        }
        if let Some((b, cow)) = self.id.and_then(|id| s.herd.list.get(&id)).and_then(|b| Some((b, b.cow.as_ref()?))) {
            let place = cow::place(at(b.at), b.yaw, grown(b.young));
            if self.bones {
                for (a, b) in cow.sticks() {
                    line(place.transform_point3(a).to_array(), place.transform_point3(b).to_array(), hex(0x43_ffa5));
                }
            }
            if self.boxes {
                let turn = DAffine3::from_rotation_translation(DQuat::from_rotation_y(b.yaw), at(b.at));
                for (a, b) in edges(b.hitbox()) {
                    line(turn.transform_point3(a).to_array(), turn.transform_point3(b).to_array(), hex(0xff_6843));
                }
            }
        }
        for m in s.foes.list.values() {
            let Point { x, y, z } = m.at;
            let (h, r) = m.size();
            if self.boxes {
                for (i, j) in [(-r, -r), (-r, r), (r, -r), (r, r)] {
                    line([x + i, y, z + j], [x + i, y + h, z + j], hex(0xff_6843));
                    for k in [y, y + h] {
                        let to = if i == j { [x - i, k, z + j] } else { [x + i, k, z - j] };
                        line([x + i, k, z + j], to, hex(0xff_6843));
                    }
                }
            }
            if self.paths {
                let mut last = [x, y + 0.12, z];
                for q in m.route.iter().flat_map(|r| r.iter()) {
                    let next = [q.x, q.y + 0.12, q.z];
                    line(last, next, hex(0x43_ffa5));
                    last = next;
                }
            }
            if self.ranges {
                // Груда костей видит только перед собой: рисуем её сектор обзора, у остальных — круг
                let lies = m.state == FoeState::Bones;
                let (sight, arc) = if lies {
                    (skeletons::DETECT, skeletons::FOV.to_radians())
                } else {
                    (m.species().sight, std::f64::consts::TAU)
                };
                let at = |i: i32| {
                    let a = m.yaw + (f64::from(i) / f64::from(ARC) - 0.5) * arc;
                    [x + sight * a.sin(), y + 0.18, z + sight * a.cos()]
                };
                for i in 0..ARC {
                    line(at(i), at(i + 1), hex(0xff_d761));
                }
                for i in [0, ARC].into_iter().filter(|_| lies) {
                    line([x, y + 0.18, z], at(i), hex(0xff_d761));
                }
            }
        }
    }
}

/// Рёбра коробки
pub fn edges(b: Hitbox) -> impl Iterator<Item = (DVec3, DVec3)> {
    let corner = move |k: usize| DVec3::new(b.x[k & 1], b.y[k >> 1 & 1], b.z[k >> 2]);
    let ends = (0..8usize).flat_map(|k| (0..3).filter(move |a| k >> a & 1 == 0).map(move |a| (k, k | 1 << a)));
    ends.map(move |(a, b)| (corner(a), corner(b)))
}

fn about(id: i32, b: &Beast, now: f64, me: Point) -> String {
    if let Some(cow) = &b.cow {
        let state = if b.died.is_some() { "погибла" } else { State::ALL[b.state].name() };
        return format!("№ {id} · корова · {:.1} бл. от вас · {state}\n{}", b.at.distance(me), cow.about(now));
    }
    let g = &b.seg;
    let own = b.forced.map_or(String::new(), |(c, _)| format!(" · клип у вас: {}", CLIPS.list[c as usize].name));
    let path = if g.speed > 0.0 { format!("к ({:.1}, {:.1}), {} бл/с", g.tx, g.tz, g.speed) } else { "стоит".into() };
    format!(
        "№ {id} · {:.1} бл. от вас{}\nсостояние: {}{own}\nклип: {} (от сервера: {})\nлицо: {} (сервер: {})\n\
         путь: {path} · взгляд: {}",
        b.at.distance(me),
        if b.died.is_some() { " · погибла" } else { "" },
        State::ALL[b.state].name(),
        playing(id, b, now).split(" · ").nth(1).unwrap_or("—"),
        CLIPS.list[b.clip as usize].name,
        b.shown.name(),
        b.face.name(),
        if b.look == 0 { "—".into() } else { b.look.to_string() },
    )
}
