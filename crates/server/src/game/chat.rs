//! Чат и команды.

use dreamland_core::config::DAY_LENGTH;
use dreamland_core::js;
use dreamland_core::math::{Point, cos, floor, hypot2, round, sin};
use dreamland_core::mobs::enemies::Difficulty;
use dreamland_core::mobs::sheep::faces::{self, Face};
use dreamland_core::mobs::sheep::{STATE_NAMES, Watcher};
use dreamland_core::protocol::from_server::FromServer;
use dreamland_core::protocol::{clean_nick, clean_text};
use dreamland_core::sky::clouds::{COVER_PRESETS, Sky, WIND_DIRS, WIND_MAX, wind_name};
use dreamland_core::world::biomes::{BIOMES, HILLS};
use dreamland_core::world::places::Place;
use dreamland_core::world::search::{BIOME_FAR, PLACE_FAR};

use super::session::MOVE_SLACK;
use super::{Game, login};

const HELP_MODE: &str = "Режим: /mode выживание | творчество";
const HELP_TIME: &str = "Время: /time день | ночь | полдень | полночь | 0–23";
const HELP_CLOUDS: &str = "Облака: /clouds ясно | мало | много | пасмурно | авто";
const HELP_LOCATE: &str = "Поиск: /locate родник | шахта | название биома — ближайший к вам.";

/// Вкл или выкл; None — непонятно
fn switch(word: &str) -> Option<bool> {
    if ["вкл", "включить", "on", "да"].contains(&word) {
        Some(true)
    } else {
        ["выкл", "выключить", "off", "нет"].contains(&word).then_some(false)
    }
}

/// 1 блок, 2 блока, 5 блоков
fn blocks(n: i64) -> &'static str {
    let (a, b) = (n % 100, n % 10);
    if (11..20).contains(&a) || !(1..=4).contains(&b) {
        "блоков"
    } else if b == 1 {
        "блок"
    } else {
        "блока"
    }
}

/// Биом по названию или его началу: «болото», «тайга», «красная»
fn find_biome(text: &str) -> Option<u8> {
    let plain = |s: &str| s.to_lowercase().replace('ё', "е");
    let q = plain(text);
    let find = |fits: &dyn Fn(&str) -> bool| BIOMES.iter().position(|b| fits(&plain(b.name))).map(|i| i as u8);
    find(&|n| n == q).or_else(|| find(&|n| n.starts_with(&q)).filter(|_| q.chars().count() >= 3))
}

fn hour_of(word: &str) -> Option<i32> {
    Some(match word.to_lowercase().as_str() {
        "day" | "день" | "утро" => 7,
        "noon" | "полдень" => 12,
        "night" => 20,
        "ночь" => 21,
        "вечер" => 19,
        "midnight" | "полночь" => 0,
        _ => word.parse().ok().filter(|h| word.len() <= 2 && word.bytes().all(|b| b.is_ascii_digit()) && *h <= 23)?,
    })
}

impl Game {
    /// Сообщение уже очищено и не пусто
    pub(super) fn chat(&mut self, id: i32, text: &str) {
        let real = self.real;
        let s = self.who_mut(id);
        if real - s.last_chat < 1000.0 {
            return self.say(id, "Не чаще одного сообщения в секунду.");
        }
        s.last_chat = real;
        let nick = s.nick.clone();
        if !self.command(id, text) {
            self.broadcast(None, FromServer::Chat { id: Some(id.into()), nick: Some(nick), text: text.to_owned() });
        }
    }

