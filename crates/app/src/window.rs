//! Окно игры: события Windows — в игру, кадры — на экран.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use dreamland_client::bench::Stage;
use dreamland_client::binds::Press;
use dreamland_client::shell::{Ask, Shell};
use dreamland_client::ui::Cursor;
use dreamland_client::world::most_chunks;
use dreamland_render::gpu::{Api, Gpu, Kind};
use dreamland_render::{Renderer, wgpu};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{DeviceEvent, DeviceId, ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
#[cfg(windows)]
use winit::platform::windows::{IconExtWindows, WindowAttributesExtWindows};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{CursorGrabMode, CursorIcon, Fullscreen, Icon, Window, WindowId};

use crate::drawer::{Drawer, numbers, plain, times};
use crate::ears::Ears;
use crate::marker::Marker;
use crate::{journal, system};

/// Дольше видеокарта к игре не подключается — значит, зависла
const SILENCE: Duration = Duration::from_secs(30);
/// Поток просыпается с опозданием, последние мгновения досиживаем в цикле
const DOZE: Duration = Duration::from_micros(500);
/// Потерь видеокарты за минуту, после которых пробовать дальше незачем
const LOSSES: usize = 3;
/// Меню без мира чаще рисовать незачем
const MENU_FPS: u32 = 60;
/// Windows не просит рисовать дольше этого (экран погас, окно закрыто) — мир идёт сам
const SLEEP: Duration = Duration::from_millis(50);
/// Дольше этого кадр не считается: окно двигали или компьютер спал
const LONGEST: f64 = 0.1;
/// Кадр длиннее стольких мс — рывок: на что он ушёл, пишем в журнал
const SLOW: f64 = 25.0;

/// Ключ второй половины проверки FPS и файл, где её ждёт отчёт первой
pub const SECOND: &str = "--second-half";
const FIRST_HALF: &str = "check.txt";
/// Папка с готовыми шейдерами в папке данных
const PIPELINES: &str = "shaders";

pub struct Options {
    #[cfg_attr(not(windows), expect(dead_code, reason = "класс окна есть только в Windows"))]
    pub class: String,
    pub api: Api,
    /// Записать этот интерфейс в настройки, когда он покажет первый кадр
    pub keep: bool,
    pub data: PathBuf,
    /// Проверка FPS без рук
    pub check: bool,
    /// Проверка FPS через другой интерфейс, начатая прошлым запуском
    pub second: bool,
    pub full: bool,
    pub size: Option<(u32, u32)>,
    /// Нарочно терять видеокарту каждые столько секунд — для проверки восстановления
    pub lose: Option<f64>,
    /// Закрыться через столько секунд
    pub quit: Option<f64>,
    /// Упасть через столько секунд
    pub fall: Option<f64>,
    /// Интерфейс не назван явно: не подключился один — берём другой
    pub free: bool,
    /// Рисовать процессором: только для проверок там, где видеокарты нет
    pub software: bool,
}

/// Всё, что пропадает вместе с видеокартой
struct Screen {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    renderer: Renderer,
    gpu: Gpu,
}

impl Screen {
    fn new(window: &Arc<Window>, o: &Options, card: Option<(u32, u32)>, radius: i32) -> Result<Self, String> {
        let (mut gpu, surface) = Gpu::new(o.api, Some(window.clone().into()), card, o.software)?;
        let pipelines = &o.data.join(PIPELINES);
        gpu.load_cache(pipelines);
        let surface = surface.ok_or("нет окна")?;
        let size = window.inner_size();
        let able = surface.get_capabilities(&gpu.adapter);
        let format = plain(&able.formats).ok_or("экран не принимает обычные цвета")?;
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: size.width.max(1),
            height: size.height.max(1),
            // Кадры не привязаны к монитору, скорость задаёт предел FPS из настроек
            present_mode: wgpu::PresentMode::AutoNoVsync,
            desired_maximum_frame_latency: 1,
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            view_formats: Vec::new(),
        };
        gpu.checked(|| surface.configure(&gpu.device, &config))?;
        let renderer = Renderer::new(&gpu, format, most_chunks(radius))?;
        if let Err(e) = gpu.save_cache(pipelines) {
            log::warn!("Готовые шейдеры не записались: {e}");
        }
        Ok(Self { surface, config, renderer, gpu })
    }

    fn configure(&self) {
        self.surface.configure(&self.gpu.device, &self.config);
    }
}

