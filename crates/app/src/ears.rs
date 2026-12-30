//! Между игрой и звуком: что сессия просит сыграть, то и уходит в смеситель.

use dreamland_audio::{Cmd, Sound};
use dreamland_client::session::Cue;
use dreamland_client::shell::Shell;

pub struct Ears {
    sound: Sound,
    volume: f64,
    cave: (f64, f64),
    /// Были в мире прошлым кадром
    inside: bool,
}

impl Ears {
    pub fn new(shell: &Shell) -> Self {
        let volume = shell.memory.settings.volume;
        let seed = std::time::UNIX_EPOCH.elapsed().map_or(1, |t| t.subsec_nanos());
        Self { sound: Sound::start(volume, seed), volume, cave: (0.0, 0.0), inside: false }
    }

    /// Каждый кадр после правил игры
    pub fn hear(&mut self, shell: &mut Shell) {
        let volume = shell.memory.settings.volume;
        if std::mem::replace(&mut self.volume, volume) != volume {
            self.sound.send(Cmd::Volume(volume));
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
                Cue::Sound(name, gain, side) => Cmd::Play(name, gain, side),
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