    /// true — это команда. С лишними словами она становится обычным сообщением
    fn command(&mut self, id: i32, text: &str) -> bool {
        let Some(line) = text.strip_prefix('/') else { return false };
        let (name, rest) =
            line.split_once(js::is_space).map_or((line, None), |(n, r)| (n, Some(r.trim_start_matches(js::is_space))));
        let all = rest.unwrap_or("");
        let words: Vec<&str> = all.split(js::is_space).filter(|w| !w.is_empty()).collect();
        // Сколько слов понимает команда: «/время ночь пожалуйста» — уже разговор
        let few = |n: usize| words.len() <= n && (rest.is_none() || !words.is_empty());
        let (first, second) = (words.first().copied(), words.get(1).copied());
        match name.to_lowercase().as_str() {
            "difficulty" if few(1) => {
                self.set_difficulty(id, first.and_then(|w| Difficulty::find(&w.to_lowercase())));
            }
            "weather" => self.set_weather(id, &all.to_lowercase()),
            "hunger" => self.set_hunger(id, &all.to_lowercase()),
            "kick" if !all.is_empty() => self.kick(id, &clean_nick(all)),
            "time" if few(1) => self.set_time(id, first),
            "fly" if few(usize::MAX) => self.set_fly(id, rest),
            "clouds" => self.set_clouds(id, all),
            "wind" => self.set_wind(id, &words, all),
            "mode" => self.set_mode(id, all),
            "pvp" => self.set_pvp(id, all),
            "thirst" => self.set_thirst(id, all),
            "locate" => self.locate(id, all.trim_matches(js::is_space)),
            "sheep" if few(1) => self.spawn_sheep(id, first),
            "cow" if few(1) => self.spawn_cows(id, first),
            "face" if few(2) => self.sheep_face(id, first, second),
            "sheepstate" if few(2) => self.sheep_state(id, first, second),
            _ => return false,
        }
        true
    }

    /// Только хозяин; иначе — сказать почему. true — можно
    fn host_only(&mut self, id: i32, why: &str) -> bool {
        let host = self.who(id).host;
        if !host {
            self.say(id, why);
        }
        host
    }

    fn nick_of(&self, id: i32) -> String {
        self.who(id).nick.clone()
    }

    pub(super) fn kick(&mut self, id: i32, nick: &str) {
        if !self.host_only(id, "Выгонять игроков может только хост.") {
            return;
        }
        let nick = nick.to_lowercase();
        match self.sessions.values().find(|s| s.joined && s.nick.to_lowercase() == nick).map(|s| s.id) {
            None => self.say(id, "Нет игрока с таким ником."),
            Some(other) if other == id => self.say(id, "Себя выгнать нельзя."),
            Some(other) => {
                self.announce(format!("{} выгнан хостом", self.nick_of(other)));
                self.reject(other, "kicked", "Хозяин исключил тебя из мира.");
            }
        }
    }

    fn set_mode(&mut self, id: i32, arg: &str) {
        if !self.host_only(id, "Менять режим может только хост.") {
            return;
        }
        let word = arg.trim_matches(js::is_space).to_lowercase();
        let creative = match word.as_str() {
            "выживание" | "survival" => false,
            "творчество" | "creative" | "творческий" => true,
            "" => {
                let now = if self.survival() { "выживание" } else { "творчество" };
                return self.say(id, format!("{HELP_MODE}. Сейчас: {now}."));
            }
            _ => return self.say(id, format!("Не понял «{}». {HELP_MODE}", clean_text(arg, 20))),
        };
        self.land.world.creative = Some(creative);
        self.dirty();
        self.broadcast(None, FromServer::Mode { creative });
        self.refresh_needs(); // жажда действует только в выживании
        if creative {
            for other in self.joined() {
                if login::fill_bar(&mut self.who_mut(other).inv) {
                    self.send_inv(other);
                }
            }
        }
        let what = if creative {
            "творчество (все блоки без счёта)"
        } else {
            "выживание (блоки добываются и тратятся)"
        };
        self.announce(format!("{}: режим — {what}", self.nick_of(id)));
    }

    fn set_time(&mut self, id: i32, arg: Option<&str>) {
        let Some(arg) = arg else { return self.say(id, HELP_TIME) };
        if !self.host_only(id, "Менять время может только хост.") {
            return;
        }
        let Some(hour) = hour_of(arg) else { return self.say(id, HELP_TIME) };
        // Доля 0 — 06:00, 0,25 — 12:00. Время идёт только вперёд: до этого часа следующих суток
        let time = (f64::from(hour - 6) / 24.0 % 1.0 + 1.0) % 1.0 * DAY_LENGTH;
        let w = &mut self.land.world;
        w.day += i64::from(time < w.time);
        w.time = time;
        self.dirty();
        self.send_time();
        self.announce(format!("{} установил время {hour:02}:00", self.nick_of(id)));
    }

