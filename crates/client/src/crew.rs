//! Рабочие потоки: генерация и сборка чанков. Главный поток раздаёт задачи и забирает готовое.

use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;

use dreamland_core::mesh::light::Around;
use dreamland_core::mesh::pack::Packed;
use dreamland_core::mesh::{Built, Mesher};
use dreamland_core::world::{Chunk, Generator, Rules};

pub type At = (i32, i32);
/// Чанк и восемь соседей
pub type Nine = [Option<Arc<Chunk>>; 9];

pub enum Job {
    Generate(At),
    Mesh { at: At, around: Box<Nine>, batch: u32 },
}

/// Собранный чанк: грани и всё остальное о нём
pub struct Ready {
    pub packed: Packed,
    pub about: Built,
}

pub enum Done {
    Born(At, Chunk, f32),
    Built { at: At, batch: u32, ready: Box<Ready>, ms: f32 },
}

pub fn build(mesher: &mut Mesher, at: At, around: &Nine) -> Box<Ready> {
    let around: Around = std::array::from_fn(|n| around[n].as_deref());
    let mut packed = Packed::default();
    let about = mesher.build(&around, at.0, at.1, &mut packed);
    packed.finish();
    Box::new(Ready { packed, about })
}

#[derive(Default)]
struct Board {
    jobs: VecDeque<Job>,
    stop: bool,
}

/// Все потоки процессора, кроме двух, но не больше шести
pub struct Crew {
    board: Arc<(Mutex<Board>, Condvar)>,
    pub done: Receiver<Done>,
    threads: Vec<JoinHandle<()>>,
}

impl Crew {
    /// `begin` — что сделать потоку в самом начале: уступить процессор кадру
    pub fn new(seed: i32, rules: Rules, begin: fn()) -> Self {
        let count = std::thread::available_parallelism().map_or(2, |n| n.get().saturating_sub(2)).clamp(1, 6);
        let board: Arc<(Mutex<Board>, Condvar)> = Arc::default();
        let (send, done) = channel();
        let threads = (0..count)
            .map(|n| {
                let (board, send, rules) = (board.clone(), send.clone(), rules.clone());
                std::thread::Builder::new()
                    .name(format!("мир {n}"))
                    .spawn(move || {
                        begin();
                        work(&board, &send, seed, rules);
                    })
                    .expect("поток не запустился")
            })
            .collect();
        Self { board, done, threads }
    }

    pub fn size(&self) -> usize {
        self.threads.len()
    }

    pub fn send(&self, jobs: impl IntoIterator<Item = Job>) {
        self.board.0.lock().unwrap_or_else(|e| e.into_inner()).jobs.extend(jobs);
        self.board.1.notify_all();
    }
}

impl Drop for Crew {
    fn drop(&mut self) {
        let mut board = self.board.0.lock().unwrap_or_else(|e| e.into_inner());
        board.stop = true;
        board.jobs.clear();
        drop(board);
        self.board.1.notify_all();
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

fn work((board, bell): &(Mutex<Board>, Condvar), done: &Sender<Done>, seed: i32, rules: Rules) {
    let generator = Generator::new(seed, rules);
    let mut mesher = Mesher::default();
    loop {
        let job = {
            let mut b = board.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if b.stop {
                    return;
                }
                if let Some(job) = b.jobs.pop_front() {
                    break job;
                }
                b = bell.wait(b).unwrap_or_else(|e| e.into_inner());
            }
        };
        let start = Instant::now();
        let ms = || start.elapsed().as_secs_f32() * 1e3;
        let ready = match job {
            Job::Generate(at) => {
                let chunk = generator.generate_chunk(at.0, at.1);
                Done::Born(at, chunk, ms())
            }
            Job::Mesh { at, around, batch } => {
                let ready = build(&mut mesher, at, &around);
                Done::Built { at, batch, ready, ms: ms() }
            }
        };
        if done.send(ready).is_err() {
            return;
        }
    }
}
