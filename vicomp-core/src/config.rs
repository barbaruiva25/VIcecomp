//! Configuration types for Nvidi VIce

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use dirs;

/// Graphics preset matching Acontese-Nvidia style
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    /// Competitive / Maximum FPS (8GB Safe) - Prioritizes frame rate, VRAM locked at 6.8 GB
    CompetitiveMaxFps,
    /// Balanced (1080p Fluid) - Upscaling Quality, medium/high textures with fast eviction
    Balanced1080p,
    /// Visual Quality (8GB Limit) - Maximum fidelity without exceeding 8GB physical VRAM
    VisualQuality,
}

impl Default for Preset {
    fn default() -> Self {
        Preset::Balanced1080p
    }
}

impl Preset {
    pub fn all() -> &'static [Preset] {
        &[
            Preset::CompetitiveMaxFps,
            Preset::Balanced1080p,
            Preset::VisualQuality,
        ]
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Preset::CompetitiveMaxFps => "Competitivo / Máximo FPS (8GB Safe)",
            Preset::Balanced1080p => "Equilibrado (1080p Fluido)",
            Preset::VisualQuality => "Qualidade Visual (Limite 8GB)",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            Preset::CompetitiveMaxFps => "Prioriza taxa de quadros, orçamento de VRAM travado em 6.8 GB, upscaling Performance e Ray Tracing desligado",
            Preset::Balanced1080p => "Upscaling Quality, texturas médias/altas com eviction rápido e Frame Gen 2X",
            Preset::VisualQuality => "Máxima fidelidade possível sem estourar os 8 GB físicos para a RAM compartilhada",
        }
    }

    pub fn to_graphics_config(&self) -> GraphicsConfig {
        match self {
            Preset::CompetitiveMaxFps => GraphicsConfig {
                vram_budget_mb: 6800,
                upscaling_mode: UpscalingMode::Performance,
                texture_quality: TextureQuality::Low,
                ray_tracing: false,
                frame_gen: FrameGenMode::Off,
                mip_streaming: true,
                max_mip_resident: 512,
                shader_cache_warmup: true,
                async_compute: true,
                ..Default::default()
            },
            Preset::Balanced1080p => GraphicsConfig {
                vram_budget_mb: 7200,
                upscaling_mode: UpscalingMode::Quality,
                texture_quality: TextureQuality::Medium,
                ray_tracing: false,
                frame_gen: FrameGenMode::X2,
                mip_streaming: true,
                max_mip_resident: 1024,
                shader_cache_warmup: true,
                async_compute: true,
                ..Default::default()
            },
            Preset::VisualQuality => GraphicsConfig {
                vram_budget_mb: 7800,
                upscaling_mode: UpscalingMode::Quality,
                texture_quality: TextureQuality::High,
                ray_tracing: true,
                frame_gen: FrameGenMode::Off,
                mip_streaming: true,
                max_mip_resident: 2048,
                shader_cache_warmup: true,
                async_compute: true,
                ..Default::default()
            },
        }
    }
}

/// Upscaling mode for DLSS/FSR
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UpscalingMode {
    Off,
    Performance,
    Balanced,
    Quality,
    UltraQuality,
}

impl Default for UpscalingMode {
    fn default() -> Self {
        UpscalingMode::Quality
    }
}

/// Texture quality preset
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextureQuality {
    Low,
    Medium,
    High,
    Ultra,
}

impl Default for TextureQuality {
    fn default() -> Self {
        TextureQuality::Medium
    }
}

/// Frame generation mode
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameGenMode {
    Off,
    X2,
    X3,
    X4,
}

impl Default for FrameGenMode {
    fn default() -> Self {
        FrameGenMode::Off
    }
}

/// Complete graphics configuration passed to LARP runtime
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphicsConfig {
    pub vram_budget_mb: u64,
    pub upscaling_mode: UpscalingMode,
    pub texture_quality: TextureQuality,
    pub ray_tracing: bool,
    pub frame_gen: FrameGenMode,
    pub mip_streaming: bool,
    pub max_mip_resident: u32,
    pub shader_cache_warmup: bool,
    pub async_compute: bool,
    pub resolution_width: u32,
    pub resolution_height: u32,
    pub fullscreen: bool,
    pub vsync: bool,
    pub max_fps: Option<u32>,
    pub hdr: bool,
    pub color_space: ColorSpace,
}

impl Default for GraphicsConfig {
    fn default() -> Self {
        Self {
            vram_budget_mb: 7200,
            upscaling_mode: UpscalingMode::Quality,
            texture_quality: TextureQuality::Medium,
            ray_tracing: false,
            frame_gen: FrameGenMode::Off,
            mip_streaming: true,
            max_mip_resident: 1024,
            shader_cache_warmup: true,
            async_compute: true,
            resolution_width: 1920,
            resolution_height: 1080,
            fullscreen: true,
            vsync: false,
            max_fps: None,
            hdr: false,
            color_space: ColorSpace::Srgb,
        }
    }
}