    /// Разрешить или запретить полёт; без ника — себе
    fn set_fly(&mut self, id: i32, arg: Option<&str>) {
        if !self.host_only(id, "Разрешать полёт может только хост.") {
            return;
        }
        let nick = arg.map_or_else(|| self.nick_of(id), clean_nick);
        if nick.is_empty() {
            return self.say(id, "Полёт: /fly — себе, /fly Ник — другому игроку (ещё раз — запретить).");
        }
        let key = nick.to_lowercase();
        let allowed = !self.flyers.contains(&key);
        if allowed {
            self.flyers.push(key.clone());
        } else {
            self.flyers.retain(|n| *n != key);
        }
        let target = self.sessions.values_mut().find(|s| s.joined && s.nick.to_lowercase() == key).map(|s| {
            s.fly = allowed;
            (s.allow_h, s.allow_up) = (MOVE_SLACK, MOVE_SLACK);
            (s.id, s.nick.clone())
        });
        let word = if allowed { "разрешён" } else { "запрещён" };
        match target {
            Some((other, nick)) => {
                self.send(other, FromServer::Fly(allowed));
                self.say(id, format!("Полёт для {nick}: {word}."));
            }
            None => self.say(id, format!("Полёт для {nick}: {word} (игрок не в сети — подействует, когда зайдёт).")),
        }
    }

    // --- Небо ---

    fn sky_changed(&mut self, sky: Sky) {
        self.land.world.sky = sky;
        self.dirty();
        self.broadcast(None, FromServer::Sky(sky));
    }

    fn set_clouds(&mut self, id: i32, arg: &str) {
        if !self.host_only(id, "Менять облака может только хост.") {
            return;
        }
        let (sky, clock) = (self.land.world.sky, self.world_time());
        let word = arg.trim_matches(js::is_space).to_lowercase();
        if word.is_empty() {
            let mode = if sky.cover.fixed { "задано хостом" } else { "авто" };
            let now = round(self.weather.cover(&sky, clock) * 100.0);
            return self.say(id, format!("{HELP_CLOUDS}. Сейчас: {mode}, облачность {now}%."));
        }
        let auto = word == "авто" || word == "auto";
        let value = COVER_PRESETS.iter().find(|p| p.0 == word).map(|p| p.1);
        if !auto && value.is_none() {
            return self.say(id, format!("Не понял «{}». {HELP_CLOUDS}", clean_text(arg, 20)));
        }
        let sky = self.weather.set_cover(&sky, clock, value);
        self.sky_changed(sky);
        let what = if auto { "как пойдёт (авто)" } else { &word };
        self.announce(format!("{}: облака — {what}", self.nick_of(id)));
    }

    /// N — северный: дует с севера, облака плывут на юг
    fn set_wind(&mut self, id: i32, words: &[&str], arg: &str) {
        let help = format!("Ветер: /wind N | E | S | W | авто [скорость 0–{WIND_MAX}] (N — северный, дует с севера)");
        if !self.host_only(id, "Менять ветер может только хост.") {
            return;
        }
        let (sky, clock) = (self.land.world.sky, self.world_time());
        let Some(dir) = words.first().map(|w| w.to_uppercase()) else {
            let [vx, vz] = self.weather.wind(&sky, clock);
            let auto = if sky.wind.fixed { "" } else { " (авто)" };
            let now = format!("{}, {:.1} блока/с{auto}", wind_name(vx, vz), hypot2(vx, vz));
            return self.say(id, format!("{help}. Сейчас: {now}."));
        };
        if words.len() == 1 && (dir == "АВТО" || dir == "AUTO") {
            self.sky_changed(self.weather.set_wind(&sky, clock, None));
            return self.announce(format!("{}: ветер — как пойдёт (авто)", self.nick_of(id)));
        }
        let latin = [("С", "N"), ("В", "E"), ("Ю", "S"), ("З", "W")].iter().find(|r| r.0 == dir).map_or(&*dir, |r| r.1);
        let way = WIND_DIRS.iter().find(|w| w.0 == latin).map(|w| w.1);
        let speed = words.get(1).map_or(5.0, |w| js::parse(&w.replacen(',', ".", 1)));
        let Some([x, z]) = way.filter(|_| words.len() <= 2 && (0.0..=WIND_MAX).contains(&speed)) else {
            return self.say(id, format!("Не понял «{}». {help}", clean_text(arg, 30)));
        };
        self.sky_changed(self.weather.set_wind(&sky, clock, Some([x * speed, z * speed])));
        let what =
            if speed == 0.0 { "стих".into() } else { format!("{}, {} блока/с", wind_name(x, z), js::digits(speed)) };
        self.announce(format!("{}: ветер {what}", self.nick_of(id)));
    }

