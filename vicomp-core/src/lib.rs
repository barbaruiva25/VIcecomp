//! VIcomp Core - D3D12 Backend for Hardware VRAM Management
//!
//! Provides Direct3D 12 device management, VRAM budgeting, texture streaming,
//! shader warm-up, and BCn/DDS texture handling optimized for AMD/NVIDIA GPUs.

pub mod device;
pub mod vram;
pub mod texture;
pub mod shader_warmup;
pub mod error;
pub mod config;
pub mod controller;
pub mod game_locator;
pub mod larp_integration;
pub mod saves;
pub mod updater;
pub mod hardware;

pub use error::{CoreError, CoreResult};
pub use config::{Preset, GraphicsConfig, HardwareInfo, RadioConfig};
pub use device::D3D12Device;
pub use vram::{VramManager, VramBudget};
pub use texture::{TextureManager, TextureHandle, TextureStreamingConfig};
pub use shader_warmup::ShaderWarmup;
pub use controller::ControllerManager;
pub use game_locator::GameLocator;
pub use larp_integration::LarpRuntime;
pub use hardware::{GpuVendor, GpuInfo, CpuInfo, RamInfo, SystemStatus, detect_hardware, query_system_status, calibrate_recommendations};
pub use updater::{ReleaseInfo, fetch_releases, check_best, fetch_tags};