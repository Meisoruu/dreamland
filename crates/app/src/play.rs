//! Игра без окна по записке: `dreamland --play записка.txt`. Проходит меню и мир теми же нажатиями, что и человек,
//! и снимает экран. Клавиатуру и мышь у человека не отбирает — так картинку сверяют с прежней игрой.
//!
//! Строка — одно действие: `size 1280 800 1` (точки и масштаб), `wait 2`, `ready` (мир на экране и собран),
//! `key KeyW`, `down KeyW`, `up KeyW`, `type текст`, `at x y`, `click x y`, `right x y`, `wheel -1`, `turn dx dy`,
//! `look yaw pitch`, `gaze` (на ближайшее животное), `chat /команда`, `world имя зерно творческий` (создать и войти), `radius 7`, `shot файл.png`,
//! `where` (где игрок), `slow 5` — кадры дольше 5 мс с прошлого такого вопроса,
//! `cow clip Walk 12` — приказ просмотрщику (`--cow`), остальные — в `Studio::order`; `cowmatch папка` — сверить корову
//! со снимками из Blender (golden/cow_shots.py),
//! `film сценка.json` — записать сценку кадр за кадром,
//! `scenes виды.json high лес,закат` — заданные виды (golden/find-scenes.mjs), как их снимает golden/snapshot.mjs.

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;
use std::time::{Duration, Instant};

use dreamland_art::models::read_png;
use dreamland_client::binds::Press;
use dreamland_client::graphics::Level;
use dreamland_client::session::{Cue, Session};
use dreamland_client::shell::{Ask, Shell};
use dreamland_client::wake::WakeUp;
use dreamland_client::world::most_chunks;
use dreamland_core::math::Point;
use dreamland_core::mobs::enemies::Difficulty;
use dreamland_core::protocol::from_server::FromServer;
use dreamland_render::gpu::{Api, Gpu};
use dreamland_render::{PICTURE, Renderer};
use dreamland_server::worlds;
use serde_json::{Value, json};

use crate::drawer::{Drawer, Scene, Still, times};

/// Дольше мир не ждём
const PATIENCE: f64 = 60.0;
const FRAME: Duration = Duration::from_millis(16);

pub struct Play {
    gpu: Gpu,
    renderer: Renderer,
    drawer: Drawer,
    shell: Shell,
    data: std::path::PathBuf,
    start: Instant,
    size: (u32, u32),
    scale: f32,
    held: Vec<String>,
    /// Сколько считались кадры: когда, правила и подготовка, мс
    spent: Vec<[f64; 3]>,
}

pub fn run(note: &str, folder: &Path, mut shell: Shell, data: &Path, api: Api, software: bool) -> Result<String, String> {
    shell.ui.at_once = true;
    let (gpu, _) = Gpu::new(api, None, None, software)?;
    let renderer = Renderer::new(&gpu, PICTURE, most_chunks(shell.memory.settings.radius))?;
    let mut p = Play {
        gpu,
        renderer,
        drawer: Drawer::new(),
        shell,
        data: data.to_owned(),
        start: Instant::now(),
        size: (1280, 800),
        scale: 1.0,
        held: Vec::new(),
        spent: Vec::new(),
    };
    let mut out = String::new();
    for (n, line) in note.lines().enumerate().filter(|(_, l)| !l.trim().is_empty() && !l.starts_with('#')) {
        if let Some(text) = p.step(line.trim(), folder).map_err(|e| format!("строка {}: {e}", n + 1))? {
            out += &format!("{text}\n");
        }
    }
    if p.shell.last_picture() {
        let mut scene = p.drawer.prepare(&p.gpu, &mut p.renderer, &mut p.shell, p.size, 0.0);
        p.drawer.remember(&p.gpu, &mut p.renderer, &mut p.shell, &mut scene, p.size);
    }
    let errors = p.gpu.errors();
    p.shell.close();
    if errors.is_empty() { Ok(out) } else { Err(format!("ошибки видеокарты: {}", errors.join("; "))) }
}

