//! Живое и летучее вокруг: овцы, коровы, куры, враги, частицы, погода, огонь, тени вещей и столбы над местами смерти.

use dreamland_art::mobs;
use dreamland_art::shelf::{MeshId, Paint, PictureId, Shelf};
use dreamland_core::blocks::shapes::Blocks;
use dreamland_core::blocks::tables;
use dreamland_core::math::{Point, floor, smoothstep};
use dreamland_core::mobs::sheep::rig::{FACE_PART, wool_tint};
use glam::{DAffine3, DQuat, DVec3};

use super::{Dress, HURT, PLAIN, Props, hex};
use crate::creatures::{Foe, Rig};
use crate::drops::Lying;
use crate::figure::at;
use crate::light::Rgb;
use crate::mobs::bones::EYE;
use crate::mobs::flock;
use crate::particles::Pool;
use crate::session::Session;

/// Раненый враг вспыхивает
const RED: u32 = 0xff_3731;
/// Пламя костра ярче белого: на высокой графике вокруг ореол
const FLAME: f64 = 1.12;
const FLAME_FPS: f64 = 11.0;
/// Погода просвечивает
const WEATHER: f64 = 0.87;
/// Мягкая тень под вещью: радиус у обычной и у инструмента
const SHADOW: [f64; 2] = [0.34, 0.48];
/// Участков тени в кадре
const SHADOWS: usize = 512;

/// Модели и картинки мобов и эффектов
pub struct Models {
    wool: PictureId,
    faces: PictureId,
    sheep: [Option<MeshId>; 14],
    grain: PictureId,
    foe: MeshId,
    bones: PictureId,
    blade: (MeshId, PictureId),
    halo: (MeshId, PictureId),
    sprites: PictureId,
    flame: (MeshId, PictureId),
    beam: (MeshId, PictureId),
    shadow: (MeshId, PictureId),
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
            grain: s.picture(mobs::grain()),
            foe: s.mesh(mobs::foe_cube()),
            bones: s.picture(mobs::bones()),
            blade,
            halo,
            sprites: s.picture(mobs::sprites()),
            flame,
            beam,
            shadow,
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
    pub(super) fn around(&mut self, s: &Session) {
        self.beasts(s);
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
        self.flames(s);
        self.beams(s);
        let mut left = SHADOWS;
        for d in s.drops.list.values().filter(|d| !d.flying()) {
            self.shadow(s, d, &mut left);
        }
    }

    fn beasts(&mut self, s: &Session) {
        for (&id, b) in s.herd.list.iter().filter(|(_, b)| b.seen) {
            let up = if b.kind > 0 { 0.75 } else { 0.8 };
            let light = self.lit(s, Point::new(b.at.x, b.at.y + up, b.at.z));
            let light = if b.flash > 0.0 { times(light, HURT) } else { light };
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
                    let color = if p.glow { p.color } else { times(p.color, light) };
                    self.put(self.models.foe, self.models.grain, place, Dress { light: hurt(color), ..PLAIN });
                }
            }
            Rig::Bony(r) => {
                for (p, &place) in r.parts.iter().zip(&f.body.places) {
                    let color = if p.glow { [r.glow; 3] } else { light.map(|c| c * p.light) };
                    let look = Dress { light: hurt(color), uv: mobs::bone_spot(p.tile), ..PLAIN };
                    self.put(self.models.foe, self.models.bones, place, look);
                    if p.glow && p.tile == EYE && r.glow > 0.0 {
                        let (mesh, picture) = self.models.halo;
                        let shine = r.glow * (1.15 - 0.75 * light[1].min(1.0));
                        self.put(mesh, picture, place, Dress { paint: Paint::Glow, light: [shine; 3], ..PLAIN });
                    }
                }
                if let Some(place) = f.body.blade {
                    let (mesh, picture) = self.models.blade;
                    self.put(mesh, picture, place, Dress { light: hurt(light), ..PLAIN });
                }
            }
        }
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
            let place = DAffine3::from_rotation_translation(DQuat::from_rotation_y(turn), foot);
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
                let bare = t.opaque[below] == 0 || t.low[below] != 0.0;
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
