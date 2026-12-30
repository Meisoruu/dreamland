//! Что нажато сейчас: движение, взгляд, удержания и разовые действия. Какая клавиша что делает, знает `binds`.
//! Взаимодействие: сразу `Place`, при удержании — повтор раз в четверть секунды.

use crate::binds::{Binds, Place, Press};

/// Радиан на точку движения мыши
const MOUSE: f64 = 0.0024;
/// С между двумя нажатиями: «вперёд» — бег, «прыжок» — взлёт и посадка
const DOUBLE_TAP: f64 = 0.3;
const REPEAT: f64 = 0.25;

/// Разовое действие
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Deed {
    Hit,
    Place {
        repeat: bool,
    },
    Pick,
    /// Двойной прыжок
    FlyJump,
    Slot(usize),
    /// Всё остальное — по имени из `binds`
    Named(&'static str),
}

/// Действия, у которых разового нет: их читают каждый кадр
const HOLD_ONLY: [&str; 6] = ["back", "left", "right", "sneak", "sprint", "players"];

#[derive(Clone, Debug, Default)]
pub struct Input {
    /// Игра слушает: не открыто окно, чат или пауза
    pub enabled: bool,
    /// Множитель чувствительности из настроек
    pub sensitivity: f64,
    pub forward: f64,
    pub strafe: f64,
    pub jump: bool,
    pub sneak: bool,
    pub sprint: bool,
    /// Зажата атака: добыча блока под прицелом
    pub attack: bool,
    /// Зажато взаимодействие: пить, есть, ставить
    pub using: bool,
    /// Список игроков
    pub tab: bool,
    placing: bool,
    held: f64,
    look: [f64; 2],
    deeds: Vec<Deed>,
    now: f64,
    run_tap: Option<f64>,
    jump_tap: Option<f64>,
    double_run: bool,
}

impl Input {
    /// Нажали. `binds` уже знает об этом (см. [`Binds::down`])
    pub fn press(&mut self, press: &Press, binds: &Binds) {
        if !self.enabled {
            return;
        }
        for id in binds.matches(press, Place::Play) {
            if HOLD_ONLY.contains(&id) {
                continue;
            }
            let twice = |tap: &mut Option<f64>, now: f64| {
                let again = tap.is_some_and(|t| now - t < DOUBLE_TAP);
                *tap = if again { None } else { Some(now) };
                again
            };
            match id {
                "forward" => self.double_run |= twice(&mut self.run_tap, self.now),
                "jump" => {
                    if twice(&mut self.jump_tap, self.now) {
                        self.deeds.push(Deed::FlyJump);
                    }
                }
                "attack" => {
                    self.attack = true;
                    self.deeds.push(Deed::Hit);
                }
                "use" => {
                    (self.using, self.placing, self.held) = (true, true, 0.0);
                    self.deeds.push(Deed::Place { repeat: false });
                }
                "pick" => self.deeds.push(Deed::Pick),
                _ => match id.strip_prefix("slot").and_then(|n| n.parse::<usize>().ok()) {
                    Some(n) => self.deeds.push(Deed::Slot(n - 1)),
                    None => self.deeds.push(Deed::Named(id)),
                },
            }
        }
    }

    /// Мышь сдвинулась на столько точек
    pub fn turn(&mut self, dx: f64, dy: f64) {
        if self.enabled {
            self.look[0] += dx * MOUSE * self.sensitivity;
            self.look[1] += dy * MOUSE * self.sensitivity;
        }
    }

    /// Повороты взгляда с прошлого кадра, радианы
    pub fn take_look(&mut self) -> [f64; 2] {
        std::mem::take(&mut self.look)
    }

    pub fn take_deeds(&mut self) -> Vec<Deed> {
        std::mem::take(&mut self.deeds)
    }

    /// Пауза, окно, потеря фокуса: ничего не зажато
    pub fn release(&mut self) {
        *self = Self { enabled: self.enabled, sensitivity: self.sensitivity, now: self.now, ..Self::default() };
    }

    /// Раз в кадр: движение и повторы при удержании
    pub fn update(&mut self, dt: f64, binds: &Binds) {
        self.now += dt;
        if !self.enabled {
            (self.forward, self.strafe) = (0.0, 0.0);
            (self.jump, self.sneak, self.sprint) = (false, false, false);
            return;
        }
        let on = |id| binds.held(id);
        if !on("attack") {
            self.attack = false;
        }
        if !on("use") {
            (self.using, self.placing) = (false, false);
        }
        self.tab = on("players");
        if self.placing {
            self.held += dt;
            if self.held >= REPEAT {
                self.held -= REPEAT;
                self.deeds.push(Deed::Place { repeat: true });
            }
        }
        let axis = |plus, minus| f64::from(i8::from(on(plus)) - i8::from(on(minus)));
        (self.forward, self.strafe) = (axis("forward", "back"), axis("right", "left"));
        if !on("forward") {
            self.double_run = false;
        }
        // Бег — пока зажата его клавиша, в любую сторону; двойное «вперёд» — только вперёд
        let moving = self.forward != 0.0 || self.strafe != 0.0;
        self.sprint = (on("sprint") && moving) || (self.double_run && self.forward > 0.0);
        self.jump = on("jump");
        self.sneak = on("sneak");
        if self.sneak {
            self.double_run = false;
        }
    }

    /// Упёрся в стену: бег двойным нажатием кончается, а зажатой клавишей — продолжается
    pub fn cancel_sprint(&mut self) {
        self.double_run = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tap(input: &mut Input, binds: &mut Binds, code: &str) {
        let press = Press { code, ..Press::default() };
        binds.down(&press);
        input.press(&press, binds);
    }

    #[test]
    fn double_forward_runs_until_released() {
        let mut binds = Binds::default();
        let mut i = Input { enabled: true, sensitivity: 1.0, ..Input::default() };
        tap(&mut i, &mut binds, "KeyW");
        i.update(0.1, &binds);
        assert!(!i.sprint && i.forward == 1.0);
        binds.up(&Press { code: "KeyW", ..Press::default() });
        i.update(0.05, &binds);
        tap(&mut i, &mut binds, "KeyW");
        i.update(0.05, &binds);
        assert!(i.sprint);
        i.cancel_sprint();
        i.update(0.05, &binds);
        assert!(!i.sprint && i.forward == 1.0);
    }

    #[test]
    fn repeats_placing_while_held() {
        let mut binds = Binds::default();
        let mut i = Input { enabled: true, sensitivity: 1.0, ..Input::default() };
        tap(&mut i, &mut binds, "Mouse2");
        for _ in 0..6 {
            i.update(0.1, &binds);
        }
        let repeat = |repeat| Deed::Place { repeat };
        assert_eq!(i.take_deeds(), [repeat(false), repeat(true), repeat(true)]);
        i.enabled = false;
        i.release();
        assert!(!i.using);
        tap(&mut i, &mut binds, "Digit4");
        assert!(i.take_deeds().is_empty());
        i.enabled = true;
        tap(&mut i, &mut binds, "Digit4");
        assert_eq!(i.take_deeds(), [Deed::Slot(3)]);
    }
}