impl Play {
    fn frame(&mut self) {
        let was = Instant::now();
        let now = self.start.elapsed().as_secs_f64();
        let dt = (now - self.shell.now).clamp(0.0, 0.1);
        let asks = self.shell.frame(now, self.size, self.scale);
        let ruled = was.elapsed().as_secs_f64() * 1e3;
        for ask in asks {
            match ask {
                Ask::CopyLog(_) => self.shell.menu.copied(true, now),
                ask => log::info!("окну сказали бы: {ask:?}"),
            }
        }
        if let Some(s) = &mut self.shell.session {
            s.cues.clear();
        }
        let mut scene = self.drawer.prepare(&self.gpu, &mut self.renderer, &mut self.shell, self.size, dt);
        if self.shell.wants_picture() {
            self.drawer.remember(&self.gpu, &mut self.renderer, &mut self.shell, &mut scene, self.size);
        }
        self.spent.push([now, ruled, was.elapsed().as_secs_f64() * 1e3 - ruled]);
        self.gpu.queue.submit([]);
        self.shell.shown(dt * 1e3, was.elapsed().as_secs_f64() * 1e3, (0, 0)); // проверка FPS считает кадры
        let _ = self.gpu.device.poll(dreamland_render::wgpu::PollType::Poll);
        std::thread::sleep(FRAME.saturating_sub(was.elapsed()));
    }

    fn until(&mut self, mut done: impl FnMut(&Shell) -> bool, what: &str) -> Result<(), String> {
        let from = self.start.elapsed().as_secs_f64();
        while !done(&self.shell) {
            if self.start.elapsed().as_secs_f64() - from > PATIENCE {
                return Err(format!("не дождались: {what}; на экране «{}»", self.shell.menu.status.text));
            }
            self.frame();
        }
        Ok(())
    }

    fn press(&mut self, code: &str, down: bool) {
        self.held.retain(|c| c != code);
        if down {
            self.held.push(code.to_owned());
        }
        let on = |name: &str| self.held.iter().any(|c| c.starts_with(name));
        let press = Press { code, ctrl: on("Control"), alt: on("Alt"), shift: on("Shift") };
        match code.strip_prefix("Mouse").and_then(|n| n.parse().ok()) {
            Some(n) => self.shell.button(n, down, press),
            None if down => self.shell.press(press, false),
            None => self.shell.release(press),
        }
    }

    fn tap(&mut self, code: &str) {
        self.press(code, true);
        self.frame();
        self.press(code, false);
        self.frame();
    }

    /// Где на экране надпись
    fn find(&mut self, text: &str) -> Result<[f32; 4], String> {
        self.shell.ui.said = Some(Vec::new());
        self.frame();
        let said = self.shell.ui.said.take().unwrap_or_default();
        let found = said.iter().rfind(|s| s.0 == text).or_else(|| said.iter().rfind(|s| s.0.contains(text)));
        found.map(|s| s.1).ok_or_else(|| format!("нет надписи «{text}»"))
    }