    // --- Правила мира ---

    fn set_pvp(&mut self, id: i32, arg: &str) {
        if !self.host_only(id, "Менять это может только хост.") {
            return;
        }
        let Some(on) = switch(&arg.trim_matches(js::is_space).to_lowercase()) else {
            let now = if self.land.world.pvp == Some(false) { "выключены" } else { "включены" };
            return self.say(id, format!("Бои: /pvp вкл | выкл. Сейчас: {now}."));
        };
        self.land.world.pvp = Some(on);
        self.dirty();
        let word = if on { "включены" } else { "выключены" };
        self.announce(format!("{}: бои между игроками {word}", self.nick_of(id)));
    }

    fn set_thirst(&mut self, id: i32, arg: &str) {
        if !self.host_only(id, "Менять это может только хост.") {
            return;
        }
        let Some(on) = switch(&arg.trim_matches(js::is_space).to_lowercase()) else {
            let now = if self.land.world.thirst == Some(false) { "выключена" } else { "включена" };
            let creative = if self.survival() { "" } else { " (в творчестве жажды нет)" };
            return self.say(id, format!("Жажда: /thirst вкл | выкл. Сейчас: {now}{creative}."));
        };
        self.land.world.thirst = Some(on);
        self.dirty();
        self.refresh_needs();
        self.announce(format!("{}: жажда {}", self.nick_of(id), if on { "включена" } else { "выключена" }));
    }

    /// Координаты ближайшего места: ищет генератор мира
    fn locate(&mut self, id: i32, what: &str) {
        if !self.host_only(id, "Искать может только хост.") {
            return;
        }
        let place = match what.to_lowercase().as_str() {
            "родник" | "родники" | "spring" => Some(Place::Spring),
            "шахта" | "шахту" | "шахты" | "mine" => Some(Place::Mine),
            _ => None,
        };
        let (gen_, at) = (&self.land.world.generator, self.who(id).at);
        let (x, z) = (floor(at.x), floor(at.z));
        let (title, none, found) = if let Some(kind) = place {
            let spring = matches!(kind, Place::Spring);
            let found = gen_.locate(kind, f64::from(x), f64::from(z), PLACE_FAR).map(|p| (p.x, p.y, p.z));
            let title =
                if spring { "Ближайший родник" } else { "Ближайшая заброшенная шахта" };
            let none = if spring {
                "Родник поблизости не найден."
            } else {
                "Заброшенная шахта поблизости не найдена."
            };
            (title.to_owned(), none.to_owned(), found)
        } else if let Some(biome) = find_biome(what) {
            let name = BIOMES[biome as usize].name;
            if biome > HILLS && gen_.features.land < 2 {
                return self.say(id, format!("Биом «{name}» есть только в новых мирах, а этот создан раньше."));
            }
            let found = gen_.locate_biome(biome, x, z, BIOME_FAR);
            (format!("Биом «{name}»"), format!("Биом «{name}» поблизости не найден."), found)
        } else {
            return self.say(id, HELP_LOCATE);
        };
        let Some((x, y, z)) = found else { return self.say(id, none) };
        let d = round(hypot2(f64::from(x) - at.x, f64::from(z) - at.z)) as i64;
        self.say(id, format!("{title}: x {x}, y {y}, z {z} — {d} {} от вас.", blocks(d)));
    }

    // --- Овцы ---

    fn spawn_sheep(&mut self, id: i32, arg: Option<&str>) {
        if !self.host_only(id, "Ставить овец может только хост.") {
            return;
        }
        let n = arg.map_or(3.0, js::parse);
        if n.fract() != 0.0 || !(1.0..=8.0).contains(&n) {
            return self.say(id, "Овцы: /sheep [сколько, 1–8] — стадо рядом с вами.");
        }
        let s = self.who(id);
        let (x, z) = (s.at.x - sin(s.yaw) * 4.0, s.at.z - cos(s.yaw) * 4.0);
        let made = self.flock.spawn_herd(&self.land.world, x, z, n as usize).len();
        self.say(
            id,
            if made > 0 {
                format!("Появилось овец: {made}.")
            } else {
                "Здесь овцам негде встать (нужна ровная земля) или в мире уже слишком много овец.".into()
            },
        );
    }

