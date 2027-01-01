//! Живое и летучее вокруг: овцы, коровы, куры, враги, частицы, погода, огонь, тени вещей и столбы над местами смерти.

use dreamland_art::mobs::{self, Skin};
use dreamland_art::poop;
use dreamland_art::shelf::{Cast, MeshId, Paint, PictureId, PuppetId, Shelf};
use dreamland_core::blocks::shapes::Blocks;
use dreamland_core::blocks::{full, tables};
use dreamland_core::items::Item;
use dreamland_core::math::{Point, floor, smoothstep};
use dreamland_core::mobs::cow::grown;
use dreamland_core::mobs::sheep::rig::{FACE_PART, wool_tint};
use glam::{Affine3A, DAffine3, DQuat, DVec3, EulerRot};

use super::{Dress, HURT, Look, PLAIN, Props, hex};
use crate::creatures::{Foe, Rig};
use crate::debug::edges;
use crate::drops::Lying;
use crate::figure::at;
use crate::gauge::Gauge;
use crate::light::Rgb;
use crate::mobs::bones::EYE;
use crate::mobs::model::Part;
use crate::mobs::{cow, flock};
use crate::particles::Pool;
use crate::poop::patches;
use crate::session::Session;
use crate::stranger::{Stand, TALL, WIDE};
use crate::studio::Studio;

/// Раненый враг вспыхивает
const RED: u32 = 0xff_3731;
/// Ореолы глаз: у скелета и у Сумрачника
const COLD: Rgb = [16.0 / 255.0, 225.0 / 255.0, 1.0];
const AMBER: Rgb = [1.0, 0.53, 0.085];
/// Пламя костра ярче белого: на высокой графике вокруг ореол
const FLAME: f64 = 1.12;
const FLAME_FPS: f64 = 11.0;
/// Погода просвечивает
const WEATHER: f64 = 0.87;
/// Мягкая тень под вещью: радиус у обычной и у инструмента
const SHADOW: [f64; 2] = [0.34, 0.48];
/// Участков тени в кадре
const SHADOWS: usize = 512;
/// Человек вдалеке почти чёрный: светлеет только от дымки, как деревья рядом
const INK: f64 = 0.03;
/// и дымки на нём вдвое меньше, чем на них: он чуть темнее
const HAZE: f32 = 0.5;

/// Какашка в полёте: ширина, блоков
const FLYING: f64 = 0.36;
/// Следы видны не дальше
const SPLAT_RANGE: f64 = 64.0;
/// Грани блока темнее верха: −X, +X, −Y, +Y, −Z, +Z
const SIDES: [f64; 6] = [0.72, 0.72, 0.5, 1.0, 0.86, 0.86];

/// Модели и картинки мобов и эффектов
pub struct Models {
    wool: PictureId,
    faces: PictureId,
    sheep: [Option<MeshId>; 14],
    cow: PuppetId,
    grain: PictureId,
    foe: MeshId,
    /// Модели из Blockbench: общий куб и картинки по порядку `Skin::ALL`
    skin: MeshId,
    skins: [PictureId; 4],
    blade: (MeshId, PictureId),
    halo: (MeshId, PictureId),
    sprites: PictureId,
    flame: (MeshId, PictureId),
    beam: (MeshId, PictureId),
    shadow: (MeshId, PictureId),
    splat: PictureId,
    /// Человек вдалеке: картинки разной высоты, точек
    far: Vec<(u32, PictureId)>,
}

impl Models {
    pub fn new(s: &mut Shelf) -> Self {
        let mut both = |(m, p)| (s.mesh(m), s.picture(p));
        let (blade, halo, beam) = (both(mobs::bone_blade()), both(mobs::halo()), both(mobs::beam()));
        let flame = both((mobs::flame_cross(), mobs::flame()));
        let shadow = both((mobs::floor(), mobs::shadow()));
        Self {
            wool: s.picture(mobs::fleece()),
            faces: s.picture(mobs::faces()),
            sheep: mobs::sheep().map(|m| m.map(|m| s.mesh(m))),
            cow: mobs::cow(s),
            grain: s.picture(mobs::grain()),
            foe: s.mesh(mobs::foe_cube()),
            skin: s.mesh(mobs::skin_cube()),
            skins: Skin::ALL.map(|k| s.picture(k.picture())),
            blade,
            halo,
            sprites: s.picture(mobs::sprites()),
            flame,
            beam,
            shadow,
            splat: s.picture(poop::splat()),
            far: mobs::far().into_iter().map(|p| (p.height, s.picture(p))).collect(),
        }
    }
}