/// Счётчики за последнюю секунду
#[derive(Default)]
struct Rate {
    since: f64,
    frames: u32,
    work: f64,
    work_max: f64,
    gap: f64,
}

/// На что ушёл кадр, мс
#[derive(Clone, Copy, Default)]
struct Spent {
    rules: f64,
    prepare: f64,
    /// Ожидание экрана — не работа игры
    wait: f64,
    draw: f64,
    /// Из рисования: данные, команды, отправка
    parts: [f64; 3],
    show: f64,
}

impl Spent {
    fn work(&self) -> f64 {
        self.rules + self.prepare + self.draw + self.show
    }
}

impl std::fmt::Display for Spent {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let (Self { rules, prepare, wait, draw, show, .. }, [data, commands, send]) = (self, self.parts);
        write!(f, "правила {rules:.1}, подготовка {prepare:.1}, ожидание экрана {wait:.1}, ")?;
        write!(f, "рисование {draw:.1} (данные {data:.1}, команды {commands:.1}, отправка {send:.1}), показ {show:.1}")
    }
}

struct Game {
    o: Options,
    marker: Marker,
    window: Option<Arc<Window>>,
    screen: Option<Screen>,
    drawer: Drawer,
    shell: Shell,
    ears: Ears,
    losses: Vec<Instant>,
    start: Instant,
    last: Option<Instant>,
    /// Когда показывать следующий кадр
    due: Instant,
    lose_at: f64,
    /// Зажатые Ctrl, Alt, Shift — по физическим клавишам, левая и правая
    mods: [bool; 6],
    focused: bool,
    grabbed: bool,
    /// Захваченный указатель всё равно ходит по окну (X11): вернуть его на место
    loose: bool,
    cursor: Cursor,
    /// Где был курсор, пока его не спрятали
    at: Option<(f32, f32)>,
    rate: Rate,
    /// Самый долгий кадр проверки FPS
    worst: Spent,
    /// Обычный кадр, мс, и когда в журнал писали о долгом
    usual: f64,
    told: f64,
    /// Когда смотрели память карты и сколько её было занято
    memory: (f64, u64),
    /// Экран не берёт кадры
    dark: bool,
    shown: bool,
    end: Option<Result<(), String>>,
}

pub fn run(o: Options, marker: Marker, shell: Shell) -> Result<(), String> {
    system::draw_first();
    let mut game = Game {
        o,
        marker,
        window: None,
        screen: None,
        drawer: Drawer::new(),
        ears: Ears::new(&shell),
        shell,
        losses: Vec::new(),
        start: Instant::now(),
        last: None,
        due: Instant::now(),
        lose_at: 0.0,
        mods: [false; 6],
        focused: true,
        grabbed: false,
        loose: false,
        cursor: Cursor::Arrow,
        at: None,
        rate: Rate::default(),
        worst: Spent::default(),
        usual: 0.0,
        told: 0.0,
        memory: (0.0, 0),
        dark: false,
        shown: false,
        end: None,
    };
    let done = EventLoop::new().and_then(|events| {
        events.set_control_flow(ControlFlow::Poll);
        events.run_app(&mut game)
    });
    match done {
        Err(e) => Err(format!("окно не открылось: {e}")),
        Ok(()) => game.end.unwrap_or(Ok(())),
    }
}

impl Game {
    fn finish(&mut self, events: &ActiveEventLoop, end: Result<(), String>) {
        if self.end.is_some() {
            return;
        }
        if end.is_ok() {
            self.marker.clear();
        }
        if let Some(w) = &self.window {
            w.set_visible(false); // мир дописывается уже без окна
        }
        if end.is_ok()
            && self.shell.last_picture()
            && let Some(Screen { gpu, renderer, config, .. }) = &mut self.screen
        {
            let size = (config.width, config.height);
            let mut scene = self.drawer.prepare(gpu, renderer, &mut self.shell, size, 0.0);
            self.drawer.remember(gpu, renderer, &mut self.shell, &mut scene, size);
        }
        self.shell.close();
        log::info!("Выход");
        self.end = Some(end);
        events.exit();
    }

