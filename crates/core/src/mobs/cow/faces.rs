//! Мимика: двенадцать масок. У каждой своя кость `Face.*`: видна та, что выдвинута и в полный размер, остальные спрятаны
//! внутри головы. Переключают их сами клипы — ключами без перехода, поэтому двух лиц разом не бывает.

use super::model::{COW, CowAnimation, Local, Model, Pose};

macro_rules! expressions {
    ($($id:ident $clip:ident $frame:literal),* $(,)?) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        #[repr(u8)]
        pub enum Expression { $($id),* }

        impl Expression {
            pub const ALL: [Self; 12] = [$(Self::$id),*];

            /// Имя из Blender: кость зовётся `Face.` и это имя
            pub fn name(self) -> &'static str {
                match self { $(Self::$id => stringify!($id)),* }
            }

            /// Образец из памятки в Cow.blend: клип и кадр, с единицы
            pub fn sample(self) -> (CowAnimation, usize) {
                match self { $(Self::$id => (CowAnimation::$clip, $frame)),* }
            }
        }
    };
}

expressions! {
    Neutral Idle 1, Smirk LickNose 31, Curious Curious 38, Happy Jump 16, Angry ShakeBody 41, Scared Scared 13,
    Sad Hurt 14, Chewing Chew 7, Yawn Moo 36, Sleep Sleep 2, Hurt Hurt 4, Blink Idle 41,
}

/// Маска или зрачок видны: спрятанные — в тысячную размера
const SHOWN: f32 = 0.5;

fn shown(l: &Local) -> bool {
    l.size.min_element() > SHOWN
}

impl Model {
    /// Какое лицо у позы; None — ни одного или сразу несколько
    pub fn expression(&self, pose: &Pose) -> Option<Expression> {
        let mut seen = Expression::ALL.into_iter().zip(self.faces).filter(|&(_, bone)| shown(&pose[bone])).map(|f| f.0);
        let first = seen.next();
        first.filter(|_| seen.next().is_none())
    }

    /// Видны ли зрачки: левый и правый
    pub fn pupils(&self, pose: &Pose) -> [bool; 2] {
        self.pupils.map(|bone| shown(&pose[bone]))
    }

    /// Поставить позе лицо из образца: маски, зрачки, челюсть и язык. Голова и тело остаются от клипа
    pub fn wear(&self, pose: &mut Pose, face: Expression) {
        let (anim, frame) = face.sample();
        let clip = &self.clips[anim as usize];
        let mut from = self.rest();
        self.sample(clip, clip.times[(frame - 1).min(clip.times.len() - 1)], &mut from);
        for (i, joint) in self.joints.iter().enumerate() {
            if joint.discrete || matches!(joint.name.as_str(), "Jaw" | "Tongue" | "Tongue.End") {
                pose[i] = from[i];
            }
        }
    }
}

impl Expression {
    /// С какой секунды клипа `anim` на нём это лицо
    pub fn starts(self, anim: CowAnimation) -> Option<f64> {
        let (clip, mut pose) = (anim.clip(), COW.rest());
        clip.times.iter().copied().find_map(|t| {
            COW.sample(clip, t, &mut pose);
            (COW.expression(&pose) == Some(self)).then_some(f64::from(t))
        })
    }
}