fn mix(a: Rgb, b: Rgb, k: f64) -> Rgb {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k)
}

fn times(a: Rgb, b: Rgb) -> Rgb {
    std::array::from_fn(|i| a[i] * b[i])
}

impl Props {
    /// Всё живое и летучее одного кадра
    pub(super) fn around(&mut self, s: &Session, cast: &mut Cast) {
        self.beasts(s, cast);
        for f in s.foes.list.values().filter(|f| f.body.seen) {
            self.foe(f, s);
        }
        for pool in [&s.fx.air, &s.fx.fire, &s.fx.flock, &s.fx.foes] {
            self.particles(s, pool);
        }
        self.air = 1.0;
        for b in &s.fx.specks {
            let place = DAffine3::from_scale_rotation_translation(
                DVec3::from_array(b.size),
                DQuat::from_rotation_z(b.turn),
                DVec3::from_array(b.at),
            );
            self.put(self.cube, self.white, place, Dress { paint: Paint::Glass, light: b.color, alpha: WEATHER, ..PLAIN });
        }
        // Пылинки и капли пещер
        self.air = 0.0;
        for m in &s.cave.motes {
            let (p, size) = if m.splash {
                (DVec3::Y * 0.2, DVec3::new(0.19, 0.025, 0.19))
            } else {
                let high = if m.rise < 0.0 { 0.11 } else { 0.032 };
                (DVec3::X * 0.06 * (m.life * 4.0).sin(), DVec3::new(0.032, high, 0.032))
            };
            let place = DAffine3::from_scale_rotation_translation(size, DQuat::IDENTITY, at(m.at) + p);
            self.put(self.cube, self.white, place, Dress { light: hex(m.color), ..PLAIN });
        }
        self.stranger(s);
        self.flames(s);
        self.beams(s);
        self.poops(s);
        let mut left = SHADOWS;
        for d in s.drops.list.values().filter(|d| !d.flying()) {
            self.shadow(s, d, &mut left);
        }
    }

    /// Человек вдалеке: силуэт лицом к игроку. Картинка — точка в точку, иначе издали он мерцал бы
    fn stranger(&mut self, s: &Session) {
        let Some(Stand { at: feet, .. }) = s.stranger.stand else { return };
        let p = Point::new(feet.x, feet.y + TALL / 2.0, feet.z);
        let to = self.eye - at(p);
        let dots = TALL / to.length() / (2.0 * (s.fov.to_radians() / 2.0).tan()) * self.high;
        let Some(&(_, picture)) = self.models.far.iter().min_by_key(|(h, _)| (f64::from(*h) - dots).abs() as u32) else { return };
        let light = self.lit(s, p).map(|c| c * INK);
        self.air *= HAZE;
        let turn = DQuat::from_rotation_y(to.x.atan2(to.z));
        let place = DAffine3::from_scale_rotation_translation(DVec3::new(WIDE, TALL, 1.0), turn, at(p));
        self.put(self.card, picture, place, Dress { paint: Paint::Glass, light, ..PLAIN });
    }

    /// Корова целиком: `place` — в мире, `skin` — матрицы её костей
    pub fn cow(&self, place: DAffine3, skin: &cow::Puppet, light: Rgb, fog: f32, cast: &mut Cast) {
        let root = DAffine3 { translation: place.translation - self.eye, ..place };
        let root = Affine3A::from_mat3_translation(root.matrix3.as_mat3(), root.translation.as_vec3());
        let bones = skin.skin.iter().map(|m| {
            let m = root * *m;
            [0, 1, 2].map(|k| [m.x_axis[k], m.y_axis[k], m.z_axis[k], m.translation[k]])
        });
        cast.doll(self.models.cow, light.map(|c| c as f32), fog, self.air * fog, bones);
    }