    fn grab(&mut self, on: bool) {
        let Some(window) = &self.window else { return };
        if on == self.grabbed {
            return;
        }
        if on {
            let locked = window.set_cursor_grab(CursorGrabMode::Locked);
            self.loose = locked.is_err();
            if let Err(e) = locked.or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined)) {
                log::warn!("Мышь не захватилась: {e}");
                return;
            }
            self.shell.left();
        } else {
            let _ = window.set_cursor_grab(CursorGrabMode::None);
            if let Some((x, y)) = self.at {
                if self.loose {
                    let _ = window.set_cursor_position(PhysicalPosition::new(x, y));
                }
                self.shell.moved(x, y);
            }
        }
        window.set_cursor_visible(!on);
        self.grabbed = on;
    }

    /// Карта пропала: собрать всё заново, мир остаётся. Третий раз за минуту — сдаёмся
    fn restore(&mut self, events: &ActiveEventLoop, why: &str) {
        log::warn!("Видеокарта потеряна: {why}");
        self.screen = None;
        self.drawer.forget(&mut self.shell);
        self.losses.retain(|t| t.elapsed() < Duration::from_secs(60));
        self.losses.push(Instant::now());
        if self.losses.len() >= LOSSES {
            let text = format!("Драйвер видеокарты перезапустился {LOSSES} раза за минуту ({why}). Мир сохранён.");
            return self.finish(events, Err(text));
        }
        self.open(events);
    }

    fn open(&mut self, events: &ActiveEventLoop) {
        let Some(window) = &self.window else { return };
        let api = self.o.api;
        self.marker.set(api);
        self.shown = false;
        // Программы, которые встраиваются в чужие игры, умеют повесить подключение навсегда: так делал ReShade 4.9
        let next = api.other().map_or(String::new(), |o| format!(", в следующий раз будет {}", o.name()));
        let why = format!("ошибка: {} не отвечает {} с{next}", api.name(), SILENCE.as_secs());
        let hold = system::guard(SILENCE, why);
        let settings = &self.shell.memory.settings;
        let made = Screen::new(window, &self.o, settings.card, settings.radius);
        drop(hold);
        match made {
            Ok(screen) => {
                log::info!("Графика: {}, {}, шейдеры за {:.0} мс", api.name(), screen.gpu.card, screen.renderer.pipelines_ms);
                self.shell.cards = screen.gpu.cards.iter().map(|c| (c.name.clone(), (c.vendor, c.device))).collect();
                self.shell.graphics.card(screen.gpu.card.kind == Kind::Integrated);
                self.screen = Some(screen);
                self.about();
            }
            Err(e) => {
                if let Some(other) = api.other().filter(|_| std::mem::take(&mut self.o.free)) {
                    log::warn!("{} не подключился ({e}), пробую {}", api.name(), other.name());
                    (self.o.api, self.o.keep) = (other, true);
                    return self.open(events);
                }
                let text = if cfg!(windows) {
                    "Видеокарта не подключилась. Игре нужны DirectX 12 или Vulkan: обновите драйвер видеокарты с сайта \
                     NVIDIA, AMD или Intel."
                } else {
                    "Видеокарта не подключилась. Игре нужен Vulkan: поставьте его драйвер. Для AMD и Intel это пакет \
                     mesa-vulkan-drivers (в Arch — vulkan-radeon или vulkan-intel), для NVIDIA — драйвер NVIDIA."
                };
                self.finish(events, Err(format!("{text}\n\n{e}")));
            }
        }
    }

    /// Сведения о компьютере для отчётов
    fn about(&mut self) {
        let (Some(screen), Some(window)) = (&self.screen, &self.window) else { return };
        let gpu = &screen.gpu;
        let monitor = window.current_monitor().and_then(|m| m.refresh_rate_millihertz()).map_or(0, |r| r / 1000);
        let c = &screen.config;
        let settings = &self.shell.memory.settings;
        let limit = if settings.fps == 0 { "без ограничения".into() } else { settings.fps.to_string() };
        let auto = if settings.graphics == "auto" { " (авто)" } else { "" };
        let level = self.shell.graphics.level(settings.graphics).name();
        let sharp = if settings.scale < 100 { format!(", чёткость {} %", settings.scale) } else { String::new() };
        let clouds = match settings.clouds {
            "live" => "живые",
            "simple" => "простые",
            _ => "выключены",
        };
        let (used, all) = screen.renderer.memory();
        let mb = |b: u64| b as f64 / f64::from(1 << 20);
        let errors = gpu.errors();
        let monitors: Vec<_> = window.available_monitors().collect();
        let screens = monitors.iter().enumerate().map(|(i, m)| {
            let (size, rate) = (m.size(), m.refresh_rate_millihertz().map_or("?".into(), |r| (r / 1000).to_string()));
            let name = if monitors.len() > 1 { format!("Экран {}", i + 1) } else { "Экран".into() };
            (name, format!("{}×{}, {rate} Гц, масштаб {:.0} %", size.width, size.height, m.scale_factor() * 100.0))
        });
        let game = [
            ("Видеокарта", gpu.card.to_string()),
            ("Интерфейс", format!("{}, компилятор {}", gpu.api.name(), if gpu.api == Api::Dx12 { "DXC" } else { "драйвера" })),
            ("Окно", format!("{}×{}, {monitor} Гц, масштаб {:.0} %", c.width, c.height, window.scale_factor() * 100.0)),
            ("Графика", format!("{level}{auto}{sharp}, облака {clouds}")),
            ("Дальность", format!("{} чанков, предел FPS {limit}", settings.radius)),
            ("Самый долгий кадр, мс", self.worst.to_string()),
            ("Время видеокарты", times(&screen.renderer)),
            (
                "Память карты",
                format!("{:.0} МБ, под грани {:.1} МБ, из них занято {:.1} МБ", mb(gpu.reserved()), mb(all), mb(used)),
            ),
            ("Ошибки видеокарты", if errors.is_empty() { "нет".into() } else { errors.join("; ") }),
        ]
        .map(|(k, v)| (k.to_owned(), v));
        self.shell.about = system::computer().map(|(k, v)| (k.to_owned(), v)).into_iter().chain(screens).chain(game).collect();
    }

    fn obey(&mut self, events: &ActiveEventLoop, ask: Ask, now: f64) {
        match ask {
            Ask::Copy(text) => {
                system::copy(&text);
            }
            Ask::CopyLog(extra) => {
                self.about();
                let done = system::copy(&journal::report(&self.shell.about, &extra));
                self.shell.menu.copied(done, now);
            }
            Ask::Quit => self.finish(events, Ok(())),
        }
    }

    fn frame(&mut self, events: &ActiveEventLoop) {
        let start = Instant::now();
        let gap = self.last.map_or(0.0, |t| (start - t).as_secs_f64());
        self.last = Some(start);
        let now = (start - self.start).as_secs_f64();
        if self.o.quit.is_some_and(|t| now > t) {
            return self.finish(events, Ok(()));
        }
        if self.o.fall.is_some_and(|t| now > t) {
            crate::rescue::fall();
        }
        let Some(window) = self.window.clone() else { return };
        let Some(screen) = &mut self.screen else { return };
        if let Some(every) = self.o.lose
            && now > self.lose_at + every
        {
            self.lose_at = now;
            screen.gpu.device.destroy();
        }
        if let Some(why) = screen.gpu.lost() {
            return self.restore(events, &why);
        }
        let size = (screen.config.width, screen.config.height);
        let dt = gap.min(LONGEST);
        if self.shell.bench.as_ref().and_then(|c| c.left()).is_some_and(|left| left < 0.2) {
            self.about();
        }
        let asks = self.shell.frame(now, size, window.scale_factor() as f32);
        let ruled = start.elapsed();
        for ask in asks {
            self.obey(events, ask, now);
        }
        if self.end.is_some() {
            return;
        }
        self.ears.hear(&mut self.shell, self.shown);
        self.grab(self.focused && self.shell.grab());
        if self.cursor != self.shell.ui.cursor {
            self.cursor = self.shell.ui.cursor;
            window.set_cursor(match self.cursor {
                Cursor::Arrow => CursorIcon::Default,
                Cursor::Hand => CursorIcon::Pointer,
                Cursor::Beam => CursorIcon::Text,
            });
        }
        let Some(screen) = &mut self.screen else { return };
        let mut scene = self.drawer.prepare(&screen.gpu, &mut screen.renderer, &mut self.shell, size, dt);
        if self.shell.wants_picture() {
            self.drawer.remember(&screen.gpu, &mut screen.renderer, &mut self.shell, &mut scene, size);
        }
        if window.is_minimized() == Some(true) {
            // Рисовать некуда, но мир идёт дальше
            screen.gpu.queue.submit([]);
            let _ = screen.gpu.device.poll(wgpu::PollType::Poll);
            return self.rest(MENU_FPS);
        }

        // Ожидание экрана — не работа игры: его считаем отдельно
        let asked = Instant::now();
        let prepared = asked - start;
        let got = screen.surface.get_current_texture();
        let wait = asked.elapsed().as_secs_f64() * 1e3;
        let (picture, stale) = match got {
            wgpu::CurrentSurfaceTexture::Success(t) => (t, false),
            wgpu::CurrentSurfaceTexture::Suboptimal(t) => (t, true),
            wgpu::CurrentSurfaceTexture::Outdated => return screen.configure(),
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                if !std::mem::replace(&mut self.dark, true) {
                    log::info!("Экран не берёт кадры: погашен или окно закрыто другим");
                }
                return self.rest(MENU_FPS);
            }
            wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Validation => {
                return self.restore(events, "окно больше не принимает картинку");
            }
        };
        let target = picture.texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.dark = false;
        let (gpu, renderer) = (&screen.gpu, &mut screen.renderer);
        let stats = self.drawer.draw(gpu, renderer, &mut self.shell, &scene, size, |r, frame| r.draw(gpu, &target, size, frame));
        let painted = start.elapsed();
        // pre_present_notify не зовём: в Wayland он держит кадры на частоте экрана, а предел FPS у игры свой
        screen.gpu.queue.present(picture);
        if stale {
            screen.configure();
        }
        // Без опроса не приходят замеры времени и не освобождается память карты
        let _ = screen.gpu.device.poll(wgpu::PollType::Poll);
        if !std::mem::replace(&mut self.shown, true) {
            system::painted();
            self.marker.clear();
            if std::mem::take(&mut self.o.keep) {
                // Прежний интерфейс уронил игру до первого кадра, этот работает — с ним и остаёмся
                self.shell.memory.settings.api = self.o.api.key();
                self.shell.memory.save();
            }
        }
        let end = start.elapsed();
        let ms = |a: Duration, b: Duration| b.saturating_sub(a).as_secs_f64() * 1e3;
        let spent = Spent {
            rules: ms(Duration::ZERO, ruled),
            prepare: ms(ruled, prepared),
            wait,
            draw: ms(prepared, painted) - wait,
            parts: screen.renderer.spent.map(|t| ms(Duration::ZERO, t)),
            show: ms(painted, end),
        };
        let work = spent.work();
        if self.shell.bench.as_ref().is_some_and(|c| c.left().is_some()) && work > self.worst.work() {
            self.worst = spent;
        }
        if self.shell.session.is_some() && !self.shell.open {
            let whole = work + wait;
            if whole > SLOW && whole > self.usual * 4.0 && now > self.told + 5.0 {
                self.told = now;
                let (was, is) = (self.memory.1 >> 20, screen.gpu.reserved() >> 20);
                let grown = if was > 0 && is != was { format!(", была {was} МБ") } else { String::new() };
                log::info!("Долгий кадр, {whole:.0} мс: {spent}; память карты {is} МБ{grown}");
            }
            self.usual += (whole - self.usual) * 0.05;
            if now > self.memory.0 + 1.0 {
                self.memory = (now, screen.gpu.reserved());
            }
        }
        let bench = self.shell.bench.as_ref().map(|c| c.stage);
        self.shell.shown(gap * 1e3, work, numbers(stats));
        if self.shell.bench.as_ref().map(|c| c.stage) != bench
            && let Some(screen) = &mut self.screen
        {
            screen.renderer.reset_times();
        }
        let done = Some(Stage::Done);
        if bench != done && self.shell.bench.as_ref().map(|c| c.stage) == done {
            return self.checked(events);
        }
        self.count(gap * 1e3, work, numbers(stats));
        // Проверка FPS идёт без предела
        let limit = self.shell.memory.settings.fps;
        let limit = match self.shell.session {
            _ if self.shell.bench.is_some() => 0,
            Some(_) => limit,
            None => MENU_FPS,
        };
        self.rest(limit);
    }

    /// Проверка FPS прошла до конца. Пробная сборка повторяет её через другой интерфейс — уже новым запуском:
    /// окно после чужого интерфейса принимает не всякий драйвер
    fn checked(&mut self, events: &ActiveEventLoop) {
        let report = self.shell.bench_text().to_owned();
        if self.o.check {
            println!("{report}");
            return self.finish(events, Ok(()));
        }
        let api = self.o.api;
        let Some(next) = api.other().filter(|_| !self.o.second && env!("CARGO_PKG_VERSION").contains('-')) else { return };
        let first = format!("{}|{}\n{report}", api.name(), self.shell.menu.result.fps.round());
        let written = std::fs::write(self.o.data.join(FIRST_HALF), first);
        let started = written
            .and_then(|()| std::env::current_exe())
            .and_then(|exe| std::process::Command::new(exe).args([format!("--{}", next.key()).as_str(), SECOND]).spawn());
        match started {
            Ok(_) => self.finish(events, Ok(())),
            Err(e) => log::warn!("Вторая половина проверки не началась: {e}"),
        }
    }

    /// Досидеть до времени следующего кадра: кадры идут по расписанию
    fn rest(&mut self, limit: u32) {
        let now = Instant::now();
        if limit == 0 {
            self.due = now;
            return;
        }
        let period = Duration::from_secs_f64(1.0 / f64::from(limit));
        self.due += period;
        if self.due + period < now {
            self.due = now; // отстали: не догоняем
        }
        let left = self.due.saturating_duration_since(now);
        if left > DOZE {
            std::thread::sleep(left - DOZE);
        }
        while Instant::now() < self.due {
            std::hint::spin_loop();
        }
    }

    fn count(&mut self, gap: f64, work: f64, (calls, triangles): (u32, u32)) {
        let r = &mut self.rate;
        r.since += gap;
        r.frames += 1;
        r.work += work;
        r.work_max = r.work_max.max(work);
        r.gap = r.gap.max(gap);
        if r.since < 1000.0 {
            return;
        }
        let r = std::mem::take(r);
        let Some(screen) = &mut self.screen else { return };
        let n = f64::from(r.frames);
        let meter = &mut self.shell.meter;
        (meter.fps, meter.work, meter.work_max) = ((n * 1000.0 / r.since).round() as u32, r.work / n, r.work_max);
        (meter.gap_max, meter.calls, meter.triangles) = (r.gap, calls, triangles);
        let calm = self.shell.bench.is_none() && self.shell.playing() && !self.shell.open;
        self.shell.graphics.tick(n * 1000.0 / r.since, self.shell.memory.settings.fps, calm);
        let meter = &mut self.shell.meter;
        meter.gpu = format!("{} · {} · {}", screen.gpu.card.name, screen.gpu.api.name(), times(&screen.renderer));
        if self.shell.bench.is_none() {
            screen.renderer.reset_times();
        }
    }

    fn full_screen(&self) {
        let Some(w) = &self.window else { return };
        w.set_fullscreen(if w.fullscreen().is_some() { None } else { Some(Fullscreen::Borderless(None)) });
    }

    /// Ctrl, Alt, Shift с учётом самой нажатой клавиши
    fn press<'a>(&self, code: &'a str) -> Press<'a> {
        let [a, b, c, d, e, f] = self.mods;
        Press { code, ctrl: a || b, alt: c || d, shift: e || f }
    }

    fn key(&mut self, code: KeyCode, down: bool, repeat: bool, text: Option<&str>) {
        const MODS: [KeyCode; 6] = [
            KeyCode::ControlLeft,
            KeyCode::ControlRight,
            KeyCode::AltLeft,
            KeyCode::AltRight,
            KeyCode::ShiftLeft,
            KeyCode::ShiftRight,
        ];
        if let Some(i) = MODS.iter().position(|&m| m == code) {
            self.mods[i] = down;
        }
        if code == KeyCode::F11 {
            if down && !repeat {
                self.full_screen();
            }
            return;
        }
        let name = format!("{code:?}"); // те же имена, что у клавиш на странице: KeyW, ShiftLeft, NumpadAdd
        let press = self.press(&name);
        if !down {
            return self.shell.release(press);
        }
        let paste = (code == KeyCode::KeyV && press.ctrl) || (code == KeyCode::Insert && press.shift);
        self.shell.key(press, repeat, text);
        if paste && let Some(text) = system::paste() {
            self.shell.paste(text);
        }
    }
}

