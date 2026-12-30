//! Звук dreamland: банк записей, смеситель и вывод на колонки. Что и когда играть, решает игра.
//!
//! Смеситель повторяет узлы Web Audio, на которых звучала прежняя игра; сверка — `golden/audio.mjs`.

pub mod bank;
pub mod mixer;
mod out;
pub mod palette;

pub use mixer::Cmd;
pub use out::Sound;
