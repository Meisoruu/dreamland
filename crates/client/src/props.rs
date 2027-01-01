//! Что видно поверх мира: рука с предметом, вещи на земле, падающие блоки, игроки, контур и трещины. Из состояния
//! игры собираются списки «модель, картинка, место, свет»; рисует их видеокарта.

mod around;

use std::collections::HashMap;

use dreamland_art::gear::{self, Part as Limb};
use dreamland_art::icons::{block_icon, flat_icon, morsel};
use dreamland_art::models::{self, Limb as Part};
use dreamland_art::poop;
use dreamland_art::shelf::{Actor, Cast, LinePoint, Mesh, MeshId, Paint, Picture, PictureId, Shelf, Vertex};
use dreamland_core::base64;
use dreamland_core::blocks::{Id, LANTERN, is_model_item, tables};
use dreamland_core::items::Item;
use dreamland_core::math::Point;
use dreamland_core::sky::Rgb;
use glam::{DAffine3, DMat3, DQuat, DVec3, EulerRot};

use crate::drops::Lying;
use crate::figure::{Figure, Remote, at};
use crate::flask::{self, Bottle};
use crate::hand::{PX, like_stone};
use crate::light::item_light;
use crate::pack::Portrait;
use crate::session::Session;

/// Размеры вещей на земле
const BLOCK: f64 = 0.26;
const MODEL: f64 = 0.45;
const FLAT: f64 = 0.42;
const LUMP: f64 = 0.4;
/// Кучка в руке
const HANDFUL: f64 = 0.26;
/// Сторона рисунка плоской вещи из блока
const FLAT_PX: usize = 64;
/// Раненый краснеет
const HURT: Rgb = [1.0, 0.45, 0.45];
const OUTLINE: [f32; 4] = [0.0, 0.0, 0.0, 0.55];

/// Как предмет выглядит моделью
#[derive(Clone, Copy)]
enum Look {
    /// Из руки: рукоять в нуле. Второе — место той же модели на земле
    Tool(MeshId, PictureId, DAffine3),
    /// Кубик или вещь из коробок: размер и высота половины
    Solid(MeshId, f64, f64),
    /// Плоская картинка
    Flat(PictureId),
    /// Кучка шириной в единицу: дно в нуле
    Lump(MeshId, PictureId),
}

struct Body {
    limbs: [MeshId; 6],
}

pub struct Props {
    pub shelf: Shelf,
    atlas: PictureId,
    cracks: PictureId,
    /// Одна белая точка: предмет одного цвета
    white: PictureId,
    gear: PictureId,
    cube: MeshId,
    card: MeshId,
    bodies: [Body; 2],
    blocks: HashMap<Id, MeshId>,
    items: HashMap<Item, Look>,
    /// Надетые вещи по частям; второе — для тонких рук. `true` — часть светится сама
    worn: HashMap<(Item, bool), Vec<(Limb, bool, MeshId)>>,
    models: around::Models,
    /// Бутылка: стекло и пробка; треугольник воды
    bottle: [(MeshId, PictureId); 2],
    drop: MeshId,
    /// Объёмная еда по числу укусов
    food: HashMap<(Item, usize), (MeshId, PictureId)>,
    /// Скины: свой, присланные и нарисованные по нику
    skins: HashMap<String, (PictureId, bool)>,
    /// Предметы кадра с ключом для сортировки: одинаковые рисуются вместе
    list: Vec<(Paint, MeshId, PictureId, Actor)>,
    /// Высота картинки мира, точек
    pub high: f64,
    eye: DVec3,
    /// Доля дымки у того, что рисуется сейчас: такая же, как у блоков рядом
    air: f32,
}

/// Чем закрасить и как осветить
#[derive(Clone, Copy)]
struct Dress {
    paint: Paint,
    light: Rgb,
    alpha: f64,
    uv: [f32; 4],
    /// Свет с трёх сторон, как у руки
    lit: bool,
    fog: bool,
    cut: f32,
}

