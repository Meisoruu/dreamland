//! Картинка dreamland через `wgpu`: Vulkan и DirectX 12, один набор шейдеров.

mod cameras;
mod clouds;
mod frame;
pub mod gpu;
mod pages;
mod pipes;
mod scene;
mod targets;
mod things;
mod timers;

pub use cameras::Camera;
pub use clouds::Clouds;
pub use frame::{Glow, Quality, View};
pub use pages::{GpuChunk, Shown};
pub use scene::{Close, Frame, PICTURE, Renderer, Stats, close_up};
pub use wgpu;