    fn step(&mut self, line: &str, folder: &Path) -> Result<Option<String>, String> {
        let (what, rest) = line.split_once(' ').unwrap_or((line, ""));
        let rest = rest.trim();
        let numbers: Vec<f64> = rest.split_whitespace().filter_map(|v| v.parse().ok()).collect();
        let bad = || format!("не понимаю «{line}»");
        match (what, &numbers[..]) {
            ("size", &[w, h, k]) => (self.size, self.scale) = ((w as u32, h as u32), k as f32),
            ("wait", &[t]) => {
                let until = self.start.elapsed().as_secs_f64() + t;
                while self.start.elapsed().as_secs_f64() < until {
                    self.frame();
                }
            }
            ("ready", _) => {
                self.until(|s| s.playing() && s.session.as_ref().is_some_and(|s| s.world.settled()), "мир")?;
                self.frame();
            }
            ("menu", _) => self.until(|s| s.open && s.session.is_none(), "меню")?,
            ("key", _) => self.tap(rest),
            ("down" | "up", _) => self.press(rest, what == "down"),
            ("type", _) => self.shell.text(rest),
            ("at" | "click" | "right", &[x, y]) => {
                self.shell.moved(x as f32, y as f32);
                self.frame();
                if what != "at" {
                    self.tap(if what == "click" { "Mouse0" } else { "Mouse2" });
                }
            }
            ("press", _) => {
                // Нажать на надпись, где бы она ни стояла
                let k = self.scale;
                let [mut x, mut y, mut w, mut h] = self.find(rest)?;
                if (y + h) * k > self.size.1 as f32 - 40.0 {
                    // Ниже края — докрутить
                    self.shell.moved(self.size.0 as f32 / 2.0, self.size.1 as f32 / 2.0);
                    self.shell.wheel(-50.0, |code| Press { code, ctrl: false, alt: false, shift: false });
                    self.frame();
                    [x, y, w, h] = self.find(rest)?;
                }
                self.shell.moved((x + w / 2.0) * k, (y + h / 2.0) * k);
                self.frame();
                self.tap("Mouse0");
            }
            ("wheel", &[n]) => {
                self.shell.wheel(n as f32, |code| Press { code, ctrl: false, alt: false, shift: false });
                self.frame();
            }
            ("turn", &[x, y]) => self.shell.turned(x, y),
            ("look", &[yaw, pitch]) => {
                let s = self.shell.session.as_mut().ok_or("нет мира")?;
                (s.player.yaw, s.player.pitch) = (yaw, pitch);
            }
            ("gaze", _) => {
                let s = self.shell.session.as_mut().ok_or("нет мира")?;
                let near = s.herd.nearest(s.player.pos, f64::INFINITY).and_then(|id| s.herd.list.get(&id));
                let (at, eye) = (near.ok_or("рядом никого")?.at, s.camera.at);
                let [x, y, z] = [at.x - eye.x, at.y + 0.7 - eye.y, at.z - eye.z];
                (s.player.yaw, s.player.pitch) = ((-x).atan2(-z), y.atan2(x.hypot(z)));
                self.frame();
            }
            // Взгляд на человека вдалеке; число — на сколько градусов мимо
            ("figure", &[aside]) => {
                let s = self.shell.session.as_mut().ok_or("нет мира")?;
                let (at, eye) = (s.stranger.stand.ok_or("его нет")?.at, s.camera.at);
                let [x, y, z] = [at.x - eye.x, at.y + 1.0 - eye.y, at.z - eye.z];
                (s.player.yaw, s.player.pitch) = ((-x).atan2(-z) + aside.to_radians(), y.atan2(x.hypot(z)));
                self.frame();
            }
            // Убрать его, не сходя с места: снимок для сравнения
            ("nobody", _) => {
                self.shell.session.as_mut().ok_or("нет мира")?.stranger.stand = None;
                self.frame();
            }
            ("chat", _) => {
                let s = self.shell.session.as_mut().ok_or("нет мира")?;
                s.command(rest);
            }
            ("radius", &[n]) => self.shell.memory.settings.radius = n as i32,
            ("map", _) => {
                let known = ["off", "north", "rotate"].into_iter().find(|m| *m == rest);
                self.shell.memory.settings.minimap = known.ok_or_else(bad)?;
            }
            ("world", _) => {
                let w: Vec<&str> = rest.split_whitespace().collect();
                let &[name, seed, mode] = &w[..] else { return Err(bad()) };
                let root = self.data.join("worlds");
                let made =
                    worlds::create(&root, name, mode == "творческий", Difficulty::Peaceful, seed).map_err(|e| e.to_string())?;
                self.shell.play(&made.id, name, false);
            }
            ("shot", _) => return self.shot(&folder.join(rest)).map(Some),
            ("where", _) => {
                let p = &self.shell.session.as_ref().ok_or("нет мира")?.player;
                return Ok(Some(format!("{:.2} {:.2} {:.2} поворот {:.2}", p.pos.x, p.pos.y, p.pos.z, p.yaw)));
            }
            ("scenes", _) => return self.scenes(folder, rest).map(Some),
            ("film", _) => return self.film(folder, rest).map(Some),
            ("wake", _) => {
                let s = self.shell.session.as_mut().ok_or("нет мира")?;
                s.wake = Some(WakeUp { t: 0.0, hp: 20 });
                s.cues.push(Cue::Ring(dreamland_client::wake::TIME));
            }
            ("slow", &[limit]) => {
                self.shell.ui.at_once = false; // мерим, как в настоящей игре: значки — в стороне
                let spent = std::mem::take(&mut self.spent);
                let long = spent.iter().filter(|s| s[1] + s[2] > limit);
                let list: Vec<_> = long.map(|[at, rules, rest]| format!("{at:.2} с: {rules:.1} + {rest:.1}")).collect();
                return Ok(Some(format!("кадров {}, дольше {limit} мс — {}: {}", spent.len(), list.len(), list.join(", "))));
            }
            ("cow", _) => {
                let st = self.shell.studio.as_mut().ok_or("нужен просмотрщик: --cow")?;
                st.order(rest)?;
                self.frame();
            }
            ("cowmatch", _) => return self.cow_match(folder, rest).map(Some),
            ("say", _) => return Ok(Some(rest.to_owned())),
            ("old", _) => {} // только для прежней игры
            _ => return Err(bad()),
        }
        Ok(None)
    }