const PLAIN: Dress =
    Dress { paint: Paint::Solid, light: [1.0; 3], alpha: 1.0, uv: [0.0, 0.0, 1.0, 1.0], lit: false, fog: true, cut: 0.0 };

/// Цвет из CSS — линейный
pub fn hex(c: u32) -> Rgb {
    [16, 8, 0].map(|s| {
        let c = f64::from(c >> s & 255) / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    })
}

fn scaled(k: f64) -> DAffine3 {
    DAffine3::from_scale(DVec3::splat(k))
}

impl Default for Props {
    fn default() -> Self {
        Self::new()
    }
}

impl Props {
    pub fn new() -> Self {
        let mut shelf = Shelf::default();
        let atlas = shelf.picture(models::atlas());
        let cracks = shelf.picture(models::cracks());
        let (cube, card) = (shelf.mesh(models::cube()), shelf.mesh(models::card()));
        let bodies = [false, true].map(|slim| Body { limbs: Part::ALL.map(|p| shelf.mesh(p.mesh(slim))) });
        let white = shelf.picture(Picture { width: 1, height: 1, pixels: vec![255; 4] });
        let gear = shelf.picture(gear::sheet());
        let models = around::Models::new(&mut shelf);
        let bottle = models::bottle().map(|t| (shelf.mesh(t.mesh()), shelf.picture(t.picture)));
        let corner = |x: f32, y: f32| Vertex { at: [x, y, 0.0], normal: [0.0, 0.0, 1.0], uv: [0.5; 2], color: [1.0; 3] };
        let drop =
            shelf.mesh(Mesh { vertices: vec![corner(0.0, 0.0), corner(1.0, 0.0), corner(0.0, 1.0)], index: vec![0, 1, 2] });
        Self {
            models,
            bottle,
            drop,
            food: HashMap::new(),
            shelf,
            atlas,
            cracks,
            white,
            gear,
            cube,
            card,
            bodies,
            blocks: HashMap::new(),
            items: HashMap::new(),
            worn: HashMap::new(),
            skins: HashMap::new(),
            list: Vec::new(),
            high: 1080.0,
            eye: DVec3::ZERO,
            air: 0.0,
        }
    }

    fn block(&mut self, id: Id) -> MeshId {
        *self.blocks.entry(id).or_insert_with(|| {
            let boxes = !tables().models[id as usize].is_empty();
            self.shelf.mesh(if boxes { models::boxes(id) } else { models::block(id) })
        })
    }

    fn look(&mut self, item: Item) -> Look {
        if let Some(&look) = self.items.get(&item) {
            return look;
        }
        let look = if item.name() == "poop" {
            Look::Lump(self.shelf.mesh(poop::mesh()), self.shelf.picture(poop::picture()))
        } else if let Some(t) = models::tool(item) {
            let mesh = t.mesh();
            // На земле лежит боком, серединой над точкой
            let hoe = like_stone(item.name()) == "stone_hoe";
            let first =
                if hoe { DQuat::from_rotation_x(0.78) * DQuat::from_rotation_y(-0.65) } else { DQuat::from_rotation_y(-0.35) };
            let turn = DMat3::from_quat(DQuat::from_rotation_z(-1.05) * first);
            let (mut lo, mut hi) = (DVec3::MAX, DVec3::MIN);
            for v in &mesh.vertices {
                let p = turn * DVec3::from_array(v.at.map(f64::from));
                (lo, hi) = (lo.min(p), hi.max(p));
            }
            let (span, mid) = (hi - lo, (hi + lo) / 2.0);
            let size = 0.68 / span.x.max(span.y);
            let place = DAffine3::from_mat3_translation(turn * size, DVec3::new(0.0, span.y * size / 2.0, 0.0) - mid * size);
            Look::Tool(self.shelf.mesh(mesh), self.shelf.picture(t.picture.clone()), place)
        } else {
            let t = tables();
            match item.block() {
                Some(id) if is_model_item(id) => {
                    let mesh = self.block(id);
                    let high = f64::from(self.shelf.meshes[mesh.0 as usize].bounds()[1][1]);
                    Look::Solid(mesh, MODEL, high)
                }
                Some(id) if t.home[id as usize].is_none() && t.farm[id as usize].is_none() => {
                    Look::Solid(self.block(id), BLOCK, 0.5)
                }
                Some(id) => Look::Flat(self.shelf.picture(block_icon(id, FLAT_PX))),
                None => Look::Flat(self.shelf.picture(flat_icon(item))),
            }
        };
        self.items.insert(item, look);
        look
    }

