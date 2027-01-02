//! Окно инвентаря. Слева вкладки: рюкзак, рецепты, блоки (только в творческом режиме), настройки. Во вкладке рюкзака —
//! фигурка игрока, снаряжение, создание 2×2, рюкзак, карманы и панель. Верстак и сундук открывают то же окно со своей
//! страницей. Окно ничего не решает само: действие уходит наверх, инвентарь и сервер — дело игры.

use dreamland_art::vector::{self, Stroke};
use dreamland_core::items::gear::{self, GEAR, WORN_NAMES};
use dreamland_core::items::inventory::{
    ARMOR_START, Action, Button, CHEST_POCKETS, CRAFT_START, From, HOTBAR, Inventory, MAIN_END, POCKET_START, RESULT,
};
use dreamland_core::items::stations::{self, Station, can_craft, count_for};
use dreamland_core::items::{HOW_TO, Item, RECIPES, Stack};

use crate::binds::Binds;
use crate::field::Field;
use crate::hud::{self, COUNT, DROP, EASE_OUT, ease};
use crate::session::{Chest, Session, Window};
use crate::text::Piece;
use crate::ui::{Area, Color, Cursor, Font, Id, Look, Shadow, To, Ui, font, id, piece, rgb, rgba};

const GOLD: Color = rgb(0xef_c77b);
const CREAM: Color = rgb(0xff_f1d1);
const PALE: Color = rgb(0xf2_ead4);
const GREEN: Color = rgb(0xc9_d9b1);
const HEAD: Color = rgb(0xff_e1a0);
const LINE: Color = rgb(0x17_2b24);
const CARVED: &[Shadow] = &[(0.0, 2.0, rgb(0x17_2a23), 0.0)];
const THIN: &[Shadow] = &[(1.0, 1.0, rgb(0), 0.0), (-1.0, -1.0, rgb(0), 0.0)];
/// Полоса прокрутки забирает место у содержимого
const BAR: f32 = 17.0;
/// Сколько держится подсказка «не получилось», с
const NOTE: f64 = 2.6;
/// Страница проявляется за столько
const APPEAR: f64 = 0.15;
/// Через сколько видна подсказка вкладки
const DELAY: f64 = 0.5;

const KINDS: [&str; 8] = ["Все", "Строительство", "Инструменты", "Фермерство", "Еда", "Декорации", "Ресурсы", "Снаряжение"];

/// Что сделать с предметом — в подсказке у указателя
const NOTES: [(&str, &str); 21] = [
    ("wheat", "Корм для овец и коров"),
    ("seeds", "Посев пшеницы и корм для куриц"),
    ("tomato_seed", "Посадите на грядку"),
    ("egg", "Бросьте или пожарьте в печи"),
    ("milk", "Снимает отравление"),
    ("bucket", "Вода или дойка коровы"),
    ("water_bucket", "Полив грядки или разлив воды"),
    ("fertilizer", "Ускоряет рост"),
    ("poop", "Удобрение. А ещё её можно бросить"),
    ("snowball", "Можно бросить. Восемь — блок снега на верстаке"),
    ("potato", "Посадите или запеките"),
    ("carrot", "Можно посадить"),
    ("tomato", "Даёт семена на верстаке"),
    ("apple", "Для яблочного пирога"),
    ("bear_hide", "Для ковра на верстаке"),
    ("bear_rug", "Кладётся на пол или вешается на стену"),
    ("oak_sapling", "Посадите на землю, вырастет дерево"),
    ("birch_sapling", "Посадите на землю, вырастет дерево"),
    ("spruce_sapling", "Посадите на землю, на снежной вырастет ель в снегу"),
    ("acacia_sapling", "Посадите на землю, вырастет дерево"),
    ("willow_sapling", "Посадите на землю, вырастет дерево"),
];

// Значки вкладок и снаряжения: 24 × 24, свои
const BAG: &[Stroke] = &[
    Stroke::Path("M8 7V5a4 4 0 0 1 8 0v2", 2.0),
    Stroke::Rect([4.0, 7.0, 16.0, 14.0], 3.0, 2.0),
    Stroke::Path("M8 13h8v4H8z", 0.0),
];
const BOOK: &[Stroke] = &[
    Stroke::Path("M4 5h7a2 2 0 0 1 2 2v13a2 2 0 0 0-2-2H4z M20 5h-5a2 2 0 0 0-2 2v13a2 2 0 0 1 2-2h5z", 2.0),
    Stroke::Path("M6 9h4M6 12h4M15 9h3M15 12h3", 1.5),
];
const CUBE: &[Stroke] = &[
    Stroke::Path("M12 3l8 4.5v9L12 21l-8-4.5v-9z", 2.0),
    Stroke::Path("M4 7.5l8 4.5 8-4.5M12 12v9", 2.0),
    Stroke::Path("M8 9.8v4.5M16 9.8v4.5", 1.2),
];
const SUN: &[Stroke] = &[
    Stroke::Circle(12.0, 12.0, 3.2, 2.0),
    Stroke::Round(
        "M12 2.5v3M12 18.5v3M2.5 12h3M18.5 12h3M5.3 5.3l2.1 2.1M16.6 16.6l2.1 2.1M5.3 18.7l2.1-2.1M16.6 7.4l2.1-2.1",
        2.4,
    ),
];
const WORN: [(&str, &[Stroke]); 4] = [
    ("каска", &[Stroke::Path("M5 15V11a7 7 0 0 1 14 0v4h-3v-3H8v3z", 1.6)]),
    ("рубаха", &[Stroke::Path("M8 4l4 2 4-2 4 3-2 4h-1v9H7v-9H6L4 7z", 1.6)]),
    ("штаны", &[Stroke::Path("M7 4h10v16h-4l-1-9-1 9H7z", 1.6)]),
    ("сапоги", &[Stroke::Path("M6 5h4v10h2v4H5zM14 5h4v14h-7v-4h3z", 1.6)]),
];
const TICK: [[f32; 2]; 6] = [[0.0, 0.55], [0.16, 0.38], [0.38, 0.62], [0.84, 0.08], [1.0, 0.24], [0.38, 0.95]];
const CHEVRON: [[f32; 2]; 6] = [[0.0, 0.2], [0.14, 0.0], [0.5, 0.62], [0.86, 0.0], [1.0, 0.2], [0.5, 1.0]];

/// Раздел предмета: номер в [`KINDS`]
fn kind(item: Item) -> usize {
    let (name, info) = (item.name(), item.info());
    let any = |list: &[&str]| list.iter().any(|w| name.contains(w));
    if info.wear.is_some() {
        7
    } else if info.tool.is_some() {
        2
    } else if info.good.is_some_and(|g| g.food > 0) || name == "egg" {
        4
    } else if any(&["bucket", "wheat", "seed", "fertilizer", "poop", "trough", "composter", "hay", "scarecrow"]) {
        3
    } else if name.ends_with("pot")
        || any(&["poppy", "flower", "fern", "bush", "daisy", "tall_grass", "torch", "_sapling"])
        || ["steppe_grass", "reeds", "lavender", "tulip", "fly_agaric", "lily_pad"].contains(&name)
    {
        5
    } else if info.block.is_some() {
        1
    } else {
        6
    }
}