/// Значок окна; в Windows он лежит в самом exe
#[cfg(target_os = "linux")]
fn icon() -> Option<Icon> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(include_bytes!("../icon.png"))).read_info().ok()?;
    let mut pixels = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut pixels).ok()?;
    Icon::from_rgba(pixels, info.width, info.height).ok()
}

impl ApplicationHandler for Game {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let mut look = Window::default_attributes()
            .with_title("dreamland")
            .with_visible(false)
            .with_inner_size(LogicalSize::new(1280, 800))
            .with_min_inner_size(LogicalSize::new(800, 500));
        #[cfg(windows)]
        {
            look = look
                .with_window_icon(Icon::from_resource(1, None).ok())
                .with_taskbar_icon(Icon::from_resource(1, None).ok())
                .with_class_name(self.o.class.clone());
        }
        #[cfg(target_os = "linux")]
        {
            use winit::platform::wayland::WindowAttributesExtWayland;
            // По этому имени рабочий стол находит ярлык; X11 берёт его из того же места
            look = look.with_name("dreamland", "dreamland").with_window_icon(icon());
        }
        if let Some((w, h)) = self.o.size {
            look = look.with_inner_size(PhysicalSize::new(w, h));
        }
        match events.create_window(look) {
            Ok(window) => {
                if let Ok(RawWindowHandle::Win32(h)) = window.window_handle().map(|h| h.as_raw()) {
                    system::listen(h.hwnd.get());
                }
                window.set_visible(true);
                self.window = Some(Arc::new(window));
            }
            Err(e) => return self.finish(events, Err(format!("окно не открылось: {e}"))),
        }
        if self.o.full {
            self.full_screen();
        }
        self.open(events);
        if self.o.second {
            let file = self.o.data.join(FIRST_HALF);
            self.shell.first_half = std::fs::read_to_string(&file)
                .ok()
                .and_then(|t| t.split_once('\n').map(|(head, text)| (head.to_owned(), text.to_owned())));
            let _ = std::fs::remove_file(file);
        }
        if self.o.check || self.o.second {
            self.shell.start_bench();
        }
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested if !self.shell.may_quit() => {} // сначала спросим хозяина мира с гостями
            WindowEvent::CloseRequested => self.finish(events, Ok(())),
            WindowEvent::Resized(size) => {
                if let Some(screen) = &mut self.screen
                    && size.width > 0
                    && size.height > 0
                {
                    (screen.config.width, screen.config.height) = (size.width, size.height);
                    screen.configure();
                }
            }
            WindowEvent::Focused(on) => {
                self.focused = on;
                if !on {
                    self.mods = [false; 6];
                    self.grab(false);
                    self.shell.blur();
                }
            }
            WindowEvent::CursorMoved { position, .. } if !self.grabbed => {
                let at = (position.x as f32, position.y as f32);
                self.at = Some(at);
                self.shell.moved(at.0, at.1);
            }
            WindowEvent::CursorLeft { .. } if !self.grabbed => {
                self.at = None;
                self.shell.left();
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let n = match button {
                    MouseButton::Left => 0,
                    MouseButton::Middle => 1,
                    MouseButton::Right => 2,
                    MouseButton::Back => 3,
                    MouseButton::Forward => 4,
                    MouseButton::Other(_) => return,
                };
                let press = self.press(["Mouse0", "Mouse1", "Mouse2", "Mouse3", "Mouse4"][n]);
                self.shell.button(n, state == ElementState::Pressed, press);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let up = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 100.0,
                };
                let [a, b, c, d, e, f] = self.mods;
                self.shell.wheel(up, |code| Press { code, ctrl: a || b, alt: c || d, shift: e || f });
            }
            WindowEvent::KeyboardInput {
                event: KeyEvent { physical_key: PhysicalKey::Code(code), state, repeat, text, .. },
                ..
            } => self.key(code, state == ElementState::Pressed, repeat, text.as_deref()),
            WindowEvent::RedrawRequested => {
                self.frame(events);
                if self.end.is_none()
                    && let Some(window) = &self.window
                {
                    window.request_redraw();
                }
            }
            _ => {}
        }
    }

    /// Пока экран погашен, просьбы рисовать не приходят, а мир на сервере идёт дальше
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        if self.end.is_none() && self.last.is_none_or(|t| t.elapsed() > SLEEP) {
            self.frame(events);
        } else {
            std::thread::sleep(DOZE);
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta: (x, y) } = event
            && self.grabbed
        {
            self.shell.turned(x, y);
        }
    }
}