    /// Скин: свой файл или PNG в base64; без него — нарисованный по нику
    fn skin(&mut self, nick: &str, data: Option<&str>) -> (PictureId, bool) {
        let key = data.map_or_else(|| format!("ник {nick}"), str::to_owned);
        if let Some(&s) = self.skins.get(&key) {
            return s;
        }
        let own = data.and_then(base64::decode).and_then(|b| models::read_skin(&b));
        let slim = own.as_ref().is_some_and(models::is_slim);
        let mut picture = own.unwrap_or_else(|| models::default_skin(models::nick_color(nick)));
        models::fill_skin(&mut picture);
        let made = (self.shelf.picture(picture), slim);
        self.skins.insert(key, made);
        made
    }

    /// `place` — в мире; для крупного плана глаз в нуле
    fn put(&mut self, mesh: MeshId, picture: PictureId, place: DAffine3, look: Dress) {
        let (m, t) = (place.matrix3, place.translation - self.eye);
        let row = |k: usize| [m.x_axis[k] as f32, m.y_axis[k] as f32, m.z_axis[k] as f32, t[k] as f32];
        let [r, g, b] = look.light.map(|c| c as f32);
        let actor = Actor {
            place: [row(0), row(1), row(2)],
            color: [r, g, b, look.alpha as f32],
            uv: look.uv,
            more: [f32::from(u8::from(look.lit)), f32::from(u8::from(look.fog)), look.cut, if look.fog { self.air } else { 0.0 }],
        };
        self.list.push((look.paint, mesh, picture, actor));
    }

    /// Свет места, а заодно и дымка для всего, что там нарисуют
    fn lit(&mut self, s: &Session, p: Point) -> Rgb {
        self.air = s.air_at(p);
        s.light_at(p)
    }

    fn finish(&mut self, cast: &mut Cast) {
        self.list.sort_by_key(|a| (a.0, a.1, a.2));
        for (paint, mesh, picture, actor) in self.list.drain(..) {
            cast.add(paint, mesh, picture, actor);
        }
    }