    /// Заданные виды: мир стоит, грузим и рисуем его сами
    fn scenes(&mut self, folder: &Path, rest: &str) -> Result<String, String> {
        let mut words = rest.split_whitespace();
        let (file, level) = (words.next().ok_or("какие виды?")?, words.next().unwrap_or("high"));
        let only: Option<Vec<&str>> = words.next().map(|w| w.split(',').collect());
        let set = std::fs::read_to_string(folder.join(file)).map_err(|e| format!("{file}: {e}"))?;
        let set: Value = serde_json::from_str(&set).map_err(|e| format!("{file}: {e}"))?;
        let level = match level {
            "low" => Level::Low,
            "medium" => Level::Medium,
            _ => Level::High,
        };
        let f = |v: &Value| v.as_f64().unwrap_or_default();
        self.size = (f(&set["size"][0]) as u32, f(&set["size"][1]) as u32);
        self.shell.session.as_mut().ok_or("нет мира")?.world.go_offline();
        let mut out = String::new();
        for v in set["scenes"].as_array().ok_or("нет видов")? {
            let name = v["name"].as_str().unwrap_or("вид");
            if only.as_ref().is_some_and(|o| !o.contains(&name)) {
                continue;
            }
            let still = Still {
                at: [0, 1, 2].map(|i| f(&v["at"][i])),
                yaw: f(&v["yaw"]),
                pitch: f(&v["pitch"]),
                phase: f(&v["phase"]),
                cover: f(&set["cover"]),
                wind: [f(&set["wind"][0]), f(&set["wind"][1])],
                time: f(&set["time"]),
                sway: f(&set["sway"]),
                fov: f(&set["fov"]),
                under: v["under"] == true,
                lava: v["lava"] == true,
                level,
            };
            let s = self.shell.session.as_mut().ok_or("нет мира")?;
            s.day = f(&set["day"]) as i64;
            let until = Instant::now() + Duration::from_secs_f64(PATIENCE);
            let mut blocks = v["blocks"].as_array();
            loop {
                s.world.update(still.at[0], still.at[2], true);
                if s.world.settled() {
                    let Some(list) = blocks.take() else { break };
                    for b in list {
                        let [x, y, z, id] = [0, 1, 2, 3].map(|i| f(&b[i]) as i32);
                        s.world.set(x, y, z, id as u16, false);
                    }
                }
                if Instant::now() > until {
                    return Err(format!("{name}: мир не собрался"));
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            let scene = self.drawer.still(&self.gpu, &mut self.renderer, &mut self.shell, &still);
            // Тени и отражение обновляются по очереди
            for _ in 0..3 {
                self.paint(&scene)?;
            }
            out += &self.save(&scene, &folder.join(format!("{}.png", name.replace(' ', "-"))))?;
            out.push('\n');
        }
        Ok(out.trim_end().to_owned())
    }

    /// Сценка кадр за кадром: часы идут ровно, вместо сервера — сообщения из файла (golden/port/films.mjs).
    /// Прежняя игра снимает её так же, поэтому записи можно поставить рядом
    fn film(&mut self, folder: &Path, file: &str) -> Result<String, String> {
        let set = std::fs::read_to_string(folder.join(file)).map_err(|e| format!("{file}: {e}"))?;
        let set: Value = serde_json::from_str(&set).map_err(|e| format!("{file}: {e}"))?;
        let f = |v: &Value| v.as_f64().unwrap_or_default();
        let s = self.shell.session.as_mut().ok_or("нет мира")?;
        s.stage_play();
        let place = |s: &mut Session| {
            s.player.pos = Point::new(f(&set["at"][0]), f(&set["at"][1]), f(&set["at"][2]));
            s.player.vel = Point::default();
            (s.player.fly_allowed, s.player.fly) = (set["fly"] != false, set["fly"] != false);
            (s.player.yaw, s.player.pitch) = (f(&set["yaw"]), f(&set["pitch"]));
        };
        place(s);
        for b in set["blocks"].as_array().into_iter().flatten() {
            let [x0, y0, z0, x1, y1, z1, id] = [0, 1, 2, 3, 4, 5, 6].map(|i| f(&b[i]) as i32);
            for x in x0..=x1 {
                for y in y0..=y1 {
                    for z in z0..=z1 {
                        s.world.set(x, y, z, id as u16, false);
                    }
                }
            }
        }
        let until = Instant::now() + Duration::from_secs(20);
        while Instant::now() < until {
            let s = self.shell.session.as_mut().ok_or("нет мира")?;
            s.world.update(f(&set["at"][0]), f(&set["at"][2]), true);
            if s.world.settled() && Instant::now() + Duration::from_secs(19) > until {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        let s = self.shell.session.as_mut().ok_or("нет мира")?;
        place(s);
        (s.day, s.time) = (f(&set["day"]) as i64, f(&set["time"]));
        let (dt, count) = (1.0 / f(&set["fps"]), (f(&set["fps"]) * f(&set["seconds"])) as usize);
        let (mut now, mut events) = (self.shell.now, set["events"].as_array().into_iter().flatten().peekable());
        let mut heard = Vec::new();
        for k in 0..count {
            while let Some(e) = events.next_if(|e| f(&e[0]) <= k as f64 * dt) {
                match e[1].as_str() {
                    // Нажатие без своих кадров: часы сценки не должны сбиться
                    Some(line) => match line.trim_start_matches("real ").strip_prefix("key ") {
                        Some(key) => {
                            self.press(key, true);
                            self.press(key, false);
                        }
                        None => {
                            self.step(line.trim_start_matches("real "), folder)?;
                        }
                    },
                    None => self.shell.tell(FromServer::parse(&e[1]).ok_or_else(|| format!("не понимаю сообщение {}", e[1]))?),
                }
            }
            now += dt;
            let was = Instant::now();
            self.shell.frame(now, self.size, self.scale);
            let ruled = was.elapsed().as_secs_f64() * 1e3;
            if let Some(s) = &mut self.shell.session {
                for cue in s.cues.drain(..) {
                    let (name, gain, side) = match cue {
                        Cue::Sound(name, gain, side) | Cue::World(name, gain, side) | Cue::Beast(name, gain, side, _) => {
                            (name, gain, side)
                        }
                        Cue::Spin(t) => ("меч крутится", t, 0.0),
                        Cue::Ring(t) => ("звон", t, 0.0),
                        Cue::Music(name) => (name, 1.0, 0.0),
                        Cue::StopSpin | Cue::StopRing | Cue::Hush(_) => continue,
                    };
                    heard.push(json!([k, name, gain, side]));
                }
            }
            if set["silent"] == true {
                continue; // сценка только для слуха
            }
            let scene = self.drawer.prepare(&self.gpu, &mut self.renderer, &mut self.shell, self.size, dt);
            self.spent.push([now, ruled, was.elapsed().as_secs_f64() * 1e3 - ruled]);
            if set["page"] != true {
                self.shell.ui.paper.clear();
            }
            if set["hand"] == false {
                self.drawer.hide_hand();
            }
            if set["quiet"] == true {
                self.paint(&scene)?; // сценка для замера: снимки не нужны
                continue;
            }
            self.save(&scene, &folder.join(format!("{}-{k:03}.png", file.trim_end_matches(".json"))))?;
        }
        self.start = Instant::now().checked_sub(Duration::from_secs_f64(now)).unwrap_or(self.start);
        // Что слышно: кадр, звук, громкость, сторона
        let list = folder.join(format!("{}-слух.json", file.trim_end_matches(".json")));
        std::fs::write(&list, Value::Array(heard).to_string()).map_err(|e| e.to_string())?;
        // Первые кадры готовят картинки и память — они не в счёт
        let spent: Vec<_> = self.spent.iter().rev().take(count - (count / 4).min(count.saturating_sub(1))).collect();
        let mean = |k: usize| spent.iter().map(|s| s[k]).sum::<f64>() / spent.len().max(1) as f64;
        let [rules, rest] = [mean(1), mean(2)];
        Ok(format!("{file}: кадров {count}, правила {rules:.2} мс, подготовка {rest:.2} мс, {}", times(&self.renderer)))
    }

    /// Корова игры против снимков из Blender (`golden/cow_shots.py`): тот же клип, кадр и камера, чистые цвета картинки.
    /// Точка сходится, если её цвет есть у снимка в этой точке или в соседней: край грани у двух рисовальщиков
    /// округляется по-своему. Ошибка — если таких точек нет хотя бы у одного кадра больше, чем `ALIEN`
    fn cow_match(&mut self, folder: &Path, rest: &str) -> Result<String, String> {
        /// Допустимо чужих точек на кадр: углы тоньше точки
        const ALIEN: usize = 12;
        let folder = folder.join(rest);
        let list = std::fs::read_dir(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        let mut names: Vec<String> =
            list.flatten().filter_map(|f| f.file_name().to_str()?.strip_suffix(".png").map(str::to_owned)).collect();
        names.sort();
        let mut clips: Vec<(String, [usize; 4], String)> = Vec::new();
        for name in &names {
            let bytes = std::fs::read(folder.join(format!("{name}.png"))).map_err(|e| format!("{name}: {e}"))?;
            let want = read_png(&bytes).ok_or_else(|| format!("{name}: не картинка"))?;
            let (clip, frame) = name.rsplit_once('-').ok_or_else(|| format!("{name}: нет номера кадра"))?;
            let st = self.shell.studio.as_mut().ok_or("нужен просмотрщик: --cow")?;
            st.order("bare")?;
            st.order("flat")?;
            if clip == "side" {
                st.order("clip Idle 1")?;
                st.order(&format!("side {frame}"))?;
            } else {
                st.order(&format!("clip {clip} {frame}"))?;
                st.order("side портрет")?;
            }
            (self.size, self.scale) = ((want.width, want.height), 1.0);
            let now = self.shell.now;
            self.shell.frame(now, self.size, 1.0);
            let scene = self.drawer.prepare(&self.gpu, &mut self.renderer, &mut self.shell, self.size, 0.0);
            let mine = self.paint(&scene)?;
            let (mine, w, h) = (mine.as_chunks::<4>().0, want.width as usize, want.height as usize);
            let paper = mine[0]; // угол кадра — всегда фон
            let theirs: Vec<[u8; 4]> =
                want.pixels.as_chunks::<4>().0.iter().map(|&p| if p[3] > 127 { p } else { paper }).collect();
            let same = |a: [u8; 4], b: [u8; 4]| (0..3).all(|k| a[k].abs_diff(b[k]) <= 3);
            let (mut other, mut alien, mut body) = (0, 0, 0);
            for (i, &p) in mine.iter().enumerate() {
                body += usize::from(theirs[i] != paper);
                if same(p, theirs[i]) {
                    continue;
                }
                other += 1;
                let (x, y) = (i % w, i / w);
                let near = |list: &[[u8; 4]], p| {
                    let rows = y.saturating_sub(1)..(y + 2).min(h);
                    rows.flat_map(|y| (x.saturating_sub(1)..(x + 2).min(w)).map(move |x| y * w + x)).any(|k| same(p, list[k]))
                };
                alien += usize::from(!near(&theirs, p) || !near(mine, theirs[i]));
            }
            if clips.last().is_none_or(|c| c.0 != clip) {
                clips.push((clip.to_owned(), [0; 4], String::new()));
            }
            let (_, sum, worst) = clips.last_mut().ok_or("пусто")?;
            (sum[0], sum[1], sum[2]) = (sum[0] + 1, sum[1] + body, sum[2] + other);
            if alien >= sum[3] && alien > 0 {
                (sum[3], *worst) = (alien, frame.to_owned());
            }
        }
        let mut out = String::from("клип: кадров, точка в точку, чужих точек в худшем кадре\n");
        for (name, [frames, body, other, alien], worst) in &clips {
            let exact = 100.0 - 100.0 * *other as f64 / (*body).max(1) as f64;
            out += &format!("{name}: {frames}, {exact:.2}%, {alien}");
            out += &if worst.is_empty() { "\n".into() } else { format!(" (кадр {worst})\n") };
        }
        let worst = clips.iter().map(|c| c.1[3]).max().unwrap_or(0);
        out += &format!("всего кадров {}, хуже всего {worst} точек при допуске {ALIEN}", names.len());
        if worst > ALIEN || names.is_empty() { Err(out) } else { Ok(out) }
    }

    fn paint(&mut self, scene: &Scene) -> Result<Vec<u8>, String> {
        let Self { gpu, renderer, drawer, shell, size, .. } = self;
        drawer.draw(gpu, renderer, shell, scene, *size, |r, frame| r.picture(gpu, *size, frame))
    }

    fn shot(&mut self, path: &Path) -> Result<String, String> {
        let now = self.start.elapsed().as_secs_f64();
        let dt = (now - self.shell.now).clamp(0.0, 0.1);
        self.shell.frame(now, self.size, self.scale);
        let scene = self.drawer.prepare(&self.gpu, &mut self.renderer, &mut self.shell, self.size, dt);
        self.save(&scene, path)
    }

    fn save(&mut self, scene: &Scene, path: &Path) -> Result<String, String> {
        let pixels = self.paint(scene)?;
        let Self { renderer, drawer, size, .. } = self;
        let stats = renderer.last_stats();
        let file = File::create(path).map_err(|e| format!("не записать {}: {e}", path.display()))?;
        let mut png = png::Encoder::new(BufWriter::new(file), size.0, size.1);
        png.set_color(png::ColorType::Rgba);
        png.write_header().and_then(|mut w| w.write_image_data(&pixels)).map_err(|e| e.to_string())?;
        let at = scene.view.eye;
        Ok(format!(
            "{}: глаза {:.1} {:.1} {:.1}, вызовов {}, треугольников {}, чанков {}, {}",
            path.file_name().unwrap_or_default().to_string_lossy(),
            at.x,
            at.y,
            at.z,
            stats.calls,
            stats.triangles,
            drawer.chunks(),
            times(renderer)
        ))
    }
}
