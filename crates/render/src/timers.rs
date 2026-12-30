//! Время видеокарты по проходам. Ответ приходит через несколько кадров, ждать его кадр не должен.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use crate::gpu::Gpu;

const FREE: u8 = 0;
const WAITING: u8 = 1;
const READY: u8 = 2;
/// Место пары отметок в буфере: карта пишет их только по таким границам
const STRIDE: u64 = wgpu::QUERY_RESOLVE_BUFFER_ALIGNMENT;

struct Slot {
    buffer: wgpu::Buffer,
    state: Arc<AtomicU8>,
    /// Какие проходы были в этом кадре
    done: u32,
}

/// Какую отметку ставит кусок прохода: у свечения их семь подряд, а время нужно общее
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Whole,
    First,
    Middle,
    Last,
}

pub struct Timers {
    set: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    slots: Vec<Slot>,
    filled: Option<usize>,
    done: u32,
    period: f64,
    passes: usize,
    /// Сумма и худшее по каждому проходу, мс
    pub sum: Vec<f64>,
    pub worst: Vec<f64>,
    pub frames: u32,
}

impl Timers {
    /// Карта, которая время не считает, — `None`
    pub fn new(gpu: &Gpu, passes: usize) -> Option<Self> {
        if !gpu.device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            return None;
        }
        let buffer = |usage| {
            gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("время проходов"),
                size: passes as u64 * STRIDE,
                usage,
                mapped_at_creation: false,
            })
        };
        Some(Self {
            set: gpu.device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("время проходов"),
                ty: wgpu::QueryType::Timestamp,
                count: passes as u32 * 2,
            }),
            resolve: buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC),
            slots: (0..4)
                .map(|_| Slot {
                    buffer: buffer(wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ),
                    state: Arc::new(AtomicU8::new(FREE)),
                    done: 0,
                })
                .collect(),
            filled: None,
            done: 0,
            period: f64::from(gpu.queue.get_timestamp_period()) / 1e6,
            passes,
            sum: vec![0.0; passes],
            worst: vec![0.0; passes],
            frames: 0,
        })
    }

    pub fn writes(&mut self, pass: usize, part: Part) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        self.done |= 1 << pass;
        let at = |on: bool, k: u32| on.then_some(pass as u32 * 2 + k);
        (part != Part::Middle).then(|| wgpu::RenderPassTimestampWrites {
            query_set: &self.set,
            beginning_of_pass_write_index: at(part != Part::Last, 0),
            end_of_pass_write_index: at(part != Part::First, 1),
        })
    }

    /// В конце записи кадра. Свободной ячейки нет — кадр останется без замера.
    /// Отметки проходов, которых в кадре не было, спрашивать нельзя: карта ждала бы их вечно
    pub fn finish(&mut self, encoder: &mut wgpu::CommandEncoder) {
        let done = std::mem::take(&mut self.done);
        self.filled = self.slots.iter().position(|s| s.state.load(Ordering::Acquire) == FREE);
        let Some(i) = self.filled else { return };
        for pass in (0..self.passes as u32).filter(|p| done >> p & 1 != 0) {
            encoder.resolve_query_set(&self.set, pass * 2..pass * 2 + 2, &self.resolve, u64::from(pass) * STRIDE);
        }
        encoder.copy_buffer_to_buffer(&self.resolve, 0, &self.slots[i].buffer, 0, self.passes as u64 * STRIDE);
        self.slots[i].done = done;
    }

    /// После отправки: попросить ответ и забрать те, что уже пришли
    pub fn collect(&mut self) {
        if let Some(i) = self.filled.take() {
            let state = self.slots[i].state.clone();
            state.store(WAITING, Ordering::Release);
            self.slots[i].buffer.map_async(wgpu::MapMode::Read, .., move |r| {
                state.store(if r.is_ok() { READY } else { FREE }, Ordering::Release);
            });
        }
        for slot in &self.slots {
            if slot.state.load(Ordering::Acquire) != READY {
                continue;
            }
            if let Ok(view) = slot.buffer.get_mapped_range(..) {
                let ticks: Vec<u64> = view.as_chunks().0.iter().map(|&b| u64::from_le_bytes(b)).collect();
                for pass in (0..self.passes).filter(|p| slot.done >> p & 1 != 0) {
                    let at = pass * STRIDE as usize / 8;
                    let ms = ticks[at + 1].saturating_sub(ticks[at]) as f64 * self.period;
                    self.sum[pass] += ms;
                    self.worst[pass] = self.worst[pass].max(ms);
                }
                self.frames += 1;
            }
            slot.buffer.unmap();
            slot.state.store(FREE, Ordering::Release);
        }
    }

    pub fn reset(&mut self) {
        self.sum.fill(0.0);
        self.worst.fill(0.0);
        self.frames = 0;
    }
}