    /// Бутылка с водой: сначала вода и пробка, поверх — стекло
    fn pour(&mut self, b: &Bottle, light: Rgb, near: bool) {
        let look = Dress { light, lit: near, fog: !near, ..PLAIN };
        let [glass, cork] = self.bottle;
        self.put(glass.0, glass.1, b.at, Dress { paint: Paint::Glass, ..look });
        if let Some(place) = b.cork {
            self.put(cork.0, cork.1, place, look);
        }
        let turn = b.at.matrix3;
        let up = (turn.transpose() * b.up).normalize_or(DVec3::Y);
        let [deep, top] = (if b.dirty { [0x6b_6a35, 0x94_9250] } else { [0x3f_9ede, 0x9a_dcff] }).map(hex);
        let faces = flask::water(b.level, up);
        let eye = turn.transpose() * (self.eye - b.at.translation);
        // Пузырьки идут от горлышка вверх, пока не дойдут до поверхности
        let surface = faces.iter().find(|f| f.top).map_or(f64::MIN, |f| f.at[0].dot(up));
        let bubbles = b.fizz.into_iter().flat_map(|t| flask::bubbles(t, up, eye)).filter(|(p, _)| p.dot(up) < surface);
        let bubbles = bubbles.map(|(p, side)| (b.at.transform_point3(p), side, 0.75));
        for (p, side, pale) in bubbles.chain(b.drips.into_iter().flatten().map(|(p, side)| (p, side, 0.1))) {
            let place = DAffine3::from_scale_rotation_translation(DVec3::splat(side), DQuat::IDENTITY, p);
            let light = std::array::from_fn(|k| (top[k] + (1.0 - top[k]) * pale) * light[k]);
            self.put(self.cube, self.white, place, Dress { light, fog: !near, ..PLAIN });
        }
        for f in faces {
            let normal = (turn * f.normal).normalize();
            // Бока светлее к свету: слева-сверху, как у руки
            let shade = 0.82 + 0.26 * normal.dot(DVec3::new(-0.457, 0.762, 0.457));
            let color = if f.top { top } else { deep.map(|c| c * shade) };
            let place = b.at * DAffine3::from_cols(f.at[1] - f.at[0], f.at[2] - f.at[0], f.normal, f.at[0]);
            let light = std::array::from_fn(|k| color[k] * light[k]);
            self.put(self.drop, self.white, place, Dress { paint: Paint::Both, light, fog: !near, ..PLAIN });
        }
    }

    /// Еда перед глазами: объёмная, с откушенными краями
    fn food(&mut self, item: Item, bites: usize, hand: DAffine3, light: Rgb) {
        let bites = if flask::is_dish(item) { 0 } else { bites };
        let (mesh, picture) = *self.food.entry((item, bites)).or_insert_with(|| {
            let t = morsel(item, bites);
            (self.shelf.mesh(t.mesh()), self.shelf.picture(t.picture))
        });
        let turn = DQuat::from_rotation_y(-0.55);
        let place = DAffine3::from_scale_rotation_translation(DVec3::splat(FLAT), turn, DVec3::new(0.0, 0.09, -0.1));
        self.put(mesh, picture, hand * place, Dress { light, lit: true, fog: false, cut: 0.45, ..PLAIN });
    }

    /// Предмет в руке: `hand` — место ладони; `near` — перед глазами, иначе у модели игрока
    fn held(&mut self, item: Item, hand: DAffine3, light: Rgb, near: bool, now: f64) {
        let light = item_light(light, Some(item));
        if flask::is_flask(item) {
            // В руке у модели игрока: стоит в кулаке, вода по горизонту
            let at = hand * DAffine3::from_translation(DVec3::new(0.0, -0.1, 0.0));
            let (level, dirty) = item.info().dirty.map_or((0.0, false), |d| (1.0, d));
            return self.pour(
                &Bottle { at, cork: Some(at), level, dirty, up: DVec3::Y, fizz: None, drips: [None; 6] },
                light,
                near,
            );
        }
        let turn = DQuat::from_rotation_y(-0.55);
        let place = |size: f64, up: f64| {
            let to = if near { DVec3::new(0.0, 0.09 + up, -0.1) } else { DVec3::Y * up };
            DAffine3::from_scale_rotation_translation(DVec3::splat(size), turn, to)
        };
        match self.look(item) {
            Look::Tool(mesh, picture, _) if near => {
                self.put(mesh, picture, hand, Dress { light, lit: true, fog: false, ..PLAIN })
            }
            Look::Tool(mesh, picture, _) => {
                let turn = DQuat::from_euler(EulerRot::XYZ, -1.22, -1.57, 0.0);
                let place = DAffine3::from_scale_rotation_translation(DVec3::splat(0.85), turn, DVec3::ZERO);
                self.put(mesh, picture, hand * place, Dress { light, ..PLAIN });
            }
            Look::Solid(mesh, size, _) => {
                let (size, up) = match item.block() {
                    _ if item.name() == "torch" => (0.5, 0.09), // рука держит рукоять, а не середину
                    Some(LANTERN) => (size * 0.7, 0.08),        // фонарь виден над рукой целиком
                    Some(id) if is_model_item(id) => (size * 0.7, 0.0),
                    _ => (size, 0.0),
                };
                let place = hand * place(size, up);
                self.put(mesh, self.atlas, place, Dress { light, fog: !near, cut: 0.45, ..PLAIN });
                if item.name() == "torch" {
                    self.sparks(place, 0.44, now);
                }
            }
            Look::Flat(picture) => {
                let look = Dress { paint: Paint::Both, light, fog: !near, cut: 0.45, ..PLAIN };
                self.put(self.card, picture, hand * place(FLAT, 0.0), look);
            }
            Look::Lump(mesh, picture) => {
                let place = hand * place(HANDFUL, -0.03);
                self.put(mesh, picture, place, Dress { light, fog: !near, cut: 0.5, ..PLAIN });
            }
        }
    }