/// Подсказка у указателя: название, сколько и что с этим делать
fn about(st: &Stack) -> String {
    let (name, info) = (st.item.name(), st.item.info());
    let food = info.good.filter(|g| g.food > 0);
    let hint = NOTES.iter().find(|n| n.0 == name).map(|n| n.1).or_else(|| gear::of(st.item).map(|g| g.hint));
    let hint = hint.unwrap_or(match food {
        _ if ["beef", "mutton", "chicken"].contains(&name) => "Сырое мясо, риск отравления",
        Some(_) => "Удерживайте для еды",
        None => "",
    });
    let mut parts = Vec::new();
    if !hint.is_empty() {
        parts.push(hint.to_owned());
    }
    if let Some(g) = food {
        parts.push(format!("Голод +{} · Насыщение +{}", g.food, g.saturation));
    }
    if let Some(uses) = info.tool.map(|t| t.uses).filter(|&n| n > 0) {
        parts.push(format!("Прочность {}/{uses}", uses.saturating_sub(st.d)));
    }
    let title = if st.n > 1 { format!("{} × {}", info.title, st.n) } else { info.title.clone() };
    if parts.is_empty() { title } else { format!("{title} — {}", parts.join(" · ")) }
}

/// Не хватает на рецепт сетки: камень годится вместо булыжника
fn lacks(inv: &Inventory, pattern: &[&[Option<&'static str>]]) -> bool {
    let needs: Vec<&str> = pattern.iter().flat_map(|r| r.iter()).flatten().copied().collect();
    needs.iter().any(|&need| {
        let stone = if need == "cobblestone" { inv.count(Item::of("stone")) } else { 0 };
        inv.count(Item::of(need)) + stone < needs.iter().filter(|&&n| n == need).count() as u32
    })
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Tab {
    Bag,
    Recipes,
    Blocks,
    Station(Station),
    Chest,
}

/// Что сделать
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Deed {
    Bag(Action),
    /// Ячейка открытого сундука; None — всю стопку сразу
    Chest(usize, Option<Button>),
    Craft(&'static str),
    Close,
    Settings,
}

/// Фигурка игрока в окне: где она, какой по счёту прямоугольник за ней последний и куда смотрит
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Portrait {
    /// Точки экрана
    pub area: Area,
    pub over: usize,
    /// Вбок и вверх
    pub turn: [f64; 2],
}

/// Угол зрения на фигурку, градусов
pub const FOV: f64 = 30.0;

/// Нажали «взять» или «половину»
#[derive(Clone, Copy, Debug)]
struct Grab {
    button: Button,
    /// Кнопкой мыши: стопку можно и перетащить
    mouse: bool,
}

struct Filter {
    search: Field,
    kind: usize,
    only: bool,
}

impl Filter {
    fn passes(&self, title: &str, item: Option<Item>, missing: bool) -> bool {
        let term = self.search.text().to_lowercase();
        let term = term.trim();
        (term.is_empty() || item.map_or(title, |i| &i.info().title).to_lowercase().contains(term))
            && (self.kind == 0 || item.is_some_and(|i| kind(i) == self.kind))
            && !(self.only && (item.is_none() || missing))
    }
}

/// Под указателем
#[derive(Clone, Copy, PartialEq, Debug)]
enum Spot {
    Slot(usize),
    Item(Item),
    Nothing,
}

/// Вид ячейки
#[derive(Clone, Copy, PartialEq, Debug)]
enum Skin {
    Plain,
    Result,
    Pocket,
    Chest,
}

pub struct Pack {
    tab: Option<Tab>,
    /// Страница только примеряется: где окно, ещё не известно
    trying: bool,
    since: f64,
    filters: [Filter; 3],
    grabs: Vec<Grab>,
    /// Откуда тащат стопку
    drag: Option<usize>,
    note: Option<(String, f64)>,
    /// Поворот фигурки сейчас и куда она поворачивается
    turn: [f64; 2],
    to: [f64; 2],
    beat: f64,
    at: Option<[f32; 2]>,
    pub portrait: Option<Portrait>,
    under: Spot,
    tip: Option<String>,
    /// Над какой вкладкой указатель и с какого времени
    over_tab: (Option<usize>, f64),
}

impl Default for Pack {
    fn default() -> Self {
        Self {
            tab: None,
            trying: false,
            since: 0.0,
            filters: std::array::from_fn(|_| Filter { search: Field::new("", 40), kind: 0, only: false }),
            grabs: Vec::new(),
            drag: None,
            note: None,
            turn: [0.0; 2],
            to: [0.0; 2],
            beat: 0.0,
            at: None,
            portrait: None,
            under: Spot::Nothing,
            tip: None,
            over_tab: (None, 0.0),
        }
    }
}

/// Сторона ячейки
fn side([w, h]: [f32; 2], chest: bool, pockets: bool) -> f32 {
    if chest {
        58.0_f32.min((w - 54.0) / 9.0).min((h - 145.0) / if pockets { 8.8 } else { 7.5 })
    } else {
        (0.056 * w).min(0.072 * h).clamp(30.0, 58.0)
    }
}

fn heading(size: f32) -> Font {
    font(size, 600, HEAD, CARVED)
}

/// Поле, в котором сейчас пишут
fn chosen(ui: &mut Ui, [x, y, w, h]: Area) {
    ui.outline([x, y, w, h], 1.0, rgb(0xff_ffff), 3.0);
    ui.outline([x + 2.0, y + 2.0, w - 4.0, h - 4.0], 2.0, rgb(0xe5_9700), 1.0);
}

fn search_id(n: usize) -> Id {
    id(("поиск", n))
}

/// Значок нужного цвета: рисуется один раз
fn glyph(ui: &mut Ui, name: &'static str, strokes: &[Stroke], [x, y, w, h]: Area, color: Color) {
    let px = [w, h].map(|v| (v * ui.scale).round().max(1.0) as u32);
    if let Some(spot) = ui.stored(name, px, |w, h| vector::draw(strokes, [0.0, 24.0], w, h)) {
        ui.turned(spot, [x, y, w, h], 0.0, Some(color));
    }
}

/// Тёмная кнопка с рамкой: «закрыть» и книга
fn plate(ui: &mut Ui, name: Id, area: Area, radius: f32) -> bool {
    let t = ui.touch(name, area, true);
    let bright = t.hover || t.focus;
    if bright {
        ui.outline(area, 2.0, GOLD, radius);
    }
    let look = Look::fill(rgb(if bright { 0x58_734d } else { 0x29_443a })).edge(2.0, rgb(0x14_271f)).round(radius);
    ui.rect(area, &look);
    let [x, y, w, h] = area;
    let r = radius / 2.0;
    ui.fill([x + 2.0 + r, y + 2.0, w - 4.0 - 2.0 * r, 1.0], rgba(0xff_eab4, 0.22));
    ui.fill([x + 2.0, y + 2.0 + r, 1.0, h - 4.0 - 2.0 * r], rgba(0xff_eab4, 0.22));
    ui.fill([x + 2.0 + r, y + h - 5.0, w - 4.0 - 2.0 * r, 3.0], rgba(0, 0.3));
    t.click
}

impl Pack {
    /// Нажатие «взять» или «половина» — кнопкой мыши, клавишей или колесом
    pub fn grab(&mut self, half: bool, mouse: bool) {
        self.grabs.push(Grab { button: if half { Button::Right } else { Button::Left }, mouse });
    }

    /// Пишут в поле поиска: буквы игрой не управляют
    pub fn writing(&self, ui: &Ui) -> bool {
        self.tab.is_some() && (0..3).any(|n| ui.focus == Some(search_id(n)))
    }

    /// Подсказка у указателя, когда действие не получилось
    pub fn say(&mut self, text: &str, now: f64) {
        self.note = Some((text.to_owned(), now + NOTE));
    }

    fn show(&mut self, tab: Tab, now: f64) {
        (self.tab, self.since) = (Some(tab), now);
    }

    /// Нарисовать открытое окно и собрать, что в нём сделали
    pub fn draw(&mut self, ui: &mut Ui, s: &Session, binds: &Binds) -> Vec<Deed> {
        self.portrait = None;
        let Some(window) = &s.window else {
            (self.tab, self.drag, self.note) = (None, None, None);
            self.grabs.clear();
            return Vec::new();
        };
        let home = match window {
            Window::Bag => Tab::Bag,
            Window::Station(at, _) => Tab::Station(*at),
            Window::Chest(_) => Tab::Chest,
        };
        match self.tab {
            Some(Tab::Blocks) if !s.creative => self.show(Tab::Bag, ui.now),
            None => {
                self.show(home, ui.now);
                if let Tab::Station(_) = home {
                    ui.scroll_to(id(("окно", 2_usize)), 0.0);
                }
            }
            _ => {}
        }
        let tab = self.tab.unwrap_or(home);
        (self.under, self.tip) = (Spot::Nothing, None);
        if !s.paused {
            ui.above();
        }
        ui.fill([0.0, 0.0, ui.size[0], ui.size[1]], rgba(0x0b_1613, 0.68));
        let chest = if let Window::Chest(c) = window { Some(c) } else { None };
        let pockets = s.inv.gear().pockets;
        let size = side(ui.size, chest.is_some(), pockets);
        let mut deeds = Vec::new();

        // Сперва примерить невидимо: окно стоит посередине, а размер у каждой страницы свой
        let mut fits = [0.0; 2];
        self.trying = true;
        ui.dry(|ui| fits = self.page(ui, s, binds, tab, chest, size, [0.0; 2], &mut Vec::new()));
        self.trying = false;
        (self.under, self.tip) = (Spot::Nothing, None);
        let tabs = if chest.is_some() { 0.0 } else { size * 1.25 + 12.0 + ui.border(3.0) };
        // Не ниже столбика вкладок
        let rim = ui.border(3.0);
        let count = if s.creative { 4.0 } else { 3.0 };
        let least = if chest.is_some() { 0.0 } else { size * 1.25 * count + 6.0 * (count - 1.0) + 20.0 };
        let [w, h] = [fits[0] + 28.0 + tabs + 2.0 * rim, (fits[1] + 26.0).max(least) + 2.0 * rim];
        let (x, y) = ((ui.size[0] - w) / 2.0, (ui.size[1] - h) / 2.0);
        let area = [x, y, w, h];
        ui.shadow(area, [0.0, 10.0], 36.0, rgba(0, 0.58), 10.0);
        ui.rect(area, &Look::shade(rgb(0x39_564a), rgb(0x29_3f37)).turn(145.0).edge(3.0, LINE).round(10.0));
        ui.inset([x + rim, y + rim, w - 2.0 * rim, h - 2.0 * rim], 2.0, rgba(GOLD_HEX, 0.32), 7.0);
        if tabs > 0.0 {
            self.tabs(ui, s, tab, [x + rim, y + rim, tabs, h - 2.0 * rim], size, &mut deeds);
        }
        // Страница проявляется и чуть всплывает
        let k = ease(((ui.now - self.since) / APPEAR).min(1.0), EASE_OUT) as f32;
        let at = [x + rim + tabs + 14.0, y + rim + 12.0 + (3.0 * (1.0 - k)).round()];
        ui.fade(0.65 + 0.35 * k);
        self.page(ui, s, binds, tab, chest, size, at, &mut deeds);
        ui.unfade();
        let cross = [x + w - rim - 8.0 - size * 0.95, y + rim + 8.0, size * 0.95, size * 0.95];
        if plate(ui, id("закрыть окно"), cross, 8.0) {
            deeds.push(Deed::Close);
        }
        ui.label(cross, "✕", &font(size * 0.5, 400, CREAM, &[]), To::Middle);
        if ui.over(cross) {
            (self.under, self.tip) = (Spot::Nothing, None);
        }
        self.grasp(ui, s, binds, area, chest.is_some(), &mut deeds);
        self.pointer(ui, s, size);
        deeds
    }

    /// Взяли, положили, перетащили, выбросили мимо окна
    fn grasp(&mut self, ui: &Ui, s: &Session, binds: &Binds, window: Area, chest: bool, deeds: &mut Vec<Deed>) {
        let press = |slot: usize, button: Button, all: bool| match (chest, all) {
            (true, true) => Deed::Chest(slot, None),
            (true, false) => Deed::Chest(slot, Some(button)),
            (false, true) => Deed::Bag(Action::Shift(slot)),
            (false, false) => Deed::Bag(Action::Click(slot, button)),
        };
        let full = [0.0, 0.0, ui.size[0], ui.size[1]];
        for g in std::mem::take(&mut self.grabs) {
            match self.under {
                Spot::Item(item) => deeds.push(Deed::Bag(Action::Creative(item))),
                Spot::Slot(slot) => {
                    let all = binds.held("invMove");
                    if chest && g.mouse && g.button == Button::Left && !all && s.inv.cursor.is_none() {
                        self.drag = stack_at(s, slot, true).map(|_| slot);
                    }
                    deeds.push(press(slot, g.button, all));
                }
                Spot::Nothing if s.inv.cursor.is_some() && ui.over(full) && !ui.over(window) => {
                    deeds.push(Deed::Bag(Action::Drop(From::Cursor, g.button == Button::Left)));
                }
                Spot::Nothing => {}
            }
        }
        if ui.events.up[0]
            && let Some(from) = self.drag.take()
            && let Spot::Slot(to) = self.under
            && to != from
        {
            deeds.push(press(to, Button::Left, false));
        }
    }

    /// Стопка на указателе и подсказка
    fn pointer(&mut self, ui: &mut Ui, s: &Session, size: f32) {
        let Some([mx, my]) = ui.events.at else { return };
        if let Some(st) = &s.inv.cursor {
            let area = [mx - size / 2.0, my - size / 2.0, size, size];
            ui.icon(st.item, area);
            if st.n > 1 {
                let (text, f) = (st.n.to_string(), font(13.0, 800, rgb(0xff_ffff), THIN));
                let [w, h] = ui.measure(&text, &f, None);
                ui.text([area[0] + size - w, area[1] + size + 2.0 - h], &text, &f);
            }
        }
        if self.note.as_ref().is_some_and(|n| n.1 < ui.now) {
            self.note = None;
        }
        let tip = self.tip.take().filter(|_| s.inv.cursor.is_none());
        let Some(text) = self.note.as_ref().map(|n| n.0.clone()).or(tip) else { return };
        let f = font(13.0, 400, rgb(0xff_f3d9), &[]);
        let most = (ui.size[0] * 0.8).min(340.0);
        let one = ui.measure(&text, &f, None);
        let fits = if one[0] > most { [most, ui.measure(&text, &f, Some(most))[1]] } else { one };
        let (w, h) = (fits[0] + 20.0, fits[1] + 12.0);
        let x = (mx + 14.0).min(ui.size[0] - w - 8.0).max(2.0);
        let area = [x, (my - h - 5.0).max(2.0), w, h];
        ui.shadow(area, [0.0, 3.0], 12.0, rgba(0, 0.4), 2.0);
        ui.rect(area, &Look::fill(rgba(0x18_2b24, 0.97)).edge(2.0, rgb(0xd1_aa66)).round(2.0));
        ui.block([area[0] + 10.0, area[1] + 6.0], &text, &f, fits[0] + 0.5);
    }

    fn tabs(&mut self, ui: &mut Ui, s: &Session, tab: Tab, area: Area, size: f32, deeds: &mut Vec<Deed>) {
        let [x, y, w, h] = area;
        ui.clip([x, y, w, h]);
        ui.rect([x, y, w + 10.0, h], &Look::fill(rgb(0x20_382f)).round(7.0));
        let rim = ui.border(3.0);
        ui.fill([x + w - rim, y, rim, h], LINE);
        ui.unclip();
        let one = size * 1.25;
        let list: [(Option<Tab>, &str, &'static str, &[Stroke]); 4] = [
            (Some(Tab::Bag), "Рюкзак", "рюкзак", BAG),
            (Some(Tab::Recipes), "Рецепты", "книга", BOOK),
            (Some(Tab::Blocks), "Все блоки (творчество)", "куб", CUBE),
            (None, "Настройки", "солнце", SUN),
        ];
        let mut at = y + 10.0;
        let mut over = None;
        for (n, (to, title, name, strokes)) in list.into_iter().enumerate() {
            if to == Some(Tab::Blocks) && !s.creative {
                continue;
            }
            let button = [x + 6.0, at, one, one];
            at += one + 6.0;
            let t = ui.touch(id(("вкладка", n)), button, true);
            let (on, bright) = (to == Some(tab), t.hover || t.focus);
            if bright {
                ui.outline(button, 2.0, rgba(GOLD_HEX, 0.65), 4.0);
            }
            if on {
                ui.rect(button, &Look::fill(rgb(0x53_6f4e)).round(4.0));
                let bar = [button[0] - 6.0, button[1] + one * 0.12, 4.0, one * 0.76];
                ui.rect(bar, &Look::fill(GOLD).round(2.0));
            } else if bright {
                ui.rect(button, &Look::fill(rgba(GOLD_HEX, 0.14)).round(4.0));
            }
            let pad = one * 0.19;
            let icon = [button[0] + pad, button[1] + pad, one * 0.62, one * 0.62];
            glyph(ui, name, strokes, icon, if on || bright { rgb(0xff_f3d1) } else { rgb(0xb0_bba3) });
            if t.hover {
                over = Some(n);
                if self.over_tab.0 != over {
                    self.over_tab = (over, ui.now);
                } else if ui.now - self.over_tab.1 > DELAY {
                    self.tip = Some(title.into());
                }
            }
            if t.click {
                match to {
                    Some(to) => self.show(to, ui.now),
                    None => deeds.push(Deed::Settings),
                }
            }
        }
        if over.is_none() {
            self.over_tab.0 = None;
        }
    }

    /// Страница с левого верхнего угла `at`; возвращает её размер
    #[allow(clippy::too_many_arguments)] // страниц пять, а нужно им разное
    fn page(
        &mut self,
        ui: &mut Ui,
        s: &Session,
        binds: &Binds,
        tab: Tab,
        chest: Option<&Chest>,
        size: f32,
        at: [f32; 2],
        deeds: &mut Vec<Deed>,
    ) -> [f32; 2] {
        match (tab, chest) {
            (_, Some(c)) => self.chest(ui, s, binds, c, size, at),
            (Tab::Recipes, _) => self.recipes(ui, s, binds, size, at),
            (Tab::Blocks, _) => self.catalog(ui, s, size, at),
            (Tab::Station(which), _) => self.station(ui, s, which, size, at, deeds),
            _ => self.bag(ui, s, size, at),
        }
    }

    // --- Ячейки ---

    fn cell(&mut self, ui: &mut Ui, area: Area, skin: Skin, st: Option<&Stack>, what: Spot) {
        let over = ui.over(area);
        let [x, y, w, h] = area;
        let inside = [x + 2.0, y + 2.0, w - 4.0, h - 4.0];
        let top = [x + 2.0, y + 2.0, w - 4.0, 2.0];
        match skin {
            Skin::Plain | Skin::Result => {
                let (fill, edge) = match (skin, over) {
                    (Skin::Result, _) => (0x33_4c3d, 0x94_7343),
                    (_, true) => (0x38_5344, 0x13_251f),
                    _ => (0x1c_302a, 0x13_251f),
                };
                ui.rect(area, &Look::fill(rgb(fill)).edge(2.0, rgb(edge)));
                if over {
                    ui.inset(inside, 2.0, rgb(0xf0_ca83), 0.0);
                } else {
                    ui.bevel(inside, ([1.0, 1.0], rgba(0xf1_e1b8, 0.14)), ([1.0, 1.0], rgba(0x07_110e, 0.54)));
                }
            }
            Skin::Pocket => {
                ui.rect(area, &Look::fill(rgb(if over { 0x7b_583a } else { 0x4a_3323 })).edge(2.0, rgb(0x2a_1c13)));
                ui.fill(top, rgb(0x7a_5636));
            }
            Skin::Chest => {
                ui.rect(area, &Look::fill(rgb(if over { 0x86_6040 } else { 0x52_3c2b })).edge(2.0, rgb(0x2d_221c)));
                ui.fill(top, rgb(0x77_5235));
            }
        }
        if let Some(st) = st {
            let pad = inside[2] * 0.11;
            ui.icon(st.item, [inside[0] + pad, inside[1] + pad, inside[2] * 0.78, inside[3] * 0.78]);
            hud::amount(ui, inside, st, &font(12.0, 800, rgb(0xff_ffff), COUNT));
        }
        if over {
            ui.cursor = Cursor::Hand;
            self.under = what;
            self.tip = st.map(about);
        }
    }

    /// Ряды по девять ячеек
    fn grid(&mut self, ui: &mut Ui, s: &Session, [x, y]: [f32; 2], size: f32, skin: Skin, slots: impl Iterator<Item = usize>) {
        let chest = matches!(s.window, Some(Window::Chest(_)));
        for (n, slot) in slots.enumerate() {
            let area = [x + (n % 9) as f32 * size, y + (n / 9) as f32 * size, size, size];
            self.cell(ui, area, skin, stack_at(s, slot, chest).as_ref(), Spot::Slot(slot));
        }
    }

    // --- Рюкзак ---

    fn bag(&mut self, ui: &mut Ui, s: &Session, size: f32, [x, y]: [f32; 2]) -> [f32; 2] {
        let wide = 10.55 * size + 4.0;
        let frame = [x, y, 2.9 * size + 4.0, 3.9 * size + 4.0];
        ui.rect(frame, &Look::fill(rgb(0x20_352f)).edge(2.0, rgb(0x15_2720)));
        let inside = [x + 2.0, y + 2.0, 2.9 * size, 3.9 * size];
        ui.inset(inside, 1.0, rgba(GOLD_HEX, 0.22), 0.0);
        self.pose(ui, inside);

        let armor = x + frame[2] + 0.15 * size;
        for (k, (name, strokes)) in WORN.into_iter().enumerate() {
            let slot = ARMOR_START + k;
            let area = [armor, y + k as f32 * size, size, size];
            let st = s.inv.slots[slot];
            self.cell(ui, area, Skin::Plain, st.as_ref(), Spot::Slot(slot));
            if st.is_none() {
                let pad = 2.0 + (size - 4.0) * 0.16;
                glyph(ui, name, strokes, [area[0] + pad, area[1] + pad, size - 2.0 * pad, size - 2.0 * pad], rgb(0x85_927a));
                if ui.over(area) {
                    let fits: Vec<String> =
                        GEAR.iter().filter(|g| usize::from(g.at) == k).map(|g| g.title.to_lowercase()).collect();
                    self.tip = Some(format!("{} — сюда надевают: {}", WORN_NAMES[k], fits.join(", ")));
                }
            }
        }

        let cx = armor + 2.05 * size;
        let f = heading(size * 0.36);
        let [tw, th] = ui.measure("Создание", &f, None);
        ui.text([cx + (4.35 * size - tw - size) / 2.0, y], "Создание", &f);
        let row = y + th + 8.0;
        for k in 0..4 {
            let slot = CRAFT_START + k;
            let area = [cx + (k % 2) as f32 * size, row + (k / 2) as f32 * size, size, size];
            self.cell(ui, area, Skin::Plain, s.inv.slots[slot].as_ref(), Spot::Slot(slot));
        }
        arrow(ui, [cx + 2.3 * size, row, 0.6 * size, 2.0 * size], size);
        let big = [cx + 3.2 * size, row + 0.425 * size, 1.15 * size, 1.15 * size];
        self.cell(ui, big, Skin::Result, s.inv.slots[RESULT].as_ref(), Spot::Slot(RESULT));
        let book = [cx + 1.65 * size, row + 2.35 * size, 1.05 * size, 0.95 * size];
        if plate(ui, id("книга рецептов"), book, 6.0) {
            self.show(Tab::Recipes, ui.now);
        }
        let k = [(book[2] - 4.0) * 0.6, (book[3] - 4.0) * 0.6];
        let mark = [book[0] + (book[2] - k[0]) / 2.0, book[1] + (book[3] - k[1]) / 2.0, k[0], k[1]];
        glyph(ui, "книга", BOOK, mark, if ui.over(book) { rgb(0xff_ffff) } else { CREAM });

        let mut at = y + 4.35 * size;
        self.grid(ui, s, [x, at], size, Skin::Plain, HOTBAR..MAIN_END);
        at += 3.25 * size;
        if s.inv.gear().pockets {
            self.grid(ui, s, [x, at], size, Skin::Pocket, POCKET_START..POCKET_START + 9);
            at += 1.25 * size;
        }
        self.grid(ui, s, [x, at], size, Skin::Plain, 0..HOTBAR);
        [wide, at + size - y]
    }

    /// Фигурка поворачивается к указателю, 24 раза в секунду, как раньше
    fn pose(&mut self, ui: &Ui, [x, y, w, h]: Area) {
        if self.trying {
            return;
        }
        if let Some([mx, my]) = ui.events.at.filter(|_| ui.events.at != self.at) {
            self.at = ui.events.at;
            let (dx, dy) = ((mx - x - w / 2.0) / ui.size[0], (my - y - h * 0.2) / ui.size[1]);
            self.to = [(f64::from(dx) * 2.2).clamp(-0.9, 0.9), (f64::from(dy) * 1.6).clamp(-0.5, 0.5)];
        }
        if ui.now - self.beat >= 1.0 / 24.0 {
            self.beat = ui.now;
            for (now, to) in self.turn.iter_mut().zip(self.to) {
                *now += (to - *now) * 0.15;
            }
        }
        let s = ui.scale;
        self.portrait = Some(Portrait {
            area: [(x * s).round(), (y * s).round(), (w * s).round(), (h * s).round()],
            over: ui.paper.quads.len(),
            turn: self.turn,
        });
    }

    // --- Списки ---

    /// Поиск, раздел и «Есть»; возвращает высоту строки
    fn filter(&mut self, ui: &mut Ui, n: usize, [x, y]: [f32; 2], w: f32, size: f32) -> f32 {
        let f = font((size * 0.26).clamp(11.0, 15.0), 400, rgb(0xff_efd0), &[]);
        let line = ui.measure("Все", &f, None)[1];
        let tall = line + 12.0 + 2.0 * ui.border(1.0);
        let it = &mut self.filters[n];
        let look = Look::fill(rgb(0x24_3932)).edge(1.0, rgb(0x7c_845d)).round(3.0);
        let word = ui.measure("Есть", &Font { color: CREAM, ..f }, None)[0];
        let check = if n == 1 { 0.0 } else { word + 24.0 };
        let one = (w - 6.0 - if check > 0.0 { check + 6.0 } else { 0.0 }) / 2.0;

        let area = [x, y + 1.0, one, tall - 2.0];
        let me = search_id(n);
        ui.rect(area, &look);
        if ui.focus == Some(me) {
            chosen(ui, area);
        }
        let filled = !it.search.text().is_empty();
        let clear = if filled { 20.0 } else { 0.0 };
        if ui.edit(me, [x + 8.0, area[1] + 1.0, one - 16.0 - clear, tall - 4.0], &mut it.search, &f, "Поиск…") {
            ui.scroll_to(id(("окно", n)), 0.0);
        }
        if filled {
            let cross = [x + one - 24.0, area[1], 20.0, tall - 2.0];
            ui.label(cross, "×", &Font { size: f.size * 1.2, ..f }, To::Middle);
            if ui.touch(id(("стереть", n)), cross, false).click {
                it.search.set("");
            }
        }

        let area = [x + one + 6.0, y, one, tall];
        let me = id(("раздел", n));
        ui.rect(area, &look);
        if ui.focus == Some(me) && ui.focus_shown {
            chosen(ui, area);
        }
        ui.label([area[0] + 12.0, y, one - 40.0, tall], KINDS[it.kind], &f, To::Left);
        ui.shape("стрелка", &CHEVRON, [area[0] + one - 15.0, y + tall / 2.0 - 2.5, 8.0, 5.0], &Look::fill(f.color));
        if let Some(k) = ui.list(me, area, &KINDS, it.kind, &f, rgb(0x24_3932)) {
            it.kind = k;
            ui.scroll_to(id(("окно", n)), 0.0);
        }

        if check > 0.0 {
            let left = x + w - check;
            let area = [left, y + (tall - line) / 2.0, check, line];
            let t = ui.touch(id(("есть", n)), area, true);
            if t.click {
                it.only = !it.only;
                ui.scroll_to(id(("окно", n)), 0.0);
            }
            let mark = [left + 4.0, y + (tall - 13.0) / 2.0 - 0.5, 13.0, 13.0];
            if t.focus {
                ui.outline(mark, 2.0, GOLD, 2.0);
            }
            let look = if it.only { Look::fill(GOLD) } else { Look::fill(rgb(0xff_ffff)).edge(1.0, rgb(0x76_7676)) };
            ui.rect(mark, &look.round(2.5));
            if it.only {
                ui.shape("галочка", &TICK, [mark[0] + 2.0, mark[1] + 2.0, 9.0, 9.0], &Look::fill(rgb(0x18_2b24)));
            }
            ui.text([left + check - word, area[1]], "Есть", &Font { color: CREAM, ..f });
        }
        tall
    }

    /// Прокручиваемый список: строки известной высоты через `gap`. Возвращает высоту окошка
    fn listing<T>(
        &mut self,
        ui: &mut Ui,
        n: usize,
        [x, y, w, most]: Area,
        gap: f32,
        rows: &[(f32, T)],
        mut show: impl FnMut(&mut Self, &mut Ui, [f32; 3], &T),
    ) -> f32 {
        let full = rows.iter().map(|r| r.0 + gap).sum::<f32>() - if rows.is_empty() { 0.0 } else { gap };
        let tall = full.min(most);
        let area = [x, y, w, tall];
        let shift = ui.scroll_wide(id(("окно", n)), area, full);
        let inner = if full > most { w - BAR } else { w };
        ui.clip([x, y, inner, tall]);
        let mut at = y - shift;
        for (h, row) in rows {
            if at + h > y && at < y + tall {
                show(self, ui, [x, at, inner], row);
            }
            at += h + gap;
        }
        ui.unclip();
        tall
    }

    // --- Рецепты ---

    fn recipes(&mut self, ui: &mut Ui, s: &Session, binds: &Binds, size: f32, [x, y]: [f32; 2]) -> [f32; 2] {
        const TITLE: &str = "Рецепты (сетка 2×2, можно зеркально и в любом месте сетки)";
        const HEAD: &str = "Как добыть и пользоваться";
        enum Row {
            Recipe(usize, String),
            Head,
            How(Option<Item>, String),
        }
        let f = heading(size * 0.36);
        let [tw, th] = ui.measure(TITLE, &f, None);
        let wide = tw + size;
        ui.text([x, y], TITLE, &f);
        let mut at = y + th + 8.0;
        at += self.filter(ui, 0, [x, at], wide, size) + 9.0;

        let small = size * 0.8;
        let name = font(size * 0.3, 400, PALE, &[]);
        let note = Font { line: 1.3, ..font(size * 0.24, 400, GREEN, &[]) };
        let how = Font { line: 1.35, ..font(size * 0.26, 400, PALE, &[]) };
        let filter = &self.filters[0];
        let mut rows = Vec::new();
        for (n, r) in RECIPES.iter().enumerate() {
            if filter.passes("", Some(Item::of(r.out.0)), lacks(&s.inv, r.pattern)) {
                let hint = r.hint.map(|h| binds.text(h)).unwrap_or_default();
                let mut h = ui.measure("Я", &name, None)[1];
                if !hint.is_empty() {
                    h += 2.0 + ui.measure(&hint, &note, Some(5.6 * size))[1];
                }
                rows.push((h.max(2.0 * small), Row::Recipe(n, hint)));
            }
        }
        if filter.passes(HEAD, None, false) {
            rows.push((10.0 + th + 2.0, Row::Head));
        }
        for (icon, text) in HOW_TO {
            let text = binds.text(text);
            if filter.passes(&text, None, false) {
                let h = ui.measure(&text, &how, Some(8.2 * size))[1];
                rows.push((h.max(small), Row::How(icon.map(Item::of), text)));
            }
        }
        let tall = self.listing(ui, 0, [x, at, wide, 7.0 * size], 6.0, &rows, |me, ui, [x, y, _], row| match row {
            Row::Recipe(n, hint) => {
                let r = &RECIPES[*n];
                let h = rows_height(ui, &name, &note, hint, size).max(2.0 * small);
                let top = y + (h - 2.0 * small) / 2.0;
                for k in 0..4 {
                    let need = r.pattern.get(k / 2).and_then(|l| l.get(k % 2)).copied().flatten();
                    let area = [x + (k % 2) as f32 * small, top + (k / 2) as f32 * small, small, small];
                    me.cell(ui, area, Skin::Plain, need.map(|n| Stack::of(n, 1)).as_ref(), Spot::Nothing);
                }
                arrow(ui, [x + 2.0 * small + 10.0, y, 0.6 * size, h], size);
                let out = Stack::of(r.out.0, r.out.1);
                let left = x + 2.0 * small + 20.0 + 0.6 * size;
                me.cell(ui, [left, y + (h - small) / 2.0, small, small], Skin::Result, Some(&out), Spot::Nothing);
                let title = &out.item.info().title;
                let title = if out.n > 1 { format!("{title} × {}", out.n) } else { title.clone() };
                let at = [left + small + 10.0, y + (h - rows_height(ui, &name, &note, hint, size)) / 2.0];
                let [_, line] = ui.text(at, &title, &name);
                if !hint.is_empty() {
                    ui.block([at[0], at[1] + line + 2.0], hint, &note, 5.6 * size);
                }
            }
            Row::Head => {
                ui.text([x, y + 10.0], HEAD, &f);
            }
            Row::How(icon, text) => {
                let tall = ui.measure(text, &how, Some(8.2 * size))[1];
                let h = tall.max(small);
                let area = [x, y + (h - small) / 2.0, small, small];
                me.cell(ui, area, Skin::Plain, icon.map(|i| Stack::new(i, 1)).as_ref(), Spot::Nothing);
                if icon.is_none() {
                    let side = (small - 4.0) * 0.46;
                    let at = [x + (small - side) / 2.0, area[1] + (small - side) / 2.0, side, side];
                    ui.shape("капля", &DROP, at, &Look::fill(rgb(0x3d_8fe6)));
                }
                ui.block([x + small + 10.0, y + (h - tall) / 2.0], text, &how, 8.2 * size);
            }
        });
        [wide, at + tall - y]
    }

    // --- Каталог творческого режима ---

    fn catalog(&mut self, ui: &mut Ui, s: &Session, size: f32, [x, y]: [f32; 2]) -> [f32; 2] {
        const TITLE: &str = "Все блоки и предметы — возьмите и положите на панель";
        let f = heading(size * 0.36);
        let [tw, th] = ui.measure(TITLE, &f, None);
        let wide = tw + size;
        ui.text([x, y], TITLE, &f);
        let mut at = y + th + 8.0;
        at += self.filter(ui, 1, [x, at], wide, size) + 9.0;
        let shown: Vec<Item> = Item::list().filter(|&i| self.filters[1].passes("", Some(i), false)).collect();
        let rows: Vec<(f32, &[Item])> = shown.chunks(9).map(|r| (size, r)).collect();
        at += self.listing(ui, 1, [x, at, wide, 4.2 * size], 0.0, &rows, |me, ui, [x, y, _], row| {
            for (n, &item) in row.iter().enumerate() {
                let area = [x + n as f32 * size, y, size, size];
                me.cell(ui, area, Skin::Plain, Some(&Stack::new(item, 1)), Spot::Item(item));
            }
        });
        at += 0.25 * size;
        self.grid(ui, s, [x, at], size, Skin::Plain, 0..HOTBAR);
        [wide, at + size - y]
    }

    // --- Верстак и печь ---

    fn station(
        &mut self,
        ui: &mut Ui,
        s: &Session,
        which: Station,
        size: f32,
        [x, y]: [f32; 2],
        deeds: &mut Vec<Deed>,
    ) -> [f32; 2] {
        const NOTE: &str = "Материалы берутся из панели, рюкзака и карманов. Создание проверяется игрой.";
        let wide = (ui.size[0] * 0.72).min(520.0);
        let title = if which == Station::Furnace { "Печь" } else { "Верстак" };
        ui.text([x, y], title, &heading(size * 0.36));
        let mut at = y + size * 0.9 + 3.0;
        at += self.filter(ui, 2, [x, at], wide, size) + 9.0;

        let big = 1.15 * size;
        let edge = ui.border(1.0);
        let frame = 16.0 + 2.0 * edge; // поля и рамка строки
        let name = font((size * 0.29).clamp(12.0, 17.0), 700, CREAM, &[]);
        let needs = Font { line: 1.35, ..font(name.size / 1.2, 400, GREEN, &[]) };
        let gift = Font { line: 1.3, italic: true, ..font(name.size * 0.86, 400, rgb(0xa6_c6e6), &[]) };
        let make = font((size * 0.28).clamp(11.0, 16.0), 700, rgb(0xff_f3d9), &[]);
        let button = [(ui.measure("Создать", &make, None)[0] + 22.0).max(1.65 * size), 34.0];
        struct Row {
            recipe: &'static stations::Recipe,
            ready: bool,
            hint: Option<&'static str>,
            tall: f32,
        }
        let words = |r: &'static stations::Recipe| -> Vec<(String, Color)> {
            let last = r.needs.len().saturating_sub(1);
            let short = |need, n| !s.creative && count_for(&s.inv, r, need) < n;
            let text = |i, need: &str, n| format!("{n} × {}{}", Item::of(need).info().title, if i < last { " " } else { "" });
            let list = r.needs.iter().enumerate();
            list.map(|(i, &(need, n))| (text(i, need, n), if short(need, n) { rgb(0xff_ad88) } else { GREEN })).collect()
        };
        let most = ui.size[1] - 238.0;
        let mut rows = Vec::new();
        for (bar, last) in [(0.0, false), (BAR, true)] {
            // Полоса прокрутки сужает строки, а от их высоты зависит, нужна ли она
            rows.clear();
            let column = wide - bar - frame - big - 20.0 - button[0];
            for r in stations::RECIPES.iter().filter(|r| r.station == which) {
                let out = Item::of(r.out.0);
                let ready = can_craft(&s.inv, which, &r.id, s.creative);
                if !self.filters[2].passes("", Some(out), !ready) {
                    continue;
                }
                let hint = gear::of(out).map(|g| g.hint);
                let list = words(r);
                let pieces: Vec<Piece> = list.iter().map(|w| Piece { color: w.1, ..piece(&w.0, &needs) }).collect();
                let mut tall = ui.measure(&r.title, &name, Some(column))[1] + 4.0;
                tall += ui.measure_rich(&pieces, &needs, Some(column))[1];
                if let Some(h) = hint {
                    tall += 4.0 + ui.measure(h, &gift, Some(column))[1];
                }
                rows.push((tall.max(big) + frame, Row { recipe: r, ready, hint, tall }));
            }
            let full: f32 = rows.iter().map(|r| r.0 + 8.0).sum::<f32>() - 8.0;
            if last || full <= most {
                break;
            }
        }
        let tall = self.listing(ui, 2, [x, at, wide, most], 8.0, &rows, |me, ui, [x, y, w], row| {
            let h = row.tall.max(big) + frame;
            ui.rect([x, y, w, h], &Look::fill(rgba(0x11_221b, 0.48)).edge(1.0, rgba(GOLD_HEX, 0.25)));
            let out = Stack::of(row.recipe.out.0, row.recipe.out.1);
            me.cell(ui, [x + 8.0 + edge, y + (h - big) / 2.0, big, big], Skin::Result, Some(&out), Spot::Nothing);
            let (left, column) = (x + 18.0 + edge + big, w - frame - 20.0 - big - button[0]);
            let mut at = y + (h - row.tall) / 2.0;
            at += ui.block([left, at], &row.recipe.title, &name, column) + 4.0;
            let list = words(row.recipe);
            let pieces: Vec<Piece> = list.iter().map(|w| Piece { color: w.1, ..piece(&w.0, &needs) }).collect();
            at += ui.rich([left, at], &pieces, &needs, Some(column))[1] + 4.0;
            if let Some(hint) = row.hint {
                ui.block([left, at], hint, &gift, column);
            }
            let area = [x + w - 9.0 - button[0], y + (h - button[1]) / 2.0, button[0], button[1]];
            let (fill, color) = if row.ready { (0x53_6f4e, 0xff_f3d9) } else { (0x39_4b3f, 0xa3_aa98) };
            let t = if row.ready {
                ui.touch(id(("создать", &row.recipe.id)), area, true)
            } else {
                crate::ui::Touch::default()
            };
            if t.focus {
                ui.outline(area, 2.0, GOLD, 4.0);
            }
            if !row.ready {
                ui.fade(0.7);
            }
            ui.rect(area, &Look::fill(rgb(fill)).edge(1.0, rgb(0x16_2a22)).round(4.0));
            ui.label(area, "Создать", &Font { color: rgb(color), ..make }, To::Middle);
            if !row.ready {
                ui.unfade();
            }
            if t.hover {
                ui.cursor = Cursor::Hand;
            }
            if t.click {
                deeds.push(Deed::Craft(&row.recipe.id));
            }
        });
        at += tall + 12.0;
        at += ui.block([x, at], NOTE, &font(name.size, 400, GREEN, &[]), wide);
        [wide, at - y]
    }

    // --- Сундук, бочка и каменная печь ---

    fn chest(&mut self, ui: &mut Ui, s: &Session, binds: &Binds, c: &Chest, size: f32, [x, y]: [f32; 2]) -> [f32; 2] {
        let n = c.slots.len();
        let stove = n == 3;
        let f = heading((size * 0.38).clamp(13.0, 21.0));
        let tall = size.max(22.0);
        let title = match n {
            3 => "Каменная печь",
            18 => "Бочка",
            _ => "Сундук",
        };
        ui.label([x, y, 8.0 * size, tall], title, &f, To::Left);
        let mut at = y + tall + 5.0;
        if stove {
            let gap = 6.0 * size / 4.0;
            let small = font((size * 0.26).clamp(11.0, 16.0), 400, rgb(0xff_dda0), &[]);
            for (k, name) in ["Сырьё", "Топливо", "Результат"].into_iter().enumerate() {
                let area = [x + gap + k as f32 * (size + gap), at, size, size];
                self.cell(ui, area, Skin::Chest, c.slots[k].as_ref(), Spot::Slot(MAIN_END + k));
                let [tw, _] = ui.measure(name, &small, None);
                ui.text([area[0] + (size - tw) / 2.0, at + 2.0 + (size - 4.0) * 1.08], name, &small);
            }
            at += size + 28.0;
            at += gauge(ui, c, [x, at, 9.0 * size], size) + 8.0;
        } else {
            for (k, st) in c.slots.iter().enumerate() {
                let area = [x + (k % 9) as f32 * size, at + (k / 9) as f32 * size, size, size];
                self.cell(ui, area, Skin::Chest, st.as_ref(), Spot::Slot(MAIN_END + k));
            }
            at += n.div_ceil(9) as f32 * size + 10.0;
        }
        at += ui.text([x, at], "Рюкзак", &f)[1] + 5.0;
        self.grid(ui, s, [x, at], size, Skin::Plain, HOTBAR..MAIN_END);
        at += 3.25 * size;
        if s.inv.gear().pockets {
            self.grid(ui, s, [x, at], size, Skin::Pocket, CHEST_POCKETS..CHEST_POCKETS + 9);
            at += 1.25 * size;
        }
        self.grid(ui, s, [x, at], size, Skin::Plain, 0..HOTBAR);
        at += size + 9.0;
        let help = binds.text("{invMove} + {invTake} — перенести    ·    {invHalf} — разделить");
        let f = font((size * 0.27).clamp(11.0, 15.0), 400, rgb(0xe4_dab9), &[]);
        let [tw, th] = ui.measure(&help, &f, None);
        ui.text([x + (9.0 * size - tw) / 2.0, at], &help, &f);
        [9.0 * size, at + th - y]
    }
}

const GOLD_HEX: u32 = 0xef_c77b;

/// Стопка в ячейке окна: в сундуке номера с 36 — его ячейки, с 64 — карманы
fn stack_at(s: &Session, slot: usize, chest: bool) -> Option<Stack> {
    match &s.window {
        Some(Window::Chest(_)) if chest && slot >= CHEST_POCKETS => s.inv.slots[slot - CHEST_POCKETS + POCKET_START],
        Some(Window::Chest(c)) if chest && slot >= MAIN_END => c.slots.get(slot - MAIN_END).copied().flatten(),
        _ => s.inv.slots[slot],
    }
}

fn arrow(ui: &mut Ui, area: Area, size: f32) {
    ui.label(
        [area[0] - size, area[1], area[2] + 2.0 * size, area[3]],
        "➜",
        &font(size * 0.6, 400, rgb(0xf0_ca83), &[]),
        To::Middle,
    );
}

fn rows_height(ui: &mut Ui, name: &Font, note: &Font, hint: &str, size: f32) -> f32 {
    let h = ui.measure("Я", name, None)[1];
    if hint.is_empty() { h } else { h + 2.0 + ui.measure(hint, note, Some(5.6 * size))[1] }
}

/// Полоса готовности печи; возвращает высоту
fn gauge(ui: &mut Ui, c: &Chest, [x, y, w]: [f32; 3], size: f32) -> f32 {
    let f = font((size * 0.27).clamp(12.0, 16.0), 400, CREAM, &[]);
    let done = (c.progress * 12.5) as f32;
    let text = if c.slots[0].is_none() && c.slots[2].is_none() {
        "Положите руду или еду слева, топливо в центре".to_owned()
    } else {
        format!("Топливо {} с · Готово {}%", c.heat.ceil(), (c.progress * 12.5).floor())
    };
    let burns = c.heat > 0.0;
    // Огонёк мерцает от оранжевого к жёлтому и обратно
    let beat = (ui.now / 0.37).rem_euclid(2.0);
    let k = ease(if beat > 1.0 { 2.0 - beat } else { beat }, hud::EASE);
    let hue = |a: f64, b: f64| (a + (b - a) * k).round() as u8;
    let fire = [255, hue(160.0, 228.0), hue(65.0, 130.0), 255];
    let pieces = [Piece { color: fire, ..piece(if burns { "◆ " } else { "" }, &f) }, piece(&text, &f)];
    let [tw, th] = ui.measure_rich(&pieces, &f, None);
    let h = th + 14.0;
    ui.fill([x, y, w, h], rgb(0x24_352f));
    ui.fill([x, y, w * (done / 100.0).clamp(0.0, 1.0), h], rgb(0x94_6133));
    ui.rich([x + (w - tw) / 2.0, y + 7.0], &pieces, &f, None);
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_as_in_the_old_window() {
        assert!((side([1280.0, 800.0], false, false) - 57.6).abs() < 1e-4);
        assert_eq!(side([1280.0, 800.0], true, false), 58.0);
        assert_eq!(side([1280.0, 500.0], false, false), 36.0);
        assert!((side([1280.0, 600.0], true, true) - 455.0 / 8.8).abs() < 1e-4);
    }

    #[test]
    fn tells_about_items() {
        let st = |name: &str, n, d| Stack { d, ..Stack::of(name, n) };
        assert_eq!(about(&st("stone", 1, 0)), "Камень");
        assert_eq!(about(&st("bread", 3, 0)), "Хлеб × 3 — Удерживайте для еды · Голод +5 · Насыщение +6");
        assert_eq!(about(&st("milk", 1, 0)), "Молоко — Снимает отравление · Голод +3 · Насыщение +3");
        let uses = Item::of("stone_pickaxe").info().tool.unwrap().uses;
        assert_eq!(about(&st("stone_pickaxe", 1, 5)), format!("Каменная кирка — Прочность {}/{uses}", uses - 5));
    }

    #[test]
    fn search_and_kinds() {
        let mut f = Filter { search: Field::new("", 40), kind: 0, only: false };
        let (sword, bread) = (Item::of("stone_sword"), Item::of("bread"));
        assert!(f.passes("", Some(sword), true) && f.passes("как добыть", None, false));
        f.search.set(" МЕЧ ");
        assert!(f.passes("", Some(sword), true) && !f.passes("", Some(bread), false));
        f.search.set("");
        f.kind = 4;
        assert!(!f.passes("", Some(sword), false) && f.passes("", Some(bread), false) && !f.passes("", None, false));
        (f.kind, f.only) = (0, true);
        assert!(!f.passes("", Some(bread), true) && f.passes("", Some(bread), false) && !f.passes("", None, false));
    }

    #[test]
    fn stone_goes_for_cobblestone() {
        let mut inv = Inventory::default();
        let sword = &RECIPES[0];
        assert!(lacks(&inv, sword.pattern));
        inv.add(Stack::of("stone", 2));
        inv.add(Stack::of("stick", 1));
        assert!(!lacks(&inv, sword.pattern));
    }
}
