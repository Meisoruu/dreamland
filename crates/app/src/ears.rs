//! Между игрой и звуком: что сессия просит сыграть, то и уходит в смеситель.

use dreamland_audio::{Cmd, Sound};
use dreamland_client::session::Cue;
use dreamland_client::shell::Shell;
use dreamland_client::sounds::{Group, gain, group};

/// При обычном ползунке «Окружение» всё звучит как записано; погода считает от него же
const USUAL_WORLD: f64 = 0.65;

pub struct Ears {
    sound: Sound,
    volume: f64,
    /// Музыка и игроки
    parts: (f64, f64),
    cave: (f64, f64),
    /// Окно уже что-то показало. Видеокарту могут перезапустить на ходу — музыка от этого не обрывается
    shown: bool,
    /// На экране главное меню: пора его музыке
    theme: bool,
    /// Были в мире прошлым кадром
    inside: bool,
}

impl Ears {
    pub fn new(shell: &Shell) -> Self {
        let volume = shell.memory.settings.volume;
        let seed = std::time::UNIX_EPOCH.elapsed().map_or(1, |t| t.subsec_nanos());
        Self {
            sound: Sound::start(volume, seed),
            volume,
            parts: (1.0, 1.0),
            cave: (0.0, 0.0),
            shown: false,
            theme: false,
            inside: false,
        }
    }

    /// Каждый кадр после правил игры; `shown` — в окне есть картинка
    pub fn hear(&mut self, shell: &mut Shell, shown: bool) {
        let volume = shell.memory.settings.volume;
        if std::mem::replace(&mut self.volume, volume) != volume {
            self.sound.send(Cmd::Volume(volume));
        }
        let set = &shell.memory.settings;
        let parts = (set.music, set.players);
        if std::mem::replace(&mut self.parts, parts) != parts {
            self.sound.send(Cmd::Parts(parts.0, parts.1));
        }
        let world = set.ambient / USUAL_WORLD;
        let level = [gain(set.blocks), gain(set.players), world];
        if let Some(v) = shell.menu.breeze.take() {
            self.sound.send(Cmd::Menu("panel", v));
        }
        self.shown |= shown;
        let theme = self.shown && shell.at_menu();
        if std::mem::replace(&mut self.theme, theme) != theme {
            self.sound.send(Cmd::Theme(theme));
        }
        let Some(s) = &mut shell.session else {
            if std::mem::take(&mut self.inside) {
                self.sound.leave();
                self.cave = (0.0, 0.0);
            }
            return;
        };
        self.inside = true;
        for cue in s.cues.drain(..) {
            self.sound.send(match cue {
                Cue::Sound(name, v, side) => {
                    let k = match group(name) {
                        Group::Blocks => level[0],
                        Group::Players => level[1],
                        Group::World => level[2],
                        Group::Weather => 1.0,
                    };
                    Cmd::Play(name, v * k, side)
                }
                Cue::World(name, v, side) => Cmd::Play(name, v * world, side),
                Cue::Beast(name, v, side, rate) => Cmd::Rated(name, v * world, side, rate),
                Cue::Spin(seconds) => Cmd::Spin(seconds),
                Cue::StopSpin => Cmd::StopSpin,
                Cue::Ring(seconds) => Cmd::Ring(seconds),
                Cue::StopRing => Cmd::StopRing,
                Cue::Hush(on) => Cmd::Hush(on),
                Cue::Music(name) => {
                    self.sound.music(name);
                    continue;
                }
            });
        }
        let cave = (s.cave.fade, s.cave.room);
        if std::mem::replace(&mut self.cave, cave) != cave {
            self.sound.send(Cmd::Cave(cave.0, cave.1));
        }
    }
}

#[cfg(test)]
mod tests {
    use dreamland_client::sounds::BANK;

    /// Игра просит только то, что записано, и всё записанное ей известно
    #[test]
    fn the_bank_holds_every_name() {
        assert!(BANK.iter().copied().eq(dreamland_audio::palette::PALETTE.iter().map(|r| r.0)));
    }
}