    /// Искры и дымок над факелом: летят вверх, как ни наклони руку. Считаются по часам, без памяти
    fn sparks(&mut self, torch: DAffine3, height: f64, now: f64) {
        let base = torch.transform_point3(DVec3::Y * height);
        let size = torch.matrix3.y_axis.length();
        for i in 0..11 {
            let (grey, n) = (i >= 8, f64::from(i));
            let time = now / if grey { 1.5 } else { 0.6 + f64::from(i % 4) * 0.13 } + n * 0.618;
            let life = time.fract();
            let turn = n * 2.4 + time.floor() * 1.7; // каждую новую жизнь — в другую сторону
            let r = 0.05 + life * if grey { 0.1 } else { 0.13 };
            let at = DVec3::new(
                turn.cos() * r + (now * 5.0 + n).sin() * 0.02 * life,
                if grey { 0.18 + life * 0.5 } else { life * 0.42 },
                turn.sin() * r,
            );
            let side = if grey { 0.035 + life * 0.04 } else { 0.065 * (1.0 - life) + 0.008 };
            let (color, alpha) = match life {
                _ if grey => (0x5a_544e, 0.35),
                l if l < 0.3 => (0xff_e27a, 1.0),
                l if l < 0.65 => (0xff_9a2e, 1.0),
                _ => (0xe2_541b, 1.0),
            };
            let paint = if grey { Paint::Glass } else { Paint::Solid };
            let place = DAffine3::from_scale_rotation_translation(DVec3::splat(side * size), DQuat::IDENTITY, base + at * size);
            self.put(self.cube, self.white, place, Dress { paint, light: hex(color), alpha, ..PLAIN });
        }
    }

    fn lying(&mut self, d: &Lying, t: f64, turn: DQuat, light: Rgb) {
        let look = self.look(d.item);
        let p = at(d.at);
        match look {
            Look::Tool(mesh, picture, lie) => {
                let to = self.eye - p;
                let place = DAffine3::from_rotation_translation(DQuat::from_rotation_y(to.x.atan2(to.z)), p);
                self.put(mesh, picture, place * lie, Dress { light, ..PLAIN });
            }
            Look::Solid(mesh, size, _) => {
                let place = DAffine3::from_rotation_translation(DQuat::from_rotation_y(d.spin(t)), p);
                self.put(mesh, self.atlas, place * scaled(size), Dress { light, ..PLAIN });
            }
            Look::Flat(picture) => {
                let turn = if d.item.block().is_some() { DQuat::from_rotation_y(d.spin(t)) } else { turn };
                let place = DAffine3::from_rotation_translation(turn, p) * scaled(FLAT);
                self.put(self.card, picture, place, Dress { paint: Paint::Both, light, cut: 0.5, ..PLAIN });
            }
            Look::Lump(mesh, picture) => {
                // Лежит как упала: середина вещи — на 0,14 выше земли
                let foot = p - DVec3::Y * 0.14;
                let place = DAffine3::from_rotation_translation(DQuat::from_rotation_y(d.spin(0.0)), foot);
                self.put(mesh, picture, place * scaled(LUMP), Dress { light, cut: 0.5, ..PLAIN });
            }
        }
    }