    fn spawn_cows(&mut self, id: i32, arg: Option<&str>) {
        if !self.host_only(id, "Ставить коров может только хост.") {
            return;
        }
        let n = arg.map_or(1.0, js::parse);
        if n.fract() != 0.0 || !(1.0..=8.0).contains(&n) {
            return self.say(id, "Коровы: /cow [сколько, 1–8] — рядом с вами.");
        }
        let s = self.who(id);
        let (x, z) = (s.at.x - sin(s.yaw) * 4.0, s.at.z - cos(s.yaw) * 4.0);
        let made = self.flock.spawn_herd(&self.land.world, x, z, n as usize);
        for &cow in &made {
            if let Some(a) = self.flock.get_mut(cow) {
                a.body.kind = 1;
            }
        }
        self.say(
            id,
            if made.is_empty() {
                "Здесь коровам негде встать (нужна ровная земля) или в мире уже слишком много животных.".into()
            } else {
                format!("Появилось коров: {}.", made.len())
            },
        );
    }

    fn near_sheep(&mut self, id: i32) -> Option<i32> {
        let at: Point = self.who(id).at;
        let found = self.flock.nearest(at, 16.0).map(crate::sheep::Animal::id);
        if found.is_none() {
            self.say(id, "Рядом нет овец (ближе 16 блоков).");
        }
        found
    }

    /// Лицо ближайшей овцы: его видят все
    fn sheep_face(&mut self, id: i32, name: Option<&str>, secs: Option<&str>) {
        let names = faces::NAMES.join(", ");
        if !self.host_only(id, "Менять лицо овцы может только хост.") {
            return;
        }
        let Some(name) = name else {
            let help = "Лицо овцы: /face имя [секунды] — ближайшей овце. Имена:";
            return self.say(id, format!("{help} {names}; /face авто — как обычно."));
        };
        let Some(sheep) = self.near_sheep(id) else { return };
        let (key, now) = (name.to_lowercase(), self.now());
        if key == "авто" || key == "auto" {
            self.flock.set_face(sheep, None, 0.0, now);
            return self.say(id, format!("Овца {sheep}: лицо снова по настроению."));
        }
        let secs = secs.map_or(15.0, js::parse);
        if !(1.0..=600.0).contains(&secs) {
            return self.say(id, "Секунды — от 1 до 600.");
        }
        let Some(face) = Face::find(&key) else {
            return self.say(id, format!("Нет лица «{name}». Имена: {names}."));
        };
        self.flock.set_face(sheep, Some(face), secs, now);
        self.say(id, format!("Овца {sheep}: лицо «{key}» на {} с.", js::digits(secs)));
    }

    /// Состояние овцы: по номеру или ближайшей
    fn sheep_state(&mut self, id: i32, a: Option<&str>, b: Option<&str>) {
        let names = STATE_NAMES.join(", ");
        if !self.host_only(id, "Менять состояние овцы может только хост.") {
            return;
        }
        let Some(name) = b.or(a).map(str::to_lowercase) else {
            return self.say(id, format!("Состояние овцы: /sheepstate [id] имя. Имена: {names}."));
        };
        let sheep = match (a, b) {
            (Some(n), Some(_)) => {
                match self.flock.list.iter().map(crate::sheep::Animal::id).find(|&i| js::parse(n) == f64::from(i)) {
                    None => return self.say(id, format!("Нет овцы {n}.")),
                    found => found,
                }
            }
            _ => self.near_sheep(id),
        };
        let Some(sheep) = sheep else { return };
        let s = self.who(id);
        let from = Watcher { id, x: s.at.x, y: s.at.y, z: s.at.z, ..Watcher::default() };
        if !self.flock.set_state(sheep, &name, Some(&from), &mut self.random) {
            return self.say(id, format!("Нет состояния «{name}». Имена: {names}."));
        }
        let who = if self.flock.get(sheep).is_some_and(|a| a.body.cow.is_some()) { "Корова" } else { "Овца" };
        self.say(id, format!("{who} {sheep}: состояние «{name}»."));
    }

    // --- Скин ---

    pub(super) fn set_skin(&mut self, id: i32, data: String) {
        let real = self.real;
        let s = self.who_mut(id);
        if s.skin.as_ref() == Some(&data) || real - s.last_skin < 2000.0 {
            return;
        }
        s.last_skin = real;
        s.skin = Some(data.clone());
        self.broadcast(Some(id), FromServer::Skin { id: i64::from(id), data });
    }
}
