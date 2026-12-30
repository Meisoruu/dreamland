//! Видеокарта: какую взять, через какой интерфейс и что с ней случилось.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Через что игра говорит с видеокартой
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Api {
    Vulkan,
    /// Только в Windows
    Dx12,
}

impl Api {
    /// Что есть в этой системе
    pub const ALL: &[Self] = if cfg!(windows) { &[Self::Vulkan, Self::Dx12] } else { &[Self::Vulkan] };

    pub fn name(self) -> &'static str {
        match self {
            Self::Vulkan => "Vulkan",
            Self::Dx12 => "DirectX 12",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Vulkan => "vulkan",
            Self::Dx12 => "dx12",
        }
    }

    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|a| a.key() == key)
    }

    /// Запасной; None — в этой системе он один
    pub fn other(self) -> Option<Self> {
        Self::ALL.iter().copied().find(|a| *a != self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Discrete,
    Integrated,
    /// Драйвер не сказал
    Unknown,
    /// Программная или виртуальная: рисует процессор
    Software,
}

/// Видеокарта, какой её видит интерфейс
#[derive(Clone, Debug)]
pub struct Card {
    pub name: String,
    pub vendor: u32,
    pub device: u32,
    pub driver: String,
    pub kind: Kind,
}

impl Card {
    fn new(info: &wgpu::AdapterInfo) -> Self {
        let kind = match info.device_type {
            wgpu::DeviceType::DiscreteGpu => Kind::Discrete,
            wgpu::DeviceType::IntegratedGpu => Kind::Integrated,
            wgpu::DeviceType::Cpu | wgpu::DeviceType::VirtualGpu => Kind::Software,
            wgpu::DeviceType::Other => Kind::Unknown,
        };
        let driver =
            [info.driver.trim(), info.driver_info.trim()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
        Self { name: info.name.trim().into(), vendor: info.vendor, device: info.device, driver, kind }
    }

    pub fn maker(&self) -> &'static str {
        match self.vendor {
            0x1002 | 0x1022 => "AMD",
            0x10de => "NVIDIA",
            0x8086 => "Intel",
            0x5143 => "Qualcomm",
            0x1414 => "Microsoft",
            _ => "производитель неизвестен",
        }
    }
}

impl fmt::Display for Card {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let kind = match self.kind {
            Kind::Discrete => "отдельная",
            Kind::Integrated => "встроенная",
            Kind::Unknown => "вид неизвестен",
            Kind::Software => "программная",
        };
        write!(f, "{} ({}, {kind}, {:04x}:{:04x}), драйвер {}", self.name, self.maker(), self.vendor, self.device, self.driver)
    }
}

/// Какую карту взять: ту, что запомнили, иначе отдельную, иначе встроенную. Программные и виртуальные — никогда
pub fn choose(cards: &[Card], wanted: Option<(u32, u32)>) -> Option<usize> {
    let rank = |c: &Card| match c.kind {
        _ if wanted == Some((c.vendor, c.device)) => 0,
        Kind::Discrete => 1,
        Kind::Integrated => 2,
        _ => 3,
    };
    (0..cards.len()).filter(|&i| cards[i].kind != Kind::Software).min_by_key(|&i| rank(&cards[i]))
}

/// Что пошло не так, пока игра рисовала
#[derive(Debug, Default)]
struct Trouble {
    errors: Vec<String>,
    lost: Option<String>,
}

pub struct Gpu {
    pub api: Api,
    pub card: Card,
    /// Все настоящие карты, которые умеют рисовать в это окно, — для настроек
    pub cards: Vec<Card>,
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    /// Готовые конвейеры с прошлого запуска; умеет только Vulkan, у DirectX 12 об этом заботится драйвер
    pub cache: Option<wgpu::PipelineCache>,
    trouble: Arc<Mutex<Trouble>>,
}

/// Больше ошибок не храним: одна и та же бывает в каждом кадре
const ERRORS_KEPT: usize = 8;

fn instance(api: Api) -> wgpu::Instance {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = match api {
        Api::Vulkan => wgpu::Backends::VULKAN,
        Api::Dx12 => wgpu::Backends::DX12,
    };
    // Слои проверки включает WGPU_VALIDATION=1. Косвенных вызовов у нас нет — их проверка не нужна
    desc.flags = wgpu::InstanceFlags::empty().with_env();
    desc.backend_options.dx12.shader_compiler = wgpu::Dx12Compiler::StaticDxc; // только DXC: старый FXC на AMD бывает в разы медленнее
    wgpu::Instance::new(desc)
}

/// Все карты, которые видит интерфейс
pub fn cards(api: Api) -> Vec<Card> {
    pollster::block_on(instance(api).enumerate_adapters(wgpu::Backends::all())).iter().map(|a| Card::new(&a.get_info())).collect()
}

