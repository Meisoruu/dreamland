//! Корова, сделанная в Blender: модель, скелет, клипы и мимика — из `data/Cow.glb`, здесь — их чтение и проигрывание.
//! Как корова живёт — в `sheep/cow.rs`: там же, где остальные животные.

mod faces;
mod glb;
mod model;
mod play;

use std::sync::LazyLock;

use glam::{Affine3A, Vec3};

use super::sheep::rig::Hitbox;
pub use faces::Expression;
pub use glb::Interpolation;
pub use model::{
    COW, Clip, CowAnimation, JOINTS, Joint, Local, Material, Matrices, Model, Part, Pose, Track, Tracks, Vertex, skinned,
};
pub use play::{FADE, Playback};

/// Блоков в единице модели: один размер на всю корову. С ним спина и рога на той же высоте, что у прежней
pub const SCALE: f64 = 0.625;

/// Рост: взрослая — 1, новорождённый телёнок — чуть больше половины
pub fn grown(young: i32) -> f64 {
    1.0 - f64::from(young) * 0.47 / 15.0
}

/// Коробка взрослой, блоков, в системе зверя (вперёд — −Z): когда стоит и когда лежит. Рога, уши и хвост — снаружи:
/// по ним не целятся
pub static BOXES: LazyLock<[Hitbox; 2]> = LazyLock::new(|| [CowAnimation::Idle, CowAnimation::Sleep].map(around));

fn around(anim: CowAnimation) -> Hitbox {
    let (mut pose, mut bones) = (COW.rest(), [Affine3A::IDENTITY; JOINTS]);
    let mut skin = bones;
    COW.sample(anim.clip(), 0.0, &mut pose);
    COW.solve(&pose, &mut bones);
    COW.skin(&bones, &mut skin);
    let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
    for v in COW.parts.iter().flat_map(|p| &p.vertices) {
        let name = COW.joints[usize::from(v.joints[0])].name.as_str();
        if !["Horn", "Ear", "Tail", "Hair", "Tongue"].iter().any(|n| name.starts_with(n)) {
            let p = skinned(v, &skin).0;
            (lo, hi) = (lo.min(p), hi.max(p));
        }
    }
    let [lo, hi] = [lo, hi].map(|p| p.as_dvec3() * SCALE);
    Hitbox { x: [-hi.x, -lo.x], y: [0.0, hi.y], z: [-hi.z, -lo.z] }
}

/// Как быстро идти, чтобы копыта не скользили, — из самих клипов
#[derive(Clone, Copy, Debug)]
pub struct Gait {
    /// Блоков в секунду у взрослой
    pub walk: f64,
    pub run: f64,
    /// Когда в прыжке все копыта в воздухе, с от начала клипа
    pub air: (f64, f64),
}

pub static GAIT: LazyLock<Gait> = LazyLock::new(|| Gait {
    walk: COW.pace(CowAnimation::Walk) * SCALE,
    run: COW.pace(CowAnimation::Run) * SCALE,
    air: COW.air(CowAnimation::Jump),
});