    /// Просмотрщик: корова и поверх неё — скелет, оси, коробка. Место — ноль, глаз — тоже: камера вся в матрице вида
    pub fn studio(&mut self, st: &Studio, cow: &mut Cast, marks: &mut Cast) {
        (self.eye, self.air) = (DVec3::ZERO, 0.0);
        let place = cow::place(DVec3::ZERO, 0.0, 1.0);
        self.cow(place, &st.cow, [1.0; 3], f32::from(u8::from(st.shade)), cow);
        let [bones, axes, hitbox] = st.marks;
        let mut stick = |a: DVec3, b: DVec3, thick: f64, color: u32| {
            let (mid, along) = ((a + b) / 2.0, b - a);
            let turn =
                if along.length() > 1e-6 { DQuat::from_rotation_arc(DVec3::Z, along.normalize()) } else { DQuat::IDENTITY };
            let size = DVec3::new(thick, thick, along.length() + thick);
            let look = Dress { light: hex(color), fog: false, ..PLAIN };
            self.put(self.cube, self.white, DAffine3::from_scale_rotation_translation(size, turn, mid), look);
        };
        if bones {
            for (a, b) in st.cow.sticks() {
                stick(place.transform_point3(a), place.transform_point3(b), 0.012, 0x2b_d97c);
            }
        }
        for bone in st.cow.bones.iter().filter(|_| axes) {
            let at = place.transform_point3(bone.translation.as_dvec3());
            for (axis, color) in [(bone.x_axis, 0xe5_4040), (bone.y_axis, 0x3f_c04a), (bone.z_axis, 0x3f_7de5)] {
                let to = place.transform_vector3(axis.as_dvec3()).normalize_or_zero();
                stick(at, at + to * 0.07, 0.008, color);
            }
        }
        if hitbox {
            for (a, b) in edges(st.cow.hitbox()) {
                stick(a, b, 0.01, 0xff_6843);
            }
        }
        self.finish(marks);
    }

    fn beasts(&mut self, s: &Session, cast: &mut Cast) {
        for (&id, b) in s.herd.list.iter().filter(|(_, b)| b.seen) {
            let up = if b.kind > 0 { 0.75 } else { 0.8 };
            let light = self.lit(s, Point::new(b.at.x, b.at.y + up, b.at.z));
            let light = if b.flash > 0.0 { times(light, HURT) } else { light };
            if let Some(puppet) = &b.cow {
                self.cow(cow::place(at(b.at), b.yaw, grown(b.young)), puppet, light, 1.0, cast);
                continue;
            }
            if b.kind > 0 {
                for &(place, color) in &b.boxes {
                    self.put(self.cube, self.white, place, Dress { light: times(color, light), ..PLAIN });
                }
                continue;
            }
            let tint = wool_tint(if b.coat != 0 { b.coat } else { id });
            let mut parts = Vec::with_capacity(14);
            flock::draw(b, light, tint, |part, place, color| parts.push((part, place, color)));
            for (part, place, light) in parts {
                let Some(mesh) = self.models.sheep[part] else { continue };
                let (picture, uv) =
                    if part == FACE_PART { (self.models.faces, mobs::face_spot(b.shown)) } else { (self.models.wool, PLAIN.uv) };
                self.put(mesh, picture, place, Dress { light, uv, cut: 0.5, ..PLAIN });
            }
        }
    }

