//! Колонки: свой поток открывает устройство вывода, грузит банк и переживает смену и пропажу устройства.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, Stream, StreamConfig};
use dreamland_core::math::Mulberry32;

use crate::bank::{Bank, Music};
use crate::mixer::{Cmd, Mixer};

/// Без устройства пробуем снова через столько
const RETRY: Duration = Duration::from_secs(2);
/// Пока устройства нет, время звуков идёт вхолостую такими шагами
const IDLE: Duration = Duration::from_millis(20);
/// Частота, пока не знаем настоящую
const USUAL: u32 = 48000;

enum Job {
    Music(&'static str),
    /// Устройство пропало или сменило вид: открыть заново
    Reopen(String),
    Quit,
}

/// Звук игры. Пока банк грузится, всё молчит; без колонок игра идёт без звука
pub struct Sound {
    orders: Sender<Cmd>,
    jobs: Sender<Job>,
    thread: Option<JoinHandle<()>>,
}

impl Sound {
    /// `volume` — из настроек, `seed` — для случайных дублей
    pub fn start(volume: f64, seed: u32) -> Self {
        let (orders, inbox) = channel();
        let (jobs, todo) = channel();
        let mut random = Mulberry32::new(seed);
        let mixer = Arc::new(Mutex::new(Mixer::new(USUAL, volume, inbox, Box::new(move || random.next()))));
        let keeper = Keeper { mixer, todo, orders: orders.clone(), back: jobs.clone(), bank: None, music: None };
        let thread = std::thread::Builder::new().name("звук".into()).spawn(move || keeper.run());
        let thread = thread.inspect_err(|e| log::warn!("Звука не будет: {e}")).ok();
        Self { orders, jobs, thread }
    }

    pub fn send(&self, cmd: Cmd) {
        // Поток звука умер — играем молча
        drop(self.orders.send(cmd));
    }

    /// Музыка из файла по имени; прежняя останавливается
    pub fn music(&self, name: &'static str) {
        drop(self.jobs.send(Job::Music(name)));
    }

    /// Вышли из мира: музыка, звон и вертушка стихают, пауза снята, пещера позади
    pub fn leave(&self) {
        for cmd in [Cmd::StopSong, Cmd::StopRing, Cmd::StopSpin, Cmd::Cave(0.0, 0.0), Cmd::Hush(false)] {
            self.send(cmd);
        }
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        drop(self.jobs.send(Job::Quit));
        if let Some(t) = self.thread.take() {
            drop(t.join());
        }
    }
}

struct Keeper {
    mixer: Arc<Mutex<Mixer>>,
    todo: Receiver<Job>,
    orders: Sender<Cmd>,
    back: Sender<Job>,
    /// Банк держим и здесь: освобождать большую память в звуковом потоке не стоит
    bank: Option<Arc<Bank>>,
    music: Option<&'static str>,
}

fn lock(m: &Mutex<Mixer>) -> MutexGuard<'_, Mixer> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Keeper {
    fn run(mut self) {
        let mut silent = String::new();
        loop {
            let stream = self.open();
            let again = match stream {
                Ok(s) => {
                    silent.clear();
                    self.serve(Some(s))
                }
                Err(e) => {
                    if silent != e {
                        log::warn!("Нет устройства вывода звука: {e}");
                        silent = e;
                    }
                    self.serve(None)
                }
            };
            if !again {
                return;
            }
        }
    }

    /// Первый, кто согласится играть: в Windows он один, в Linux их бывает два
    fn open(&mut self) -> Result<Stream, String> {
        let mut why = Vec::new();
        for id in cpal::available_hosts() {
            match cpal::host_from_id(id).map_err(|e| e.to_string()).and_then(|host| self.open_on(&host)) {
                Ok(stream) => return Ok(stream),
                Err(e) => why.push(format!("{}: {e}", id.name())),
            }
        }
        Err(why.join("; "))
    }

    fn open_on(&mut self, host: &cpal::Host) -> Result<Stream, String> {
        let device = host.default_output_device().ok_or("не найдено")?;
        let usual = device.default_output_config().map_err(|e| e.to_string())?;
        let config = StreamConfig { ..usual.config() };
        let (rate, channels) = (config.sample_rate, usize::from(config.channels));
        let old = lock(&self.mixer).rate();
        if old != rate {
            lock(&self.mixer).retune(rate);
        }
        let (mixer, back) = (self.mixer.clone(), self.back.clone());
        let mut block: Vec<[f32; 2]> = vec![[0.0; 2]; 4096];
        let play = move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
            let n = data.len() / channels;
            if block.len() < n {
                block.resize(n, [0.0; 2]);
            }
            lock(&mixer).fill_block(&mut block[..n]);
            for (to, [l, r]) in data.chunks_exact_mut(channels).zip(&block) {
                to.fill(0.0);
                match to {
                    [one] => *one = (l + r) / 2.0,
                    [a, b, ..] => (*a, *b) = (*l, *r),
                    [] => {}
                }
            }
        };
        let fail = move |e: cpal::Error| match e.kind() {
            // Система сама перевела звук на другое устройство
            ErrorKind::DeviceChanged | ErrorKind::Xrun | ErrorKind::RealtimeDenied => {}
            _ => drop(back.send(Job::Reopen(e.to_string()))),
        };
        let stream = device.build_output_stream(config, play, fail, None).map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        log::info!("Звук: {rate} Гц, каналов {channels}, {}", host.id().name());
        Ok(stream)
    }

    /// Банк и музыка — в частоте карты
    fn tune(&mut self) {
        let rate = lock(&self.mixer).rate();
        if self.bank.as_ref().is_none_or(|b| b.rate != rate) {
            let start = Instant::now();
            let bank = Arc::new(Bank::load(rate));
            lock(&self.mixer).fill(bank.clone());
            self.bank = Some(bank);
            if let Some(m) = self.music.and_then(Music::load) {
                let song = Arc::new(m.at(rate));
                lock(&self.mixer).resong(song);
            }
            log::info!("Звуки прочитаны за {} мс", start.elapsed().as_millis());
        }
    }

    /// Пока устройство живо. false — игра закрывается
    fn serve(&mut self, stream: Option<Stream>) -> bool {
        self.tune();
        let (since, mut passed) = (Instant::now(), Duration::ZERO);
        let mut blank = Vec::new();
        loop {
            let job = if stream.is_some() {
                self.todo.recv().map_err(|_| RecvTimeoutError::Disconnected)
            } else {
                self.todo.recv_timeout(IDLE)
            };
            match job {
                Ok(Job::Music(name)) => {
                    let rate = lock(&self.mixer).rate();
                    match Music::load(name) {
                        Some(m) => {
                            self.music = Some(name);
                            drop(self.orders.send(Cmd::Song(Arc::new(m.at(rate)))));
                        }
                        None => log::warn!("Нет музыки «{name}»"),
                    }
                }
                Ok(Job::Reopen(why)) => {
                    if stream.is_some() {
                        log::warn!("Устройство вывода звука пропало: {why}");
                        return true;
                    }
                }
                Ok(Job::Quit) | Err(RecvTimeoutError::Disconnected) => return false,
                Err(RecvTimeoutError::Timeout) => {}
            }
            if stream.is_none() {
                // Устройства нет, но звуки должны кончаться вовремя
                let mut m = lock(&self.mixer);
                let gone = since.elapsed() - passed;
                blank.resize((gone.as_secs_f64() * f64::from(m.rate())) as usize, [0.0; 2]);
                m.fill_block(&mut blank);
                drop(m);
                passed += gone;
                if since.elapsed() > RETRY {
                    return true;
                }
            }
        }
    }
}
