//! Configuration types for VIcomp

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use dirs;

/// Graphics preset matching Acontese-Nvidia style
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    /// Recomendado automaticamente conforme GPU/VRAM/RAM detectadas.
    AutoRecommended,
    /// Competitive / Maximum FPS (8GB Safe) - Prioritizes frame rate, VRAM locked at 6.8 GB
    CompetitiveMaxFps,
    /// Balanced (1080p Fluid) - Upscaling Quality, medium/high textures with fast eviction
    Balanced1080p,
    /// Visual Quality (8GB Limit) - Maximum fidelity without exceeding 8GB physical VRAM
    VisualQuality,
}

impl Default for Preset {
    fn default() -> Self {
        Preset::AutoRecommended
    }
}

impl Preset {
    pub fn all() -> &'static [Preset] {
        &[
            Preset::AutoRecommended,
            Preset::CompetitiveMaxFps,
            Preset::Balanced1080p,
            Preset::VisualQuality,
        ]
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Preset::AutoRecommended => "AUTOMÁTICO (Recomendado para seu PC)",
            Preset::CompetitiveMaxFps => "Competitivo / Máximo FPS (8GB Safe)",
            Preset::Balanced1080p => "Equilibrado (1080p Fluido)",
            Preset::VisualQuality => "Qualidade Visual (Limite 8GB)",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            Preset::AutoRecommended => "Calcula VRAM, upscaling e texturas conforme a GPU/CPU/RAM detectadas (Entrada, Intermediário ou Entusiasta)",
            Preset::CompetitiveMaxFps => "Prioriza taxa de quadros, orçamento de VRAM travado em 6.8 GB, upscaling Performance e Ray Tracing desligado",
            Preset::Balanced1080p => "Upscaling Quality, texturas médias/altas com eviction rápido e Frame Gen 2X",
            Preset::VisualQuality => "Máxima fidelidade possível sem estourar os 8 GB físicos para a RAM compartilhada",
        }
    }

    pub fn to_graphics_config(&self) -> GraphicsConfig {
        match self {
            Preset::AutoRecommended => GraphicsConfig::default(),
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
    /// Overlay de métricas (CPU/GPU/VRAM/FPS) durante o jogo.
    #[serde(default)]
    pub overlay: bool,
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
            overlay: true,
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
    /// Repositório GitHub personalizado para updates (formato: "owner/repo").
    /// Se vazio, usa o padrão "larpcity/larp".
    #[serde(default)]
    pub custom_repo: String,
    /// URL base do servidor Git personalizado (Gitea, Forgejo, GitLab, etc).
    /// Exemplo: "https://git.larpcity.xyz/api/v1"
    /// Se vazio, usa GitHub API (https://api.github.com).
    #[serde(default)]
    pub custom_git_api_url: String,
    /// Configuração de rádios/música personalizadas.
    #[serde(default)]
    pub radios: Vec<RadioConfig>,
    /// Pasta onde as rádios e músicas serão armazenadas (padrão: larp_path/mods/radios).
    #[serde(default)]
    pub radios_folder: Option<PathBuf>,
    /// Caminho do Z-ROX Mod Menu (padrão: larp_path/mods/Z-ROX).
    #[serde(default)]
    pub zrox_path: Option<PathBuf>,
    /// Nome do executável do jogo (padrão: "larp.exe").
    /// Exemplo para Scarlet: "scarlet.exe"
    #[serde(default = "default_game_exe_name")]
    pub game_exe_name: String,
    /// Subpasta do executável dentro da pasta do jogo (padrão: "bin").
    /// Exemplo: "bin" ou "." se o exe está na raiz
    #[serde(default = "default_game_bin_subfolder")]
    pub game_bin_subfolder: String,
    /// URL do repositório GitHub do runner ativo (formato: "owner/repo" ou URL completa).
    /// Padrão: "larpcity/larp". Exemplo para vodka: "vodka-project/vodka"
    #[serde(default = "default_runner_repo")]
    pub runner_repo: String,
    /// Nome do runner ativo (para exibição).
    #[serde(default = "default_runner_name")]
    pub runner_name: String,
    /// Versão do runner atualmente instalada.
    #[serde(default)]
    pub runner_version: String,
    /// Link completo das releases do runner no GitHub (fonte de verdade para troca).
    #[serde(default = "default_runner_releases_url")]
    pub runner_releases_url: String,
    /// Runner alternativo ativo (ex.: vodka). Vazio = LARP padrǜo.
    #[serde(default)]
    pub active_runner_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RadioConfig {
    pub id: String,
    pub name: String,
    pub icon_path: Option<String>,
    pub music_files: Vec<String>,
    pub enabled: bool,
}

impl Default for RadioConfig {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            icon_path: None,
            music_files: Vec::new(),
            enabled: true,
        }
    }
}

impl RadioConfig {
    pub fn new(id: &str, name: &str) -> Self {
        Self {
            id: id.to_string(),
            name: name.to_string(),
            icon_path: None,
            music_files: Vec::new(),
            enabled: true,
        }
    }

    pub fn mymusic() -> Self {
        Self {
            id: "mymusic".to_string(),
            name: "MyMusic".to_string(),
            icon_path: None,
            music_files: Vec::new(),
            enabled: true,
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_profile_name() -> String {
    "principal".to_string()
}

fn default_game_exe_name() -> String {
    "larp.exe".to_string()
}

fn default_game_bin_subfolder() -> String {
    "bin".to_string()
}

fn default_runner_repo() -> String {
    "larpcity/larp".to_string()
}

fn default_runner_name() -> String {
    "LARP".to_string()
}

fn default_runner_releases_url() -> String {
    "https://github.com/larpcity/larp/releases".to_string()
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
            custom_repo: String::new(),
            custom_git_api_url: String::new(),
            radios: vec![RadioConfig::mymusic()],
            radios_folder: None,
            zrox_path: None,
            game_exe_name: default_game_exe_name(),
            game_bin_subfolder: default_game_bin_subfolder(),
            runner_repo: default_runner_repo(),
            runner_name: default_runner_name(),
            runner_version: String::new(),
            runner_releases_url: default_runner_releases_url(),
            active_runner_id: String::new(),
        }
    }
}