    fn foe(&mut self, f: &Foe, s: &Session) {
        let light = self.lit(s, Point::new(f.at.x, f.at.y + f.species().h * 0.65, f.at.z));
        let hurt = |c: Rgb| if f.flash > 0.0 { mix(c, hex(RED), f.flash * 3.0) } else { c };
        match &f.body.rig {
            Rig::Plain(r) => {
                for (p, &place) in r.parts.iter().zip(&f.body.places) {
                    let color = hurt(if p.glow { p.color } else { times(p.color, light) });
                    let Some(tile) = p.tile else {
                        self.put(self.models.foe, self.models.grain, place, Dress { light: color, ..PLAIN });
                        continue;
                    };
                    self.brick(Skin::Dusk, tile, place, color);
                    if p.glow && light[1] < 0.65 {
                        let place = place * DAffine3::from_scale(DVec3::new(0.33, 0.64, 1.0));
                        self.halo(place, AMBER, 0.65 - light[1]);
                    }
                }
            }
            Rig::Bony(r) => {
                self.bricks(Skin::Skeleton, &r.parts, &f.body.places, r.glow, light, hurt);
                let eyes = r.parts.iter().zip(&f.body.places).filter(|(p, _)| p.glow && p.tile == EYE && r.glow > 0.0);
                for (_, &place) in eyes {
                    self.halo(place, COLD, r.glow * (1.15 - 0.75 * light[1].min(1.0)));
                }
                if let Some(place) = f.body.blade {
                    let (mesh, picture) = self.models.blade;
                    self.put(mesh, picture, place, Dress { light: hurt(light), ..PLAIN });
                }
            }
            Rig::Furry(r) => self.bricks(Skin::Bear, &r.parts, &f.body.places, 1.0, light, hurt),
            Rig::Rocky(r) => self.bricks(Skin::Crag, &r.parts, &f.body.places, r.glow, light, hurt),
        }
    }

    /// Коробки модели из Blockbench
    fn bricks(&mut self, skin: Skin, parts: &[Part], places: &[DAffine3], glow: f64, light: Rgb, hurt: impl Fn(Rgb) -> Rgb) {
        for (p, &place) in parts.iter().zip(places) {
            let color = if p.glow { [glow; 3] } else { light.map(|c| c * p.light) };
            self.brick(skin, p.tile, place, hurt(color));
        }
    }

    fn brick(&mut self, skin: Skin, tile: u32, place: DAffine3, light: Rgb) {
        self.put(self.models.skin, self.models.skins[skin as usize], place, Dress { light, uv: skin.spot(tile), ..PLAIN });
    }

    fn halo(&mut self, place: DAffine3, color: Rgb, shine: f64) {
        let (mesh, picture) = self.models.halo;
        self.put(mesh, picture, place, Dress { paint: Paint::Glow, light: color.map(|c| c * shine), ..PLAIN });
    }

    fn particles(&mut self, s: &Session, pool: &Pool) {
        const STEP: f32 = 1.0 / mobs::SPRITES as f32;
        for p in &pool.sprites {
            let uv = [p.tile as f32 * STEP, 0.0, STEP, 1.0];
            let at = p.place.translation;
            self.air = s.air_at(Point::new(at.x, at.y, at.z));
            self.put(self.card, self.models.sprites, p.place, Dress { light: p.color, uv, cut: 0.5, ..PLAIN });
        }
    }

    /// Пламя костров: две плоскости крест-накрест
    fn flames(&mut self, s: &Session) {
        const STEP: f32 = 1.0 / mobs::FLAME_FRAMES as f32;
        let frame = (s.fx.t * FLAME_FPS) as u32 % mobs::FLAME_FRAMES;
        let (mesh, picture) = self.models.flame;
        for &[x, y, z] in &s.fires {
            // Соседние костры — не близнецы
            let turn = f64::from((x * 7 + z * 13).rem_euclid(4)) * std::f64::consts::FRAC_PI_2;
            let foot = DVec3::new(f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5);
            self.air = s.air_at(Point::new(foot.x, foot.y, foot.z));
            let power = s.gauges.get(&[x, y, z]).map_or(1.0, Gauge::strength);
            let place = DAffine3::from_scale_rotation_translation(DVec3::splat(power), DQuat::from_rotation_y(turn), foot);
            let uv = [frame as f32 * STEP, 0.0, STEP, 1.0];
            self.put(mesh, picture, place, Dress { paint: Paint::Both, light: [FLAME; 3], uv, cut: 0.5, ..PLAIN });
        }
    }