    /// На сколько приподнять вещь над землёй, чтобы высокая модель не стояла в ней по пояс
    pub fn lift(&mut self, item: Item) -> f64 {
        match self.look(item) {
            Look::Solid(_, size, high) if size == MODEL => (high * MODEL - 0.03).max(0.0),
            _ => 0.0,
        }
    }

    fn figure(&mut self, f: &Figure, root: DAffine3, lie: f64, (picture, slim): (PictureId, bool), light: Rgb, now: f64) {
        let light = if f.flash > 0.0 { std::array::from_fn(|k| light[k] * HURT[k]) } else { light };
        let joints = f.joints(root, lie);
        for (limb, place) in joints.limbs {
            let part = match limb {
                Limb::Head => 0,
                Limb::Torso => 1,
                Limb::RightArm => 2,
                Limb::LeftArm => 3,
                Limb::RightLeg => 4,
                Limb::LeftLeg => 5,
                Limb::Cape => continue,
            };
            let mesh = self.bodies[usize::from(slim)].limbs[part];
            self.put(mesh, picture, place, Dress { light, cut: 0.5, ..PLAIN });
        }
        for item in f.worn.into_iter().flatten() {
            let parts = self.worn.entry((item, slim)).or_insert_with(|| {
                gear::worn(item.name(), slim).into_iter().map(|w| (w.part, w.glow, self.shelf.mesh(w.mesh))).collect()
            });
            for (limb, glow, mesh) in parts.clone() {
                let Some((_, place)) = joints.limbs.iter().find(|l| l.0 == limb) else { continue };
                let light = if glow { [1.0; 3] } else { light };
                self.put(mesh, self.gear, *place, Dress { light, cut: 0.5, ..PLAIN });
            }
        }
        if let (Some(item), Some(hand)) = (f.shown, joints.hand) {
            self.held(item, hand, light, false, now);
        }
    }

    /// Свой игрок в окне инвентаря
    pub fn portrait(&mut self, s: &Session, p: &Portrait, cast: &mut Cast) {
        self.eye = DVec3::ZERO;
        let skin = self.skin(&s.nick, s.skin.as_deref());
        let figure = Figure::portrait(p.turn, s.held(), s.inv.worn(), skin.1);
        // Камера на высоте метра в 4,3 от фигурки смотрит на 5 см ниже
        let camera = DAffine3::from_rotation_x((0.05_f64 / 4.3).atan()) * DAffine3::from_translation(DVec3::new(0.0, -1.0, -4.3));
        self.figure(&figure, camera, 0.0, skin, [1.0; 3], s.now);
        self.finish(cast);
    }

    /// Всё, что в мире
    pub fn world(&mut self, s: &Session, cast: &mut Cast, lines: &mut Vec<LinePoint>) {
        self.eye = at(s.camera.at);
        let c = &s.camera;
        let turn = DQuat::from_euler(EulerRot::YXZ, c.yaw, c.pitch, c.roll);
        for d in s.drops.list.values() {
            let light = self.lit(s, Point::new(d.at.x, d.at.y + 0.2, d.at.z));
            self.lying(d, s.drops.t, turn, light);
        }
        for f in &s.falls.list {
            let p = Point::new(f64::from(f.x) + 0.5, f.y + 0.5, f64::from(f.z) + 0.5);
            let (mesh, light) = (self.block(f.id), self.lit(s, p));
            self.put(mesh, self.atlas, DAffine3::from_translation(at(p)), Dress { light, ..PLAIN });
        }
        for r in s.remotes.list.values() {
            let Remote { nick, skin, figure, root, lie, light, pos, .. } = r;
            self.air = s.air_at(Point::new(pos.x, pos.y + 1.4, pos.z));
            let skin = self.skin(nick, skin.as_deref());
            self.figure(figure, *root, *lie, skin, *light, s.now);
        }
        if s.body_shown() {
            self.air = s.air_at(s.eyes());
            let skin = self.skin(&s.nick, s.skin.as_deref());
            self.figure(&s.me, s.my_root(), 0.0, skin, s.hand_light.color, s.now);
        }
        self.around(s, cast);
        if let Some(d) = &s.dig {
            let place = DAffine3::from_translation(DVec3::from_array(d.cell.map(|v| f64::from(v) + 0.5))) * scaled(1.004);
            let stage = (d.progress * f64::from(models::CRACKS)).floor().clamp(0.0, 9.0) as f32 / models::CRACKS as f32;
            let uv = [stage, 0.0, 1.0 / models::CRACKS as f32, 1.0];
            self.put(self.cube, self.cracks, place, Dress { paint: Paint::Decal, uv, fog: false, ..PLAIN });
        }
        self.finish(cast);
        if let Some(hit) = s.outline() {
            self.outline([hit.x, hit.y, hit.z], hit.block, lines);
        }
    }

