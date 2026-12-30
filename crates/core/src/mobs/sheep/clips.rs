//! Клипы овцы. Сами дорожки — в clips.json: части из rig.rs, сдвиг в пикселях модели, поворот в градусах.
//! Знаки: голова rot.x < 0 — нос вниз, rot.z — наклон набок; нога rot.x > 0 — копыто вперёд; ухо rot.z > 0 — вниз;
//! хвост rot.x < 0 — вверх; root — всё тело; body — пивот внизу, его масштаб — сжатие и растяжение туловища.

use std::sync::LazyLock;

use super::rig::PARTS;
use crate::mobs::anim::{Animator, Clips, Layer, Spring};

macro_rules! clips {
    ($($id:ident $name:literal),* $(,)?) => {
        /// Порядок клипов = номер клипа в сети: менять — только вместе с версией протокола
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        #[repr(u8)]
        pub enum Clip { $($id),* }

        impl Clip {
            pub const ALL: &[Self] = &[$(Self::$id),*];

            pub fn name(self) -> &'static str {
                match self { $(Self::$id => $name),* }
            }
        }
    };
}

clips! {
    Idle "idle", Walk "walk", Graze "graze", Yawn "yawn", Sleep "sleep", Jump "jump", Scared "scared", Hurt "hurt",
    Death "death", JoyHop "joy_hop", PanicRun "panic_run", Headbutt "headbutt", Stretch "stretch", Crouch "crouch",
    NoticePlayer "notice_player", Wake "wake", UpperIdle "upperIdle", UpperWalk "upperWalk",
    UpperCurious "upperCurious", UpperSleep "upperSleep", UpperRun "upperRun",
}

/// Разобранные клипы: файл проверяют тесты, поэтому ошибка в нём — ошибка сборки, а не игрока
pub static CLIPS: LazyLock<Clips> = LazyLock::new(|| {
    let raw = serde_json::from_str(include_str!("clips.json")).expect("clips.json");
    let names: Vec<&str> = PARTS.iter().map(|p| p.name).collect();
    Clips::parse(&raw, &names).unwrap_or_else(|e| panic!("clips.json: {e}"))
});

impl Clip {
    /// Клипов всего тела; дальше — верхний слой
    pub const BASE: usize = Self::UpperIdle as usize;

    pub fn duration(self) -> f64 {
        CLIPS.list[self as usize].duration
    }
}

/// Верхний слой прибавляется к базовому: голова, уши, хвост
pub const LAYERS: [Layer; 2] = [
    Layer { name: "base", additive: false, mask: None },
    Layer { name: "upper", additive: true, mask: Some(&["head", "earL", "earR", "tail", "tuft", "tuftTop"]) },
];

/// Уши отстают от головы (подпрыгнула — уши вниз, повернула — качнулись), хвост — от туловища
pub const SPRINGS: [Spring; 4] = [
    Spring { part: "earL", axis: 2, src: "head", k: 140.0, damp: 9.0, gain: [0.0, 1.6, 0.0, 6.0], limit: 0.8 },
    Spring { part: "earR", axis: 2, src: "head", k: 140.0, damp: 9.0, gain: [0.0, 1.6, 0.0, -6.0], limit: 0.8 },
    Spring { part: "tail", axis: 0, src: "body", k: 110.0, damp: 8.0, gain: [0.0, 1.5, 3.0, 0.0], limit: 0.7 },
    Spring { part: "tail", axis: 1, src: "body", k: 110.0, damp: 8.0, gain: [-3.0, 0.0, 0.0, 5.0], limit: 0.7 },
];

pub fn animator() -> Animator {
    let names: Vec<&str> = PARTS.iter().map(|p| p.name).collect();
    Animator::new(&names, CLIPS.clone(), &LAYERS, &SPRINGS)
}