    /// Столбы света над вещами погибшего. Вблизи сужаются: иначе слепят и мешают собирать
    fn beams(&mut self, s: &Session) {
        let (mesh, picture) = self.models.beam;
        let alpha = 0.72 + (s.fx.t * 2.2).sin() * 0.16;
        for g in &s.graves {
            let to = at(g.at) - self.eye;
            let wide = ((to.x.hypot(to.z) - 2.0) / 6.0).min(1.0);
            if wide <= 0.0 {
                continue;
            }
            let place = DAffine3::from_scale_rotation_translation(
                DVec3::new(wide, 1.0, 1.0),
                DQuat::from_rotation_y((-to.x).atan2(-to.z)),
                at(g.at) - DVec3::Y * 0.2,
            );
            self.put(mesh, picture, place, Dress { paint: Paint::Glow, alpha, fog: false, ..PLAIN });
        }
    }

    /// Летящие какашки кувыркаются; следы от них лежат на стенах и полу
    fn poops(&mut self, s: &Session) {
        // Первый миг она ещё у самых глаз бросившего
        for l in s.fx.poops.iter().filter(|l| l.t > 0.04) {
            let light = self.lit(s, l.at);
            let Look::Lump(mesh, picture) = self.look(Item::of("poop")) else { return };
            let turn = DQuat::from_euler(EulerRot::YXZ, l.speed.x.atan2(l.speed.z), l.t * 9.0, 0.3);
            let place = DAffine3::from_scale_rotation_translation(DVec3::splat(FLYING), turn, at(l.at))
                * DAffine3::from_translation(DVec3::Y * -poop::HIGH / 2.0);
            self.put(mesh, picture, place, Dress { light, cut: 0.5, ..PLAIN });
        }
        let (mesh, _) = self.models.shadow;
        for splat in &s.fx.splats {
            if at(splat.at).distance_squared(self.eye) > SPLAT_RANGE * SPLAT_RANGE {
                continue;
            }
            let alpha = splat.alpha();
            for p in patches(&s.world, splat, splat.half()) {
                let light = self.lit(s, p.mid).map(|c| c * SIDES[p.face]);
                self.put(mesh, self.models.splat, p.place, Dress { paint: Paint::Decal, light, alpha, uv: p.uv, ..PLAIN });
            }
        }
    }

    /// Мягкая тень вещи на каждой клетке пола под ней: на уступе она обрывается
    fn shadow(&mut self, s: &Session, d: &Lying, left: &mut usize) {
        let p = at(d.at);
        let fade = 1.0 - smoothstep(100.0, 256.0, p.distance_squared(self.eye));
        if fade <= 0.0 {
            return;
        }
        let r = SHADOW[usize::from(crate::hand::has_model(d.item.name()))];
        let (t, h) = (tables(), floor(p.y + 0.02));
        let alpha = fade * 0.65 * (1.0 - smoothstep(0.14, 0.93, p.y - f64::from(h)));
        let (mesh, picture) = self.models.shadow;
        for x in floor(p.x - r)..=floor(p.x + r) {
            for z in floor(p.z - r)..=floor(p.z + r) {
                let (below, above) = (s.world.get(x, h - 1, z) as usize, s.world.get(x, h, z) as usize);
                let bare = !full(below as u16) || t.low[below] != 0.0;
                if bare || t.opaque[above] != 0 || t.liquid[above] != 0 || alpha <= 0.0 || *left == 0 {
                    continue;
                }
                *left -= 1;
                let corner = DVec3::new(f64::from(x), f64::from(h), f64::from(z));
                // Круг тени — вся картинка: −1…1 вокруг вещи
                let at = |c: f64, mid: f64| ((c - mid) / r / 2.0 + 0.5) as f32;
                let size = (0.5 / r) as f32;
                let uv = [at(corner.x, p.x), at(corner.z, p.z), size, size];
                let look = Dress { paint: Paint::Decal, alpha, uv, fog: false, ..PLAIN };
                self.put(mesh, picture, DAffine3::from_translation(corner), look);
            }
        }
    }
}