impl Gpu {
    /// `window` — где будем рисовать; без него карта рисует в память. `software` — взять программную карту (для сверки картинки)
    pub fn new(
        api: Api,
        window: Option<wgpu::SurfaceTarget<'static>>,
        wanted: Option<(u32, u32)>,
        software: bool,
    ) -> Result<(Self, Option<wgpu::Surface<'static>>), String> {
        let instance = instance(api);
        let surface = window
            .map(|w| instance.create_surface(w))
            .transpose()
            .map_err(|e| format!("не удалось связать окно с видеокартой: {e}"))?;
        let mut adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::all()));
        if let Some(surface) = &surface {
            adapters.retain(|a| a.is_surface_supported(surface));
        }
        let cards: Vec<_> = adapters.iter().map(|a| Card::new(&a.get_info())).collect();
        let pick = if software { cards.iter().position(|c| c.kind == Kind::Software) } else { choose(&cards, wanted) };
        let pick = pick.ok_or_else(|| format!("нет подходящей видеокарты среди {}", cards.len()))?;
        let (adapter, card) = (adapters.swap_remove(pick), cards[pick].clone());

        let limits = wgpu::Limits {
            max_texture_array_layers: adapter.limits().max_texture_array_layers.min(1024),
            ..wgpu::Limits::default()
        };
        let desc = wgpu::DeviceDescriptor {
            label: Some("dreamland"),
            required_features: adapter.features() & (wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::PIPELINE_CACHE),
            required_limits: limits,
            ..Default::default()
        };
        let (device, queue) =
            pollster::block_on(adapter.request_device(&desc)).map_err(|e| format!("видеокарта не дала устройство: {e}"))?;

        let trouble = Arc::new(Mutex::new(Trouble::default()));
        let log = trouble.clone();
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
            let errors = &mut log.lock().unwrap().errors;
            if errors.len() < ERRORS_KEPT {
                errors.push(e.to_string());
            }
        }));
        let log = trouble.clone();
        device.set_device_lost_callback(move |reason, text| {
            log.lock().unwrap().lost.get_or_insert(format!("{reason:?}: {text}"));
        });
        let cards = cards.into_iter().filter(|c| c.kind != Kind::Software).collect();
        Ok((Self { api, card, cards, instance, adapter, device, queue, cache: None, trouble }, surface))
    }

    /// Файл с готовыми конвейерами — свой для каждой карты и драйвера
    fn cache_file(&self, folder: &Path) -> PathBuf {
        let driver =
            self.card.driver.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
        folder.join(format!("{:04x}-{:04x}-{driver:016x}.bin", self.card.vendor, self.card.device))
    }

    /// Взять готовые конвейеры из папки. Чужие и испорченные драйвер отбрасывает сам
    #[allow(unsafe_code)] // иначе прошлые конвейеры карте не отдать
    pub fn load_cache(&mut self, folder: &Path) {
        if !self.device.features().contains(wgpu::Features::PIPELINE_CACHE) {
            return;
        }
        let data = std::fs::read(self.cache_file(folder)).ok();
        let desc = wgpu::PipelineCacheDescriptor {
            label: Some("готовые конвейеры"), data: data.as_deref(), fallback: true
        };
        // SAFETY: файл пишет только `save_cache` — целиком и через переименование. Заголовок с номером карты и версией
        // драйвера `wgpu` сверяет сам и при расхождении начинает с пустого
        self.cache = Some(unsafe { self.device.create_pipeline_cache(&desc) });
    }

    pub fn save_cache(&self, folder: &Path) -> std::io::Result<()> {
        let Some(data) = self.cache.as_ref().and_then(wgpu::PipelineCache::get_data) else { return Ok(()) };
        let file = self.cache_file(folder);
        if std::fs::metadata(&file).is_ok_and(|m| m.len() == data.len() as u64) {
            return Ok(());
        }
        std::fs::create_dir_all(folder)?;
        let fresh = file.with_extension("tmp");
        std::fs::write(&fresh, data)?;
        std::fs::rename(fresh, file)
    }

    /// Драйвер перезапустился или карта пропала: всё нужно создать заново
    pub fn lost(&self) -> Option<String> {
        self.trouble.lock().unwrap().lost.clone()
    }

    /// Сколько памяти карты взято под буферы и картинки, вместе с запасом
    pub fn reserved(&self) -> u64 {
        self.device.generate_allocator_report().map_or(0, |r| r.total_reserved_bytes)
    }

    pub fn errors(&self) -> Vec<String> {
        self.trouble.lock().unwrap().errors.clone()
    }

    /// Выполнить и вернуть ошибку, если карта или проверка `wgpu` её заметили
    pub fn checked<T>(&self, run: impl FnOnce() -> T) -> Result<T, String> {
        let memory = self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let rules = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let made = run();
        let (rules, memory) = (pollster::block_on(rules.pop()), pollster::block_on(memory.pop()));
        rules.or(memory).map_or(Ok(made), |e| Err(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(name: &str, vendor: u32, kind: Kind) -> Card {
        Card { name: name.into(), vendor, device: 1, driver: String::new(), kind }
    }

    #[test]
    fn takes_the_right_card() {
        let warp = card("Microsoft Basic Render Driver", 0x1414, Kind::Software);
        let parsec = card("Parsec Virtual Display Adapter", 0x1414, Kind::Software);
        let vega = card("AMD Radeon(TM) Graphics", 0x1002, Kind::Integrated);
        let rx = card("AMD Radeon RX 6600", 0x1002, Kind::Discrete);
        let rtx = card("NVIDIA GeForce RTX 3050", 0x10de, Kind::Discrete);
        assert_eq!(choose(&[], None), None);
        assert_eq!(choose(&[warp.clone(), parsec.clone()], None), None, "процессор вместо карты не берём");
        assert_eq!(choose(&[parsec, warp.clone(), vega.clone(), rx.clone()], None), Some(3), "отдельная лучше встроенной");
        assert_eq!(choose(&[warp, vega.clone()], None), Some(1));
        let both = [rx, Card { device: 7, ..vega }, rtx];
        assert_eq!(choose(&both, Some((0x1002, 7))), Some(1), "что запомнили, то и берём");
        assert_eq!(choose(&both, Some((0x8086, 7))), Some(0), "запомненной больше нет");
    }
}