/// Color space for output
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorSpace {
    Srgb,
    Scrgb,
    Pq2084,
    Hlg,
}

impl Default for ColorSpace {
    fn default() -> Self {
        ColorSpace::Srgb
    }
}

/// Hardware information detected via DXGI
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareInfo {
    pub gpu_name: String,
    pub gpu_vendor_id: u32,
    pub gpu_device_id: u32,
    pub vram_physical_mb: u64,
    pub vram_current_usage_mb: u64,
    pub vram_budget_mb: u64,
    pub shared_system_memory_mb: u64,
    pub driver_version: String,
    pub is_nvidia_rtx: bool,
    pub is_rtx_5060: bool,
}

impl Default for HardwareInfo {
    fn default() -> Self {
        Self {
            gpu_name: "Unknown".to_string(),
            gpu_vendor_id: 0,
            gpu_device_id: 0,
            vram_physical_mb: 8192,
            vram_current_usage_mb: 0,
            vram_budget_mb: 7000,
            shared_system_memory_mb: 0,
            driver_version: "Unknown".to_string(),
            is_nvidia_rtx: false,
            is_rtx_5060: false,
        }
    }
}

/// Controller configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControllerConfig {
    pub enabled: bool,
    pub deadzone_left: f32,
    pub deadzone_right: f32,
    pub deadzone_trigger: f32,
    pub vibration_strength: f32,
    pub button_mapping: ButtonMapping,
}

impl Default for ControllerConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            deadzone_left: 0.15,
            deadzone_right: 0.15,
            deadzone_trigger: 0.1,
            vibration_strength: 1.0,
            button_mapping: ButtonMapping::default(),
        }
    }
}

/// Custom button mapping
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ButtonMapping {
    pub a: u32,
    pub b: u32,
    pub x: u32,
    pub y: u32,
    pub lb: u32,
    pub rb: u32,
    pub lt: u32,
    pub rt: u32,
    pub back: u32,
    pub start: u32,
    pub ls: u32,
    pub rs: u32,
    pub dpad_up: u32,
    pub dpad_down: u32,
    pub dpad_left: u32,
    pub dpad_right: u32,
    pub guide: u32,
}

impl Default for ButtonMapping {
    fn default() -> Self {
        Self {
            a: 0,
            b: 1,
            x: 2,
            y: 3,
            lb: 4,
            rb: 5,
            lt: 6,
            rt: 7,
            back: 8,
            start: 9,
            ls: 10,
            rs: 11,
            dpad_up: 12,
            dpad_down: 13,
            dpad_left: 14,
            dpad_right: 15,
            guide: 16,
        }
    }
}

/// Complete application configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub preset: Preset,
    pub graphics: GraphicsConfig,
    pub hardware: HardwareInfo,
    pub controller: ControllerConfig,
    pub game_path: Option<PathBuf>,
    #[serde(default)]
    pub game_exe: Option<PathBuf>,
    pub larp_path: Option<PathBuf>,
    pub auto_update: bool,
    pub last_update_check: Option<String>,
    pub shader_cache_path: PathBuf,
    pub logs_path: PathBuf,
    /// Mostrar releases de teste (pre-release) do LARP.
    #[serde(default = "default_true")]
    pub include_prerelease: bool,
    /// Mostrar apenas builds Windows NVIDIA (ignora AMD/Arc/Linux).
    #[serde(default = "default_true")]
    pub nvidia_only: bool,
    /// Pasta dos perfis de save do launcher.
    #[serde(default = "default_profiles_dir")]
    pub saves_profiles_dir: PathBuf,
    /// Perfil de save ativo.
    #[serde(default = "default_profile_name")]
    pub active_save_profile: String,
    /// Runner (pasta dentro de Larp/data) selecionado.
    #[serde(default)]
    pub selected_runner: Option<String>,
    /// Ultima release que o usuario ja viu (para marcar "NOVA").
    #[serde(default)]
    pub last_seen_release: Option<String>,
    /// Tema claro do launcher (icone de sol no topo).
    #[serde(default)]
    pub light_mode: bool,
}

fn default_true() -> bool {
    true
}

fn default_profile_name() -> String {
    "principal".to_string()
}

fn default_profiles_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("NvidiVIce")
        .join("saves")
}

impl Default for AppConfig {
    fn default() -> Self {
        let preset = Preset::default();
        let graphics = preset.to_graphics_config();
        Self {
            preset,
            graphics,
            hardware: HardwareInfo::default(),
            controller: ControllerConfig::default(),
            game_path: None,
            game_exe: None,
            larp_path: None,
            auto_update: true,
            last_update_check: None,
            shader_cache_path: dirs::cache_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join("NvidiVIce")
                .join("shader_cache"),
            logs_path: dirs::data_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join("NvidiVIce")
                .join("logs"),
            include_prerelease: true,
            nvidia_only: true,
            saves_profiles_dir: default_profiles_dir(),
            active_save_profile: default_profile_name(),
            selected_runner: None,
            last_seen_release: None,
            light_mode: false,
        }
    }
}