    /// Рёбра всех коробок блока, чуть снаружи
    fn outline(&self, cell: [i32; 3], id: Id, lines: &mut Vec<LinePoint>) {
        let model = &tables().models[id as usize];
        let whole = [[0.0, 0.0, 0.0, 16.0, 16.0, 16.0]];
        let boxes = model.iter().map(|m| m.bounds);
        let mut edge = |b: [f64; 6]| {
            let point = |k: usize| {
                let p: [f64; 3] = std::array::from_fn(|a| {
                    let far = k >> a & 1 == 1;
                    f64::from(cell[a]) + b[a + if far { 3 } else { 0 }] / 16.0 + if far { 0.002 } else { -0.002 } - self.eye[a]
                });
                LinePoint { at: p.map(|v| v as f32), color: OUTLINE }
            };
            for (a, b) in (0..8).flat_map(|k| (0..3).filter(move |a| k >> a & 1 == 0).map(move |a| (k, k | 1 << a))) {
                lines.extend([point(a), point(b)]);
            }
        };
        if tables().home[id as usize].as_ref().is_some_and(|h| h.rug) {
            // У ковра много мелких коробок — обводим его половину целиком
            let side = |a: usize, far: bool| {
                let list = boxes.clone().map(|b| b[if far { a + 3 } else { a }]);
                if far { list.fold(f64::MIN, f64::max) } else { list.fold(f64::MAX, f64::min) }
            };
            return edge(std::array::from_fn(|i| side(i % 3, i > 2)));
        }
        if model.is_empty() { whole.into_iter().for_each(&mut edge) } else { boxes.for_each(&mut edge) }
    }

    /// Рука перед глазами. Пусто — её не видно
    pub fn hand(&mut self, s: &Session, aspect: f64, cast: &mut Cast) {
        if !s.hand_shown() {
            return;
        }
        self.eye = DVec3::ZERO;
        let light = s.hand_light.color;
        let shot = s.hand.shot(aspect);
        let (picture, slim) = self.skin(&s.nick, s.skin.as_deref());
        let look = Dress { light, fog: false, cut: 0.5, ..PLAIN };
        self.put(self.bodies[usize::from(slim)].limbs[2], picture, shot.right, look);
        if let Some(left) = shot.left {
            self.put(self.bodies[usize::from(slim)].limbs[3], picture, left, look);
        }
        match (shot.item, shot.at) {
            _ if shot.bottle.is_some() => shot.bottle.iter().for_each(|b| self.pour(b, light, true)),
            (Some(item), Some(at)) if flask::is_food(item) => self.food(item, shot.bites, at, light),
            (Some(item), Some(at)) => self.held(item, at, light, true, s.now),
            _ => {}
        }
        self.finish(cast);
    }
}

/// Пиксель скина и там, и тут один и тот же
const _: () = assert!(PX == models::PX);
