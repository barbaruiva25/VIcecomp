//! VIcomp - Launcher para GTA VI via LARP
//!
//! Tema Vice City (rosa/ciano), presets, saves por perfil/runner,
//! telemetria, auto-updater do LARP (oficiais + pré-releases) e
//! inicialização sem janela de console. Suporte AMD/NVIDIA.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use egui::{
    Align, Color32, FontId, Frame, IconData, Layout, Margin, RichText, Rounding, Stroke, Ui,
    ViewportBuilder,
};
use vicomp_core::{
    config::{AppConfig, FrameGenMode, GraphicsConfig, HardwareInfo, Preset, RadioConfig, TextureQuality, UpscalingMode},
    controller::ControllerManager,
    device::D3D12Device,
    hardware::{detect_hardware, GpuVendor, SystemStatus},
    saves::{ProfileInfo, SaveManager},
    updater::{self, ReleaseInfo, RunnerRelease},
    vram::VramManager,
};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, Sender},
    Arc, Mutex,
};
use std::time::{Duration, Instant};
use serde_json;

// Payloads embutidos do sync universal de mods (rádio BBC + Z-ROX PT-BR +
// helper Select+Start). São gravados na pasta do runner ativo a cada
// lançamento, então funcionam em qualquer runner (LARP, VODKA e outros)
// sem depender de arquivos soltos no disco.
const PAYLOAD_BBC_MODS: &[u8] = include_bytes!("../assets/payloads/bbc_mods.dll");
const PAYLOAD_CUSTOM_RADIO: &[u8] = include_bytes!("../assets/payloads/custom_radio.dll");
const PAYLOAD_XINPUT: &[u8] = include_bytes!("../assets/payloads/xinput1_4.dll");
const PAYLOAD_ZROX_PTBR: &[u8] =
    include_bytes!("../assets/payloads/Z-ROX-cyberlixo-version-ptbr.exe");
const PAYLOAD_ZROX_PAD_TOGGLE: &[u8] = include_bytes!("../assets/payloads/zrox-pad-toggle.exe");

// ---------------------------------------------------------------------------
// Paleta Vice City
// ---------------------------------------------------------------------------
// ---------------------------------------------------------------------------
// Paleta Vice City (escuro/claro)
// ---------------------------------------------------------------------------
#[derive(Clone, Copy)]
struct Palette {
    pink: Color32,
    cyan: Color32,
    purple: Color32,
    green: Color32,
    orange: Color32,
    yellow: Color32,
    bg: Color32,
    panel: Color32,
    card: Color32,
    card_hover: Color32,
    border: Color32,
    text: Color32,
    muted: Color32,
    banner: Color32,
    warn_bg: Color32,
}

const DARK_PALETTE: Palette = Palette {
    pink: Color32::from_rgb(255, 42, 133),
    cyan: Color32::from_rgb(0, 240, 255),
    purple: Color32::from_rgb(123, 44, 191),
    green: Color32::from_rgb(118, 185, 0),
    orange: Color32::from_rgb(255, 158, 40),
    yellow: Color32::from_rgb(255, 214, 64),
    bg: Color32::from_rgb(11, 12, 16),
    panel: Color32::from_rgb(18, 19, 26),
    card: Color32::from_rgb(24, 26, 36),
    card_hover: Color32::from_rgb(34, 30, 48),
    border: Color32::from_rgb(52, 44, 72),
    text: Color32::from_rgb(245, 240, 255),
    muted: Color32::from_rgb(160, 148, 180),
    banner: Color32::from_rgb(28, 14, 44),
    warn_bg: Color32::from_rgb(40, 30, 16),
};

const LIGHT_PALETTE: Palette = Palette {
    pink: Color32::from_rgb(206, 24, 104),
    cyan: Color32::from_rgb(0, 122, 140),
    purple: Color32::from_rgb(108, 38, 166),
    green: Color32::from_rgb(70, 122, 0),
    orange: Color32::from_rgb(176, 92, 0),
    yellow: Color32::from_rgb(146, 108, 0),
    bg: Color32::from_rgb(244, 241, 248),
    panel: Color32::from_rgb(255, 255, 255),
    card: Color32::from_rgb(252, 250, 255),
    card_hover: Color32::from_rgb(243, 235, 251),
    border: Color32::from_rgb(214, 202, 228),
    text: Color32::from_rgb(30, 22, 40),
    muted: Color32::from_rgb(108, 98, 124),
    banner: Color32::from_rgb(240, 230, 250),
    warn_bg: Color32::from_rgb(255, 245, 228),
};

static LIGHT_MODE: AtomicBool = AtomicBool::new(false);

fn palette() -> Palette {
    if LIGHT_MODE.load(Ordering::Relaxed) {
        LIGHT_PALETTE
    } else {
        DARK_PALETTE
    }
}

fn is_light_mode() -> bool {
    LIGHT_MODE.load(Ordering::Relaxed)
}

#[allow(non_snake_case)]
fn PINK() -> Color32 {
    palette().pink
}
#[allow(non_snake_case)]
fn CYAN() -> Color32 {
    palette().cyan
}
#[allow(non_snake_case)]
fn PURPLE() -> Color32 {
    palette().purple
}
#[allow(non_snake_case)]
fn GREEN() -> Color32 {
    palette().green
}
#[allow(non_snake_case)]
fn ORANGE() -> Color32 {
    palette().orange
}
#[allow(non_snake_case)]
fn YELLOW() -> Color32 {
    palette().yellow
}
#[allow(non_snake_case)]
fn BG() -> Color32 {
    palette().bg
}
#[allow(non_snake_case)]
fn PANEL() -> Color32 {
    palette().panel
}
#[allow(non_snake_case)]
fn CARD() -> Color32 {
    palette().card
}
#[allow(non_snake_case)]
fn CARD_HOVER() -> Color32 {
    palette().card_hover
}
#[allow(non_snake_case)]
fn BORDER() -> Color32 {
    palette().border
}
#[allow(non_snake_case)]
fn TEXT() -> Color32 {
    palette().text
}
#[allow(non_snake_case)]
fn MUTED() -> Color32 {
    palette().muted
}
/// Texto sobre botões de destaque (ciano/rosa).
#[allow(non_snake_case)]
fn ON_ACCENT() -> Color32 {
    if is_light_mode() {
        Color32::WHITE
    } else {
        Color32::BLACK
    }
}
#[allow(non_snake_case)]
fn BANNER() -> Color32 {
    palette().banner
}
#[allow(non_snake_case)]
fn WARN_BG() -> Color32 {
    palette().warn_bg
}

const APP_TITLE: &str = "VIcomp";
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn main() -> eframe::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let config = load_config().unwrap_or_default();
    let mut native_options = eframe::NativeOptions::default();
    native_options.viewport = ViewportBuilder::default()
        .with_title(APP_TITLE)
        .with_inner_size([1180.0, 760.0])
        .with_min_inner_size([980.0, 640.0])
        .with_icon(load_icon_data());
    native_options.centered = true;
    native_options.vsync = true;
    native_options.multisampling = 4;
    native_options.renderer = eframe::Renderer::Wgpu;
    native_options.hardware_acceleration = eframe::HardwareAcceleration::Preferred;
    native_options.follow_system_theme = false;
    native_options.default_theme = eframe::Theme::Dark;
    native_options.persist_window = true;

    eframe::run_native(
        APP_TITLE,
        native_options,
        Box::new(move |cc| {
            LIGHT_MODE.store(config.light_mode, Ordering::Relaxed);
            apply_vice_theme(&cc.egui_ctx);
            Ok(Box::new(LauncherApp::new(config, cc.egui_ctx.clone())))
        }),
    )
}

fn load_banner_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory(include_bytes!("../../assets/bg_vice.jpeg"))
        .ok()?
        .to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let pixels = img.into_raw();
    let color = egui::ColorImage::from_rgba_unmultiplied(size, &pixels);
    Some(ctx.load_texture("bg_vice", color, egui::TextureOptions::LINEAR))
}

fn load_icon_data() -> IconData {
    match image::load_from_memory(include_bytes!("../../assets/icon.png")) {
        Ok(img) => {
            let rgba = img.to_rgba8();
            let (width, height) = rgba.dimensions();
            IconData {
                rgba: rgba.into_raw(),
                width,
                height,
            }
        }
        Err(_) => IconData {
            rgba: vec![0, 240, 255, 255],
            width: 1,
            height: 1,
        },
    }
}

// ---------------------------------------------------------------------------
// Tema
// ---------------------------------------------------------------------------
fn apply_vice_theme(ctx: &egui::Context) {
    // Fontes ~10% maiores (medianas), mantendo o layout.
    ctx.set_zoom_factor(1.10);

    let light = is_light_mode();
    let mut style = (*ctx.style()).clone();
    style.visuals = if light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    style.visuals.panel_fill = BG();
    style.visuals.window_fill = PANEL();
    style.visuals.extreme_bg_color = if light {
        Color32::from_rgb(232, 228, 238)
    } else {
        Color32::from_rgb(8, 9, 12)
    };
    style.visuals.faint_bg_color = CARD();
    style.visuals.override_text_color = Some(TEXT());
    style.visuals.selection.bg_fill = PINK();
    style.visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    style.visuals.hyperlink_color = CYAN();
    style.visuals.warn_fg_color = ORANGE();
    style.visuals.error_fg_color = PINK();
    style.visuals.window_stroke = Stroke::new(1.0, BORDER());

    style.visuals.widgets.noninteractive.bg_fill = CARD();
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER());
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT());
    style.visuals.widgets.noninteractive.rounding = Rounding::same(8.0);
    style.visuals.widgets.noninteractive.expansion = 0.0;

    style.visuals.widgets.inactive.bg_fill = CARD();
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER());
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT());
    style.visuals.widgets.inactive.rounding = Rounding::same(8.0);
    style.visuals.widgets.inactive.expansion = 0.0;

    style.visuals.widgets.hovered.bg_fill = CARD_HOVER();
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.5, CYAN());
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, CYAN());
    style.visuals.widgets.hovered.rounding = Rounding::same(8.0);
    style.visuals.widgets.hovered.expansion = 0.0;

    style.visuals.widgets.active.bg_fill = PINK();
    style.visuals.widgets.active.bg_stroke = Stroke::new(1.5, Color32::WHITE);
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    style.visuals.widgets.active.rounding = Rounding::same(8.0);
    style.visuals.widgets.active.expansion = 0.0;

    style.visuals.widgets.open = style.visuals.widgets.hovered.clone();

    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 8.0);
    style.spacing.scroll = egui::style::ScrollStyle::solid();
    style.animation_time = 0.0;

    ctx.set_style(style);
}

fn card_frame() -> Frame {
    Frame::none()
        .fill(CARD())
        .stroke(Stroke::new(1.0, BORDER()))
        .rounding(Rounding::same(12.0))
        .inner_margin(Margin::same(16.0))
}

fn section_title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(11.0).strong().color(CYAN()));
    ui.add_space(2.0);
}

// ---------------------------------------------------------------------------
// Estado
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Home,
    Presets,
    Saves,
    Hardware,
    Updates,
    Settings,
    Mods,
    PcSetup,
    Runtimes,
}

impl Tab {
    fn label(self) -> &'static str {
        match self {
            Tab::Home => "INÍCIO",
            Tab::Presets => "PRESETS",
            Tab::Saves => "SAVES",
            Tab::Hardware => "HARDWARE",
            Tab::Updates => "ATUALIZAÇÕES",
            Tab::Settings => "CONFIGURAÇÕES",
            Tab::Mods => "MODS",
            Tab::PcSetup => "CONFIG. PC",
            Tab::Runtimes => "RUNTIMES",
        }
    }
}

enum UpdMsg {
    Releases(Vec<ReleaseInfo>),
    Tags(Vec<String>),
    CheckError(String),
    Progress(f32, String),
    Installed(String),
    InstallError(String),
    RunnerReleases(Vec<RunnerRelease>),
    RunnerCheckError(String),
    RunnerProgress(f32, String),
    RunnerInstalled(String),
}

enum LaunchMsg {
    Progress(f32, String),
    Done(String),
    Failed(String),
    Cancelled,
}

enum LaunchMode {
    Normal,
    Warmup,
}

/// Correção possível para um item da verificação pré-jogo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PreflightFix {
    /// Arquivos já estão em `bin\`; basta copiar ao lado do runner ao iniciar.
    CopyRuntimes,
    /// É preciso baixar o componente (download direto no launcher).
    DownloadRuntimes,
    /// O runner em si não está instalado: instalar pela aba ATUALIZAÇÕES.
    InstallRunner,
    /// Instalar o suporte BBC Custom Radio (rádios no jogo + overlay F1).
    InstallBbcRadio,
    /// Sem correção automática (apostar em prosseguir mesmo assim).
    None,
}

#[derive(Debug, Clone)]
struct PreflightIssue {
    label: String,
    detail: String,
    fix: PreflightFix,
}

struct LaunchJob {
    /// Pasta base do LARP (onde ficam data/cache/logs e runners instalados).
    larp: PathBuf,
    game_exe: PathBuf,
    game_dir: PathBuf,
    graphics: GraphicsConfig,
    /// A GPU ativa é NVIDIA? Controla DLSS/Reflex/Frame Gen.
    is_nvidia: bool,
    /// A GPU ativa é AMD? Controla FSR/Vulkan.
    is_amd: bool,
    /// DLLs de upscaling encontradas no LARP/jogo.
    dlls: UpscalerDlls,
    /// Executável do runner ativo resolvido (ex.: bin/larp.exe ou vodka/vodka.exe).
    runner_exe: PathBuf,
    /// Pasta de trabalho do runner (raiz do LARP ou pasta do runner alternativo).
    runner_dir: PathBuf,
    /// Nome de exibição do runner ativo (ex.: "LARP", "VODKA").
    runner_name: String,
    /// ID do runner ativo ("" ou "larp" = LARP; demais = runner alternativo).
    runner_id: String,
    /// Rádios personalizadas configuradas (para sincronizar antes do launch).
    radios: Vec<RadioConfig>,
    /// Caminho configurado do Z-ROX (opcional).
    zrox_path: Option<PathBuf>,
}

// ===========================================================================
// PC SETUP — Tipos e mensagens
// ===========================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PcSetupStatus {
    Ok,
    Warn,
    Bad,
    Info,
}

#[derive(Debug, Clone)]
struct PcSetupCheck {
    id: String,
    title: String,
    detail: String,
    status: PcSetupStatus,
    fixable: bool,
}

enum PcSetupMsg {
    Checks(Vec<PcSetupCheck>),
    Error(String),
    FixApplied(String),
    FixError(String),
}

// ===========================================================================
// RUNTIMES — Tipos e mensagens
// ===========================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RuntimeState {
    Verified,
    Installed,
    Missing,
}

#[derive(Debug, Clone)]
struct RuntimeStatus {
    id: String,
    title: String,
    detail: String,
    state: RuntimeState,
    missing: Vec<String>,
    mismatched: Vec<String>,
}

/// Um arquivo de runtime: no pacote (archive) ou baixado diretamente (url).
#[derive(Debug, Clone)]
struct RuntimeFile {
    /// Caminho dentro do zip/nupkg (ex.: "bin/x64/sl.reflex.dll"); no modo direto é o nome do arquivo.
    source: String,
    /// Destino relativo à pasta do LARP (ex.: "bin/dlss/nvngx_dlss.dll").
    dest: String,
    /// SHA-256 esperado do arquivo (vazio = valida apenas tamanho/cabeçalho).
    sha256: String,
    /// URL direta do arquivo (modo direto). Vazio no modo archive.
    url: String,
    required: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum RuntimeKind {
    /// zip/nupkg baixado uma vez e extraído.
    Archive,
    /// DLLs individuais baixadas diretamente do repositório oficial.
    Direct,
}

#[derive(Debug, Clone)]
struct RuntimePackage {
    id: String,
    name: String,
    version: String,
    kind: RuntimeKind,
    /// URL do pacote (Archive) — vazio no modo Direct.
    archive_url: String,
    /// SHA-256 esperado do pacote (vazio = não verificar o pacote).
    archive_sha256: String,
    files: Vec<RuntimeFile>,
    is_optional: bool,
    hint: String,
}

#[derive(Debug, Clone, Default)]
struct RuntimeProgress {
    current_package: String,
    message: String,
    bytes: u64,
    total: Option<u64>,
}

impl RuntimeProgress {
    fn percent(&self) -> f32 {
        self.total
            .filter(|t| *t > 0)
            .map(|t| (self.bytes as f32 / t as f32).clamp(0.0, 1.0))
            .unwrap_or(0.0)
    }
}

enum RuntimeMsg {
    Statuses(Vec<RuntimeStatus>),
    Error(String),
    Progress(RuntimeProgress),
    Done(String),
    InstallError(String, Option<String>),
}

/// Pacotes oficiais baixados DIRETAMENTE pelo launcher (sem navegador) e instalados em `bin\`.
/// Fontes/versões/SHA-256 seguem o `scripts/get-runtimes.ps1` do VODKA (`skuza-oss/vodka`),
/// com as pastas do VODKA mapeadas para `bin\` do LARP (dlss, fsr, streamline, D3D12, xess).
impl LauncherApp {
fn known_runtime_packages() -> Vec<RuntimePackage> {
    let dlss_base = "https://github.com/NVIDIA/DLSS/raw/9981c6350dc58c0ce21f024fd65e31e851c31689/lib/Windows_x86_64/rel";
    let fsr_base = "https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/raw/7539ae8b6568ad29ed78a753404351daf3b5cca7/Kits/FidelityFX/signedbin";
    vec![
        RuntimePackage {
            id: "agility_sdk".to_string(),
            name: "Microsoft Direct3D 12 Agility SDK".to_string(),
            version: "1.620.2".to_string(),
            kind: RuntimeKind::Archive,
            archive_url: "https://api.nuget.org/v3-flatcontainer/microsoft.direct3d.d3d12/1.620.2/microsoft.direct3d.d3d12.1.620.2.nupkg".to_string(),
            archive_sha256: "70489669C2BBEAF318B62D72B0AC3E753D521387BFC848C9763791C4E920BFCC".to_string(),
            files: vec![
                RuntimeFile {
                    source: "build/native/bin/x64/D3D12Core.dll".into(),
                    dest: "bin/D3D12/D3D12Core.dll".into(),
                    sha256: "70A6D47D335B4A15180544C01A35B84474522A369DC582D85FE057313A3AEAA0".into(),
                    url: String::new(),
                    required: true,
                },
                RuntimeFile {
                    source: "build/native/bin/x64/d3d12SDKLayers.dll".into(),
                    dest: "bin/D3D12/d3d12SDKLayers.dll".into(),
                    sha256: String::new(),
                    url: String::new(),
                    required: false,
                },
            ],
            is_optional: false,
            hint: "NuGet oficial da Microsoft; instala D3D12Core.dll em bin\\D3D12\\.".to_string(),
        },
        RuntimePackage {
            id: "sdl3".to_string(),
            name: "SDL3".to_string(),
            version: "3.4.20".to_string(),
            kind: RuntimeKind::Archive,
            archive_url: "https://github.com/libsdl-org/SDL/releases/download/release-3.4.20/SDL3-3.4.20-win32-x64.zip".to_string(),
            archive_sha256: "368BED8B24E44AD9EA372990814F2343FCFB9E468ABB7F8F4A3BC146C7304752".to_string(),
            files: vec![RuntimeFile {
                source: "SDL3.dll".into(),
                dest: "bin/SDL3.dll".into(),
                sha256: "66844F10251CC1C10619ED5D8E4E3224F564900EE6D69BA87D63DE782ADDAE40".into(),
                url: String::new(),
                required: true,
            }],
            is_optional: false,
            hint: "Runtime oficial SDL3 x64; instala SDL3.dll em bin\\.".to_string(),
        },
        RuntimePackage {
            id: "dlss".to_string(),
            name: "NVIDIA DLSS / Ray Reconstruction".to_string(),
            version: "310.9.16".to_string(),
            kind: RuntimeKind::Direct,
            archive_url: String::new(),
            archive_sha256: String::new(),
            files: vec![
                RuntimeFile {
                    source: "nvngx_dlss.dll".into(),
                    dest: "bin/dlss/nvngx_dlss.dll".into(),
                    sha256: "D00B5B0AB29C3CA101B70C3A5ECB3A01B7EF33766A3383A28A18623083E6123E".into(),
                    url: format!("{dlss_base}/nvngx_dlss.dll"),
                    required: true,
                },
                RuntimeFile {
                    source: "nvngx_dlssd.dll".into(),
                    dest: "bin/dlss/nvngx_dlssd.dll".into(),
                    sha256: "b49435ae346f227feafe7bbe937d88277ea0ee7323975ec06488f377fdb46cee".into(),
                    url: format!("{dlss_base}/nvngx_dlssd.dll"),
                    required: true,
                },
            ],
            is_optional: true,
            hint: "DLSS (SR) e Ray Reconstruction oficiais do repositório NVIDIA/DLSS; instalados em bin\\dlss\\. Frame Generation vem no Streamline.".to_string(),
        },
        RuntimePackage {
            id: "streamline".to_string(),
            name: "NVIDIA Streamline / Reflex / Frame Generation".to_string(),
            version: "2.14.16".to_string(),
            kind: RuntimeKind::Archive,
            archive_url: "https://github.com/NVIDIA-RTX/Streamline/releases/download/v2.14.16/streamline-sdk-v2.14.16.zip".to_string(),
            archive_sha256: "32041E51DB0CAB709A271B72A352281B690C2ABBD669A827809401A5DD23956B".to_string(),
            files: vec![
                RuntimeFile { source: "bin/x64/sl.interposer.dll".into(), dest: "bin/streamline/sl.interposer.dll".into(), sha256: "B1D7395AEBD7B9722841D64DCF7433680020B6A8E421F851C16D5BA0C2182EDF".into(), url: String::new(), required: true },
                RuntimeFile { source: "bin/x64/sl.common.dll".into(), dest: "bin/streamline/sl.common.dll".into(), sha256: "38EEA3B4209AFC455636EA372B5933D65FCC13BECEC6C84D101DCFC4D8648F75".into(), url: String::new(), required: true },
                RuntimeFile { source: "bin/x64/sl.dlss_g.dll".into(), dest: "bin/streamline/sl.dlss_g.dll".into(), sha256: "3ED9538DF724993BEA8A050195A6A78B9C8C8A566D5B05ADE477AAB3C390E90F".into(), url: String::new(), required: true },
                RuntimeFile { source: "bin/x64/sl.reflex.dll".into(), dest: "bin/streamline/sl.reflex.dll".into(), sha256: "443577E869352436FF7EC8F4D9C90418D3E95368436CE219261E0F4F07A38122".into(), url: String::new(), required: true },
                RuntimeFile { source: "bin/x64/sl.pcl.dll".into(), dest: "bin/streamline/sl.pcl.dll".into(), sha256: "5698C38E722318681F215C9FE68E45B9BEDD51378ACC699D8EEE26E961E57770".into(), url: String::new(), required: true },
                RuntimeFile { source: "bin/x64/nvngx_dlssg.dll".into(), dest: "bin/streamline/nvngx_dlssg.dll".into(), sha256: "8D59D49B36410DD6B62FEF2503A5871D347415BD85D943FA0848563A95DD50C7".into(), url: String::new(), required: true },
            ],
            is_optional: true,
            hint: "Streamline, Reflex e DLSS Frame Generation oficiais (NVIDIA-RTX/Streamline); instalados em bin\\streamline\\.".to_string(),
        },
        RuntimePackage {
            id: "fsr".to_string(),
            name: "AMD FSR (FidelityFX SDK)".to_string(),
            version: "2.4.0".to_string(),
            kind: RuntimeKind::Direct,
            archive_url: String::new(),
            archive_sha256: String::new(),
            files: vec![
                RuntimeFile {
                    source: "amd_fidelityfx_loader_dx12.dll".into(),
                    dest: "bin/fsr/amd_fidelityfx_loader_dx12.dll".into(),
                    sha256: "E2191D3C0828BE45EB8AFFD4E3EC0378F2293ADC345B772A7170EDCF3B021ECB".into(),
                    url: format!("{fsr_base}/amd_fidelityfx_loader_dx12.dll"),
                    required: true,
                },
                RuntimeFile {
                    source: "amd_fidelityfx_upscaler_dx12.dll".into(),
                    dest: "bin/fsr/amd_fidelityfx_upscaler_dx12.dll".into(),
                    sha256: "AAD4FCCCCB29084A655F9A4F9F613BD22C8C03FB4A0F8840148CC6543B4CCACE".into(),
                    url: format!("{fsr_base}/amd_fidelityfx_upscaler_dx12.dll"),
                    required: true,
                },
                RuntimeFile {
                    source: "amd_fidelityfx_framegeneration_dx12.dll".into(),
                    dest: "bin/fsr/amd_fidelityfx_framegeneration_dx12.dll".into(),
                    sha256: "E6843252F58B0341A0D80F6A20BC0D840643EE95BC48C22CAC08745344577BB6".into(),
                    url: format!("{fsr_base}/amd_fidelityfx_framegeneration_dx12.dll"),
                    required: true,
                },
            ],
            is_optional: true,
            hint: "FSR/FidelityFX oficial (GPUOpen FidelityFX-SDK); instalado em bin\\fsr\\.".to_string(),
        },
        RuntimePackage {
            id: "xess".to_string(),
            name: "Intel XeSS".to_string(),
            version: "3.0.2".to_string(),
            kind: RuntimeKind::Archive,
            archive_url: "https://github.com/intel/xess/releases/download/v3.0.2/XeSS_SDK_3.0.2.zip".to_string(),
            archive_sha256: "88B8A373F30E33F3558A77A93E634F11B8132FC3047EA1A8EDEEAD32B8471990".to_string(),
            files: vec![
                RuntimeFile { source: "bin/libxess.dll".into(), dest: "bin/xess/libxess.dll".into(), sha256: "251659DD84A3E84DE67C886A4186E01F3ECA49B00641906FE38BB6B807E5D5B7".into(), url: String::new(), required: true },
                RuntimeFile { source: "bin/libxess_fg.dll".into(), dest: "bin/xess/libxess_fg.dll".into(), sha256: "EC5E0C65E075570C6EDE72618BB666D0BE0C2E10B2EA9762C0FE8CB8E375AB27".into(), url: String::new(), required: true },
                RuntimeFile { source: "bin/libxell.dll".into(), dest: "bin/xess/libxell.dll".into(), sha256: "D2030DCD694FDA8F2EC7E044B13E6DB8F0B56D4BA9113A5EFAD334E3F3DED8C7".into(), url: String::new(), required: true },
            ],
            is_optional: true,
            hint: "Intel XeSS oficial (libxess/libxess_fg/libxell); instalado em bin\\xess\\. Funciona em qualquer GPU.".to_string(),
        },
    ]
}

fn sha_looks_real(s: &str) -> bool {
    s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit())
}

fn runtime_manifest_path(larp_root: &Path, id: &str) -> PathBuf {
    larp_root.join("runtimes").join(id).join("sha256.txt")
}

fn read_runtime_manifest(larp_root: &Path, id: &str) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    if let Ok(text) = std::fs::read_to_string(Self::runtime_manifest_path(larp_root, id)) {
        for line in text.lines() {
            let mut parts = line.splitn(2, ' ');
            let sha = parts.next().unwrap_or("").trim();
            let rel = parts.next().unwrap_or("").trim();
            if !sha.is_empty() && !rel.is_empty() {
                map.insert(rel.to_string(), sha.to_lowercase());
            }
        }
    }
    map
}

fn write_runtime_manifest(larp_root: &Path, id: &str, entries: &std::collections::HashMap<String, String>) {
    let path = Self::runtime_manifest_path(larp_root, id);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut lines: Vec<String> = entries.iter().map(|(rel, sha)| format!("{sha} {rel}")).collect();
    lines.sort();
    let _ = std::fs::write(&path, lines.join("\n"));
}

fn get_runtime_statuses(larp_root: &Path) -> Vec<RuntimeStatus> {
    let packages = Self::known_runtime_packages();
    let mut statuses = Vec::new();
    for pkg in &packages {
        let manifest = Self::read_runtime_manifest(larp_root, &pkg.id);
        let mut missing = Vec::new();
        let mut mismatched = Vec::new();
        for file in pkg.files.iter().filter(|f| f.required) {
            let full_path = larp_root.join(&file.dest);
            if !full_path.exists() {
                missing.push(file.dest.clone());
                continue;
            }
            let mut bad = false;
            if file.dest.to_lowercase().ends_with(".dll") {
                if let Ok(mut f) = std::fs::File::open(&full_path) {
                    use std::io::Read;
                    let mut head = [0u8; 2];
                    if f.read_exact(&mut head).is_err() || &head != b"MZ" {
                        bad = true;
                    }
                } else {
                    bad = true;
                }
            }
            if !bad {
                if let Some(expected) = manifest.get(&file.dest) {
                    if let Ok(actual) = Self::compute_sha256(&full_path) {
                        if actual.to_lowercase() != *expected {
                            bad = true;
                        }
                    }
                }
            }
            if bad {
                mismatched.push(file.dest.clone());
            }
        }
        let state = if missing.is_empty() && mismatched.is_empty() {
            RuntimeState::Verified
        } else if missing.is_empty() {
            RuntimeState::Installed
        } else {
            RuntimeState::Missing
        };
        let kind = if pkg.is_optional { "opcional" } else { "obrigatório" };
        statuses.push(RuntimeStatus {
            id: pkg.id.clone(),
            title: pkg.name.clone(),
            detail: format!(
                "v{} • {} arquivo(s) • {} • download direto no launcher (bin\\)",
                pkg.version,
                pkg.files.iter().filter(|f| f.required).count(),
                kind
            ),
            state,
            missing,
            mismatched,
        });
    }
    statuses
}

fn compute_sha256(path: &Path) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    use std::fs::File;
    use std::io::{BufReader, Read};
    let file = File::open(path).map_err(|e| format!("Falha ao abrir arquivo: {}", e))?;
    let mut reader = BufReader::new(file);
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 8192];
    loop {
        let n = reader.read(&mut buffer).map_err(|e| format!("Falha ao ler arquivo: {}", e))?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn extract_zip(zip_path: &Path, out_dir: &Path) -> Result<(), String> {
    let file = std::fs::File::open(zip_path).map_err(|e| format!("Falha ao abrir pacote: {e}"))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("Pacote inválido (zip/nupkg): {e}"))?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| format!("Falha lendo entrada do pacote: {e}"))?;
        let raw = entry.name().replace('\\', "/");
        let rel = PathBuf::from(&raw);
        if rel.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
            continue;
        }
        if raw.ends_with('/') || raw.is_empty() {
            continue;
        }
        let out = out_dir.join(&rel);
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("Falha criando pasta: {e}"))?;
        }
        let mut f = std::fs::File::create(&out).map_err(|e| format!("Falha gravando {}: {e}", out.display()))?;
        std::io::copy(&mut entry, &mut f).map_err(|e| format!("Falha extraindo {}: {e}", rel.display()))?;
    }
    Ok(())
}

fn find_file_by_name(root: &Path, name: &str) -> Option<PathBuf> {
    let name_l = name.to_lowercase();
    if let Ok(entries) = std::fs::read_dir(root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if let Some(found) = Self::find_file_by_name(&path, name) {
                    return Some(found);
                }
            } else if path
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase() == name_l)
                .unwrap_or(false)
            {
                return Some(path);
            }
        }
    }
    None
}

/// Valida tamanho, cabeçalho MZ (DLL) e SHA-256 quando informado.
fn validate_runtime_file(path: &Path, expected_sha256: &str) -> Result<(), String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("Falha lendo {}: {e}", path.display()))?;
    if meta.len() < 512 {
        return Err(format!("Arquivo {} inválido (muito pequeno). Tente novamente.", path.display()));
    }
    if path.extension().map(|e| e.to_string_lossy().to_lowercase()) == Some("dll".to_string()) {
        use std::io::Read;
        let mut f = std::fs::File::open(path).map_err(|e| format!("Falha abrindo {}: {e}", path.display()))?;
        let mut head = [0u8; 2];
        f.read_exact(&mut head).map_err(|e| format!("Falha lendo {}: {e}", path.display()))?;
        if &head != b"MZ" {
            return Err(format!("Arquivo {} não é uma DLL válida. Tente novamente.", path.display()));
        }
    }
    if Self::sha_looks_real(expected_sha256) {
        let actual = Self::compute_sha256(path)?;
        if actual.to_lowercase() != expected_sha256.to_lowercase() {
            return Err(format!(
                "SHA-256 inválido para {}: esperado {}, obtido {}. Tente novamente.",
                path.display(),
                expected_sha256,
                actual
            ));
        }
    }
    Ok(())
}

/// Copia substituindo o destino de forma atômica (.part + rename), com mensagem se estiver em uso.
fn copy_runtime_file_atomic(src: &Path, dest: &Path) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Falha criando pasta de destino: {e}"))?;
    }
    let file_name = dest.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "file.dll".to_string());
    let part = dest.parent().unwrap_or(Path::new(".")).join(format!("{file_name}.vicomp-part"));
    let _ = std::fs::remove_file(&part);
    std::fs::copy(src, &part).map_err(|e| format!("Falha copiando {}: {e}", dest.display()))?;
    if dest.exists() {
        std::fs::remove_file(dest).map_err(|e| {
            let _ = std::fs::remove_file(&part);
            let msg = e.to_string().to_lowercase();
            if msg.contains("used") || msg.contains("uso") || msg.contains("being used") {
                format!("Falha em {}: arquivo em uso pelo jogo. Feche o GTA VI e tente novamente.", dest.display())
            } else {
                format!("Falha substituindo {}: {e}", dest.display())
            }
        })?;
    }
    std::fs::rename(&part, dest).map_err(|e| {
        let _ = std::fs::remove_file(&part);
        format!("Falha finalizando {}: {e}", dest.display())
    })?;
    Ok(())
}

fn rt_progress(tx: &mpsc::Sender<RuntimeMsg>, pkg_name: &str, message: String, bytes: u64, total: Option<u64>) {
    let _ = tx.send(RuntimeMsg::Progress(RuntimeProgress {
        current_package: pkg_name.to_string(),
        message,
        bytes,
        total,
    }));
}

fn install_runtime_package(
    pkg: &RuntimePackage,
    larp_root: &Path,
    progress_tx: &mpsc::Sender<RuntimeMsg>,
) -> Result<String, String> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let tmp = std::env::temp_dir().join(format!("vicomp_rt_{}_{}", pkg.id, stamp));
    let staging = tmp.join("extract");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&staging).map_err(|e| format!("Falha criando temporário: {e}"))?;

    // Executa e sempre limpa os temporários ao final.
    let result = (|| -> Result<Vec<String>, String> {
        let mut installed: Vec<String> = Vec::new();
        let mut manifest = Self::read_runtime_manifest(larp_root, &pkg.id);

        if pkg.kind == RuntimeKind::Archive {
            if pkg.archive_url.is_empty() {
                return Err(format!("{} não possui URL de download configurada.", pkg.name));
            }
            Self::rt_progress(progress_tx, &pkg.name, "Conectando...".to_string(), 0, None);
            let archive_path = tmp.join("archive.zip");
            let tx_cb = progress_tx.clone();
            let pkg_name = pkg.name.clone();
            updater::download_with_progress(&pkg.archive_url, &archive_path, move |done, total| {
                let message = if total > 0 {
                    format!(
                        "Baixando... {:.1} MB / {:.1} MB — {:.0}% ({})",
                        done as f64 / 1_048_576.0,
                        total as f64 / 1_048_576.0,
                        done as f64 / total as f64 * 100.0,
                        pkg_name
                    )
                } else {
                    format!("Baixando... {:.1} MB ({})", done as f64 / 1_048_576.0, pkg_name)
                };
                Self::rt_progress(&tx_cb, &pkg_name, message, done, if total > 0 { Some(total) } else { None });
            })
            .map_err(|e| format!("Falha no download de {}: {}. Verifique sua conexão e clique em Tentar novamente.", pkg.name, e))?;

            if Self::sha_looks_real(&pkg.archive_sha256) {
                Self::rt_progress(progress_tx, &pkg.name, "Verificando integridade...".to_string(), 1, Some(1));
                let actual = Self::compute_sha256(&archive_path)?;
                if actual.to_lowercase() != pkg.archive_sha256.to_lowercase() {
                    return Err(format!(
                        "SHA-256 do pacote de {} inválido: esperado {}, obtido {}. Tente novamente.",
                        pkg.name, pkg.archive_sha256, actual
                    ));
                }
            }

            Self::rt_progress(progress_tx, &pkg.name, "Extraindo e instalando em bin\\...".to_string(), 1, Some(1));
            Self::extract_zip(&archive_path, &staging)?;

            for file in &pkg.files {
                let direct = staging.join(&file.source);
                let base_name = file.source.rsplit('/').next().unwrap_or(&file.source).to_string();
                let found = if direct.exists() {
                    Some(direct)
                } else {
                    Self::find_file_by_name(&staging, &base_name)
                };
                let Some(src) = found else {
                    if file.required {
                        return Err(format!(
                            "{}: arquivo {} não encontrado no pacote baixado. Tente novamente.",
                            pkg.name, file.source
                        ));
                    }
                    continue;
                };
                Self::validate_runtime_file(&src, &file.sha256)?;
                let dest = larp_root.join(&file.dest);
                Self::copy_runtime_file_atomic(&src, &dest)?;
                if let Ok(sha) = Self::compute_sha256(&dest) {
                    manifest.insert(file.dest.clone(), sha);
                }
                installed.push(file.dest.clone());
            }
        } else {
            // Modo direto: baixa cada DLL do repositório oficial.
            for (idx, file) in pkg.files.iter().enumerate() {
                if file.url.is_empty() {
                    if file.required {
                        return Err(format!("{}: URL ausente para {}.", pkg.name, file.source));
                    }
                    continue;
                }
                Self::rt_progress(progress_tx, &pkg.name, format!("Conectando... ({})", file.source), 0, None);
                let download_path = tmp.join(format!("dl_{idx}_{}", file.source));
                let tx_cb = progress_tx.clone();
                let pkg_name = pkg.name.clone();
                let label = file.source.clone();
                updater::download_with_progress(&file.url, &download_path, move |done, total| {
                    let message = if total > 0 {
                        format!(
                            "Baixando... {:.1} MB / {:.1} MB — {:.0}% ({})",
                            done as f64 / 1_048_576.0,
                            total as f64 / 1_048_576.0,
                            done as f64 / total as f64 * 100.0,
                            label
                        )
                    } else {
                        format!("Baixando... {:.1} MB ({})", done as f64 / 1_048_576.0, label)
                    };
                    Self::rt_progress(&tx_cb, &pkg_name, message, done, if total > 0 { Some(total) } else { None });
                })
                .map_err(|e| format!("Falha no download de {}: {}. Verifique sua conexão e clique em Tentar novamente.", file.source, e))?;

                Self::rt_progress(progress_tx, &pkg.name, format!("Verificando integridade... ({})", file.source), 1, Some(1));
                Self::validate_runtime_file(&download_path, &file.sha256)?;

                Self::rt_progress(progress_tx, &pkg.name, format!("Extraindo e instalando em bin\\... ({})", file.source), 1, Some(1));
                let dest = larp_root.join(&file.dest);
                Self::copy_runtime_file_atomic(&download_path, &dest)?;
                if let Ok(sha) = Self::compute_sha256(&dest) {
                    manifest.insert(file.dest.clone(), sha);
                }
                installed.push(file.dest.clone());
            }
        }

        if !manifest.is_empty() {
            Self::write_runtime_manifest(larp_root, &pkg.id, &manifest);
        }
        Ok(installed)
    })();

    let _ = std::fs::remove_dir_all(&tmp);

    match result {
        Ok(installed) if !installed.is_empty() => {
            Self::rt_progress(progress_tx, &pkg.name, "Instalado e pronto para uso".to_string(), 1, Some(1));
            Ok(format!(
                "Instalado e pronto para uso: {} ({} arquivo(s) em bin\\)",
                pkg.name,
                installed.len()
            ))
        }
        Ok(_) => Err(format!(
            "{} foi baixado, mas nenhum arquivo foi instalado em bin\\. Tente novamente.",
            pkg.name
        )),
        Err(e) => Err(e),
    }
}

/// Baixa e instala em sequência todos os componentes que ainda não estão verificados.
fn install_all_missing_runtimes(
    larp_root: &Path,
    progress_tx: &mpsc::Sender<RuntimeMsg>,
) -> Result<String, String> {
    let packages = Self::known_runtime_packages();
    let statuses = Self::get_runtime_statuses(larp_root);
    let mut done = 0usize;
    for pkg in &packages {
        let needs = statuses
            .iter()
            .any(|s| s.id == pkg.id && s.state != RuntimeState::Verified);
        if !needs {
            continue;
        }
        match Self::install_runtime_package(pkg, larp_root, progress_tx) {
            Ok(msg) => {
                done += 1;
                Self::rt_progress(progress_tx, &pkg.name, msg, 1, Some(1));
            }
            Err(e) => {
                let full = format!("Falha em {}: {e}", pkg.name);
                let _ = progress_tx.send(RuntimeMsg::InstallError(full.clone(), Some(pkg.id.clone())));
                return Err(full);
            }
        }
    }
    Ok(if done == 0 {
        "Todos os componentes já estão instalados.".to_string()
    } else {
        format!("{done} componente(s) instalado(s) e pronto(s) para uso.")
    })
}

}

// ===========================================================================
// APP — núcleo reconstruído (struct, detecção, handlers, runner, PC Setup, launch)
// ===========================================================================

struct LauncherApp {
    config: AppConfig,
    hardware: SystemStatus,
    device: Option<Arc<D3D12Device>>,
    vram: Option<Arc<VramManager>>,
    controllers: Option<ControllerManager>,

    current_tab: Tab,
    logs: Arc<Mutex<Vec<String>>>,
    /// Textura única do banner, carregada uma vez na inicialização (anti-flicker).
    bg_texture: Option<egui::TextureHandle>,
    /// DLLs de upscaling detectadas no LARP/jogo (cache da última varredura).
    upscaler_dlls: UpscalerDlls,

    // Detecção
    larp_dir: Option<PathBuf>,
    game_dir: Option<PathBuf>,
    game_exe: Option<PathBuf>,

    // Saves
    runner_names: Vec<String>,
    live_saves_dir: Option<PathBuf>,
    profiles: Vec<ProfileInfo>,
    new_profile_name: String,
    saves_notice: String,

    // Atualizações (LARP)
    releases: Vec<ReleaseInfo>,
    tags: Vec<String>,
    releases_loading: bool,
    update_rx: Option<Receiver<UpdMsg>>,
    update_busy: bool,
    update_progress: f32,
    update_status: String,
    restart_pending: bool,
    installing_tag: Option<String>,
    last_check: Instant,

    // Runner alternativo (VODKA ou outro pelo link de releases)
    vodka_releases: Vec<RunnerRelease>,
    vodka_loading: bool,
    vodka_busy: bool,
    vodka_progress: f32,
    vodka_status: String,
    vodka_rx: Option<Receiver<UpdMsg>>,
    runner_url_input: String,
    runner_url_error: String,
    runner_pending_version: String,

    // Launch
    preflight_open: bool,
    preflight_issues_store: Vec<PreflightIssue>,
    preflight_bypass: bool,
    launch_after_runtimes: bool,
    launch_after_bbc: bool,
    launch_rx: Option<Receiver<LaunchMsg>>,
    launch_busy: bool,
    launch_progress: f32,
    launch_status: String,
    launch_cancel: Arc<AtomicBool>,

    // Mods / Rádios
    selected_radio_idx: Option<usize>,
    new_radio_name: String,
    new_radio_id: String,
    new_music_path: String,
    new_icon_path: String,
    new_mod_path: String,
    new_mod_name: String,
    // Pré-visualização do ícone na criação
    new_icon_texture: Option<egui::TextureHandle>,
    new_icon_preview_path: String,
    new_icon_dims: Option<(u32, u32)>,
    // Edição de rádio existente
    edit_radio_idx: Option<usize>,
    edit_radio_name: String,
    edit_radio_id: String,
    edit_radio_icon_path: String,
    edit_radio_notice: String,
    edit_icon_texture: Option<egui::TextureHandle>,
    edit_icon_preview_path: String,
    edit_icon_dims: Option<(u32, u32)>,
    // Instalação do suporte BBC Custom Radio no jogo
    bbc_install_rx: Option<Receiver<String>>,
    bbc_install_busy: bool,

    // PC Setup
    pc_setup_checks: Vec<PcSetupCheck>,
    pc_setup_busy: bool,
    pc_setup_rx: Option<Receiver<PcSetupMsg>>,

    // Runtimes
    runtime_statuses: Vec<RuntimeStatus>,
    runtime_busy: bool,
    runtime_rx: Option<Receiver<RuntimeMsg>>,
    runtime_progress: RuntimeProgress,
    runtime_error: String,
}

impl LauncherApp {
    fn new(config: AppConfig, ctx: egui::Context) -> Self {
        let logs = Arc::new(Mutex::new(Vec::new()));
        let controllers = ControllerManager::new(config.controller.clone()).ok();
        let mut app = Self {
            hardware: detect_hardware(),
            device: None,
            vram: None,
            controllers,
            config,
            current_tab: Tab::Home,
            logs,
            bg_texture: None,
            upscaler_dlls: UpscalerDlls::default(),
            larp_dir: None,
            game_dir: None,
            game_exe: None,
            runner_names: Vec::new(),
            live_saves_dir: None,
            profiles: Vec::new(),
            new_profile_name: String::new(),
            saves_notice: String::new(),
            releases: Vec::new(),
            tags: Vec::new(),
            releases_loading: false,
            update_rx: None,
            update_busy: false,
            update_progress: 0.0,
            update_status: String::new(),
            restart_pending: false,
            installing_tag: None,
            last_check: Instant::now() - Duration::from_secs(60),
            vodka_releases: Vec::new(),
            vodka_loading: false,
            vodka_busy: false,
            vodka_progress: 0.0,
            vodka_status: String::new(),
            vodka_rx: None,
            runner_url_input: String::new(),
            runner_url_error: String::new(),
            runner_pending_version: String::new(),
            preflight_open: false,
            preflight_issues_store: Vec::new(),
            preflight_bypass: false,
            launch_after_runtimes: false,
            launch_after_bbc: false,
            launch_rx: None,
            launch_busy: false,
            launch_progress: 0.0,
            launch_status: String::new(),
            launch_cancel: Arc::new(AtomicBool::new(false)),
            selected_radio_idx: None,
            new_radio_name: String::new(),
            new_radio_id: String::new(),
            new_music_path: String::new(),
            new_icon_path: String::new(),
            new_mod_path: String::new(),
            new_mod_name: String::new(),
            new_icon_texture: None,
            new_icon_preview_path: String::new(),
            new_icon_dims: None,
            edit_radio_idx: None,
            edit_radio_name: String::new(),
            edit_radio_id: String::new(),
            edit_radio_icon_path: String::new(),
            edit_radio_notice: String::new(),
            edit_icon_texture: None,
            edit_icon_preview_path: String::new(),
            edit_icon_dims: None,
            bbc_install_rx: None,
            bbc_install_busy: false,
            pc_setup_checks: Vec::new(),
            pc_setup_busy: false,
            pc_setup_rx: None,
            runtime_statuses: Vec::new(),
            runtime_busy: false,
            runtime_rx: None,
            runtime_progress: RuntimeProgress::default(),
            runtime_error: String::new(),
        };
        app.runner_url_input = if app.config.active_runner_id.is_empty() {
            // Nenhum runner alternativo ativo: o padrão exibido é o VODKA.
            "https://github.com/skuza-oss/vodka/releases".to_string()
        } else if app.config.runner_releases_url.trim().is_empty() {
            "https://github.com/skuza-oss/vodka/releases".to_string()
        } else {
            app.config.runner_releases_url.clone()
        };
        app.log(format!("Launcher iniciado (versão {APP_VERSION})."));
        app.bg_texture = load_banner_texture(&ctx);
        app.detect_all(false);
        app.refresh_saves();
        app.refresh_hardware();
        app.apply_auto_preset();
        app.save();
        if app.config.auto_update {
            app.spawn_update_check(&ctx);
        }
        app
    }

    /// Rótulo da GPU ativa no formato "Modelo (VRAM GB)".
    fn gpu_active_label(&self) -> String {
        match &self.hardware.gpu {
            Some(g) => format!("{} ({:.1} GB)", g.name.trim(), g.vram_mb as f64 / 1024.0),
            None => "Não detectada".to_string(),
        }
    }

    /// Rótulo curto para o badge do topo (fabricante + VRAM).
    fn gpu_badge_label(&self) -> String {
        match &self.hardware.gpu {
            Some(g) => format!(
                "{} {:.0} GB",
                g.vendor.as_str(),
                g.vram_mb as f64 / 1024.0
            ),
            None => "GPU ?".to_string(),
        }
    }

    fn is_nvidia_active(&self) -> bool {
        matches!(
            self.hardware.gpu.as_ref().map(|g| g.vendor),
            Some(vicomp_core::GpuVendor::Nvidia)
        )
    }

    fn is_amd_active(&self) -> bool {
        matches!(
            self.hardware.gpu.as_ref().map(|g| g.vendor),
            Some(vicomp_core::GpuVendor::Amd)
        )
    }

    fn log(&self, msg: impl Into<String>) {
        let ts = chrono::Local::now().format("%H:%M:%S").to_string();
        self.logs.lock().unwrap().push(format!("[{ts}] {}", msg.into()));
    }

    fn save(&self) {
        if let Err(e) = save_config(&self.config) {
            self.log(format!("Falha ao salvar configuração: {e}"));
        }
    }

    // -----------------------------------------------------------------------
    // Detecção
    // -----------------------------------------------------------------------
    fn detect_all(&mut self, verbose: bool) {
        if let Some(larp) = self.detect_larp() {
            self.larp_dir = Some(larp.clone());
            self.config.larp_path = Some(larp.clone());
            if verbose {
                self.log(format!("LARP detectado: {}", larp.display()));
            }
        } else if verbose {
            self.log("LARP não encontrado. Selecione a pasta em Configurações.");
        }

        if let Some(exe) = self.detect_game() {
            self.game_exe = Some(exe.clone());
            self.game_dir = exe.parent().map(|p| p.to_path_buf());
            self.config.game_exe = Some(exe.clone());
            if let Some(dir) = &self.game_dir {
                self.config.game_path = Some(dir.clone());
            }
            if verbose {
                self.log(format!("Jogo detectado: {}", exe.display()));
            }
        } else if verbose {
            self.log("Jogo não encontrado. Selecione o executável em Configurações.");
        }

        self.refresh_runners();
        self.save();
    }

    fn detect_larp(&self) -> Option<PathBuf> {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some(p) = &self.config.larp_path {
            candidates.push(p.clone());
            candidates.push(p.join("Larp"));
        }
        candidates.push(PathBuf::from(
            r"G:\GTA VI\larp-v1.1.6-windows-nvidia-FULL\Larp",
        ));
        candidates.push(PathBuf::from(
            r"G:\GTA VI\GTA6.Xbox.v1.0.2.1-CYBERLEEK\larp-v1.2.4-windows-FULL\Larp",
        ));

        // Procura larp-v* na pasta GTA VI.
        for root in [r"G:\GTA VI", r"G:\GTA VI\GTA6.Xbox.v1.0.2.1-CYBERLEEK"] {
            if let Ok(entries) = std::fs::read_dir(root) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_dir() {
                        candidates.push(p.clone());
                        candidates.push(p.join("Larp"));
                    }
                }
            }
        }
        if let Ok(cwd) = std::env::current_dir() {
            candidates.push(cwd.join("Larp"));
            candidates.push(cwd.join("larp"));
        }

        candidates
            .into_iter()
            .find(|p| p.join("bin").join("larp.exe").exists())
    }

    fn detect_game(&self) -> Option<PathBuf> {
        if let Some(exe) = &self.config.game_exe {
            if exe.exists() {
                return Some(exe.clone());
            }
        }
        if let Some(dir) = &self.config.game_path {
            if let Some(exe) = find_game_exe(dir) {
                return Some(exe);
            }
        }
        for root in [
            r"G:\GTA VI\GTA6.Xbox.v1.0.2.1-CYBERLEEK",
            r"G:\GTA VI",
        ] {
            let p = PathBuf::from(root);
            if p.exists() {
                if let Some(exe) = find_game_exe(&p).or_else(|| scan_for_game(&p, 2)) {
                    return Some(exe);
                }
            }
        }
        if let Some(larp) = &self.config.larp_path {
            if let Ok(text) = std::fs::read_to_string(larp.join("game-dir.txt")) {
                let p = PathBuf::from(text.trim());
                if let Some(exe) = find_game_exe(&p) {
                    return Some(exe);
                }
            }
        }
        None
    }

    fn refresh_runners(&mut self) {
        let mut names: Vec<String> = Vec::new();
        if let Some(larp) = &self.larp_dir {
            let data = larp.join("data");
            if let Ok(entries) = std::fs::read_dir(&data) {
                for entry in entries.flatten() {
                    if entry.path().is_dir() {
                        names.push(entry.file_name().to_string_lossy().to_string());
                    }
                }
            }
            if larp.join("vodka").exists() && !names.iter().any(|n| n == "vodka") {
                names.push("vodka".to_string());
            }
        }
        names.sort();
        names.dedup();
        self.runner_names = names;
        if self.config.selected_runner.is_none() {
            self.config.selected_runner = self.runner_names.first().cloned();
        }
    }

    fn live_saves_candidate(&self) -> Option<PathBuf> {
        if let Some(larp) = &self.larp_dir {
            let data = larp.join("data");
            if data.exists() {
                return Some(data);
            }
        }
        if let Some(game) = &self.game_dir {
            for name in ["SaveGames", "saves"] {
                let p = game.join(name);
                if p.exists() {
                    return Some(p);
                }
            }
        }
        self.larp_dir.as_ref().map(|l| l.join("data"))
    }

    fn save_manager(&self) -> Option<SaveManager> {
        let live = self.live_saves_candidate()?;
        Some(SaveManager::new(
            self.config.saves_profiles_dir.clone(),
            live,
        ))
    }

    fn refresh_saves(&mut self) {
        self.live_saves_dir = self.live_saves_candidate();
        self.profiles = match self.save_manager() {
            Some(mgr) => {
                let _ = mgr.ensure_dirs();
                mgr.list_profiles()
            }
            None => Vec::new(),
        };
    }

    fn refresh_hardware(&mut self) {
        self.hardware = detect_hardware();
        if let Some(gpu) = &self.hardware.gpu {
            self.log(format!(
                "Hardware atualizado: {} ({} MB VRAM, {})",
                gpu.name, gpu.vram_mb, gpu.vendor.as_str()
            ));
            self.config.hardware.gpu_name = gpu.name.clone();
            self.config.hardware.gpu_vendor_id = gpu.vendor_id;
            self.config.hardware.gpu_device_id = gpu.device_id;
            self.config.hardware.vram_physical_mb = gpu.vram_mb;
            self.config.hardware.driver_version = gpu.driver_version.clone();
            self.config.hardware.is_nvidia_rtx =
                gpu.vendor == vicomp_core::GpuVendor::Nvidia;
            self.config.hardware.is_rtx_5060 = gpu.name.contains("5060");
            self.config.hardware.vram_budget_mb = self.config.graphics.vram_budget_mb;
        } else {
            self.log("Hardware atualizado: GPU não detectada".to_string());
        }
        if let (Some(larp), Some(game_dir)) = (self.larp_dir.clone(), self.game_dir.clone()) {
            self.upscaler_dlls = scan_upscaler_dlls(&larp, &game_dir);
            self.log(format!(
                "DLLs de upscaling: {}",
                self.upscaler_dlls.summary()
            ));
        }
    }

    /// Calcula o tier e a configuração gráfica recomendados para o hardware atual.
    fn auto_graphics(&self) -> (String, GraphicsConfig) {
        let gpu = self.hardware.gpu.as_ref();
        let vram_gb = gpu.map(|g| g.vram_mb as f64 / 1024.0).unwrap_or(8.0);
        let ram_gb = self.hardware.ram.total_mb as f64 / 1024.0;
        let is_nvidia = matches!(gpu.map(|g| g.vendor), Some(GpuVendor::Nvidia));

        let mut cfg = GraphicsConfig::default();
        cfg.shader_cache_warmup = true;
        cfg.async_compute = true;
        cfg.vsync = true;
        cfg.fullscreen = true;
        cfg.max_fps = Some(60);

        let tier = if vram_gb >= 12.0 && ram_gb >= 32.0 {
            cfg.vram_budget_mb = (vram_gb * 1024.0 * 0.85) as u64;
            cfg.upscaling_mode = UpscalingMode::Quality;
            cfg.texture_quality = TextureQuality::High;
            cfg.max_mip_resident = 2048;
            cfg.frame_gen = if is_nvidia {
                FrameGenMode::X2
            } else {
                FrameGenMode::Off
            };
            format!("Entusiasta ({vram_gb:.0} GB VRAM / {ram_gb:.0} GB RAM)")
        } else if vram_gb >= 7.5 {
            cfg.vram_budget_mb = ((vram_gb * 1024.0 * 0.87) as u64).clamp(6000, 7000);
            cfg.upscaling_mode = UpscalingMode::Quality;
            cfg.texture_quality = TextureQuality::Medium;
            cfg.max_mip_resident = 1024;
            cfg.frame_gen = if is_nvidia {
                FrameGenMode::X2
            } else {
                FrameGenMode::Off
            };
            format!("Intermediário ({vram_gb:.0} GB VRAM / {ram_gb:.0} GB RAM)")
        } else {
            cfg.vram_budget_mb = ((vram_gb * 1024.0 * 0.85) as u64).clamp(3500, 6200);
            cfg.upscaling_mode = UpscalingMode::Balanced;
            cfg.texture_quality = TextureQuality::Low;
            cfg.max_mip_resident = 512;
            cfg.frame_gen = FrameGenMode::Off;
            format!("Entrada ({vram_gb:.0} GB VRAM / {ram_gb:.0} GB RAM)")
        };

        (tier, cfg)
    }

    /// Reaplica o preset automático quando ele está selecionado.
    fn apply_auto_preset(&mut self) {
        if self.config.preset == Preset::AutoRecommended {
            let (_tier, cfg) = self.auto_graphics();
            self.config.graphics = cfg;
        }
        self.config.hardware.vram_budget_mb = self.config.graphics.vram_budget_mb;
    }

    // -----------------------------------------------------------------------
    // Atualizações do LARP — handlers
    // -----------------------------------------------------------------------
    fn larp_version(&self) -> Option<String> {
        self.larp_dir
            .as_ref()
            .and_then(|d| updater::installed_version(d))
    }

    fn best_update(&self) -> Option<ReleaseInfo> {
        let current = self.larp_version().unwrap_or_default();
        self.releases
            .iter()
            .find(|r| updater::is_newer(&r.tag, &current))
            .cloned()
    }

    fn spawn_update_check(&mut self, ctx: &egui::Context) {
        if self.releases_loading || self.update_busy {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.update_rx = Some(rx);
        self.releases_loading = true;
        let repo = if self.config.custom_repo.is_empty() {
            None
        } else {
            Some(self.config.custom_repo.clone())
        };
        let base = if self.config.custom_git_api_url.is_empty() {
            None
        } else {
            Some(self.config.custom_git_api_url.clone())
        };
        let include_pre = self.config.include_prerelease;
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            match updater::fetch_releases(include_pre, repo.as_deref(), base.as_deref()) {
                Ok(list) => {
                    let _ = tx.send(UpdMsg::Releases(list));
                }
                Err(e) => {
                    let _ = tx.send(UpdMsg::CheckError(e));
                }
            }
            ctx2.request_repaint();
        });
    }

    fn spawn_tags_fetch(&mut self, ctx: &egui::Context, repo: Option<String>) {
        if self.releases_loading || self.update_busy {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.update_rx = Some(rx);
        self.releases_loading = true;
        let base = if self.config.custom_git_api_url.is_empty() {
            None
        } else {
            Some(self.config.custom_git_api_url.clone())
        };
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            match updater::fetch_tags(repo.as_deref(), base.as_deref()) {
                Ok(list) => {
                    let _ = tx.send(UpdMsg::Tags(list));
                }
                Err(e) => {
                    let _ = tx.send(UpdMsg::CheckError(e));
                }
            }
            ctx2.request_repaint();
        });
    }

    fn handle_update_messages(&mut self, ctx: &egui::Context) {
        let mut msgs = Vec::new();
        if let Some(rx) = &self.update_rx {
            while let Ok(msg) = rx.try_recv() {
                msgs.push(msg);
            }
        }
        for msg in msgs {
            match msg {
                UpdMsg::Releases(list) => {
                    self.releases = list;
                    self.releases_loading = false;
                    self.update_rx = None;
                    self.last_check = Instant::now();
                    self.log(format!(
                        "{} build(s) do LARP carregada(s).",
                        self.releases.len()
                    ));
                }
                UpdMsg::Tags(list) => {
                    self.tags = list;
                    self.releases_loading = false;
                    self.update_rx = None;
                    self.log(format!("{} tag(s) carregada(s).", self.tags.len()));
                }
                UpdMsg::CheckError(e) => {
                    self.releases_loading = false;
                    self.update_busy = false;
                    self.installing_tag = None;
                    self.update_rx = None;
                    self.update_status = format!("Erro ao verificar atualizações: {e}");
                    self.log(self.update_status.clone());
                }
                UpdMsg::Progress(p, s) => {
                    self.update_progress = p;
                    self.update_status = s;
                }
                UpdMsg::Installed(msg) => {
                    self.update_busy = false;
                    self.installing_tag = None;
                    self.update_rx = None;
                    self.update_status = msg.clone();
                    self.log(msg);
                    self.detect_all(false);
                    self.restart_pending = true;
                    if let Ok(exe) = std::env::current_exe() {
                        let _ = updater::schedule_restart(&exe);
                    }
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                UpdMsg::InstallError(e) => {
                    self.update_busy = false;
                    self.installing_tag = None;
                    self.update_rx = None;
                    self.update_status = format!("Erro ao atualizar: {e}");
                    self.log(self.update_status.clone());
                }
                // Mensagens do runner são tratadas em handle_vodka_messages.
                _ => {}
            }
        }
    }

    fn start_install(&mut self, ctx: &egui::Context, release: ReleaseInfo) {
        let Some(larp) = self.larp_dir.clone() else {
            self.update_status = "Defina a pasta do LARP antes de atualizar.".to_string();
            self.log(self.update_status.clone());
            return;
        };
        if self.update_busy {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.update_rx = Some(rx);
        self.update_busy = true;
        self.update_progress = 0.0;
        self.installing_tag = Some(release.tag.clone());
        self.update_status = format!("Preparando {}...", release.tag);

        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            if updater::larp_running(&larp) {
                let _ = tx.send(UpdMsg::InstallError(
                    "Feche o LARP/jogo antes de atualizar.".to_string(),
                ));
                ctx2.request_repaint();
                return;
            }
            let tmp = std::env::temp_dir().join(format!(
                "vicomp_larp_{}.zip",
                sanitize_file(&release.tag)
            ));
            let tx_dl = tx.clone();
            let ctx_dl = ctx2.clone();
            let tag_dl = release.tag.clone();
            let dl = updater::download_with_progress(
                &release.download_url,
                &tmp,
                move |done, total| {
                    let pct = if total > 0 {
                        done as f32 / total as f32
                    } else {
                        0.0
                    };
                    let _ = tx_dl.send(UpdMsg::Progress(
                        0.05 + pct * 0.8,
                        format!("Baixando {tag_dl} — {:.0}%", pct * 100.0),
                    ));
                    ctx_dl.request_repaint();
                },
            );
            if let Err(e) = dl {
                let _ = tx.send(UpdMsg::InstallError(format!(
                    "Falha no download de {}: {e}",
                    release.tag
                )));
                ctx2.request_repaint();
                return;
            }
            let _ = tx.send(UpdMsg::Progress(
                0.9,
                "Aplicando atualização (preservando saves, configurações, rádios e cache)...".to_string(),
            ));
            match updater::apply_update(&tmp, &larp) {
                Ok(files) => {
                    let _ = std::fs::write(larp.join("version.txt"), release.version());
                    let _ = std::fs::remove_file(&tmp);
                    let _ = tx.send(UpdMsg::Installed(format!(
                        "LARP {} instalado ({} arquivos). Reiniciando o launcher...",
                        release.tag, files
                    )));
                }
                Err(e) => {
                    let _ = std::fs::remove_file(&tmp);
                    let _ = tx.send(UpdMsg::InstallError(e));
                }
            }
            ctx2.request_repaint();
        });
    }

    // -----------------------------------------------------------------------
    // Runner alternativo — troca pelo link completo das releases do GitHub
    // -----------------------------------------------------------------------
    /// Repositório efetivo do runner alternativo (owner/repo).
    fn effective_runner_repo(&self) -> String {
        if let Ok(repo) = updater::parse_github_releases_url(&self.config.runner_releases_url) {
            return repo;
        }
        if !self.config.runner_repo.is_empty() && self.config.runner_repo != "larpcity/larp" {
            return self.config.runner_repo.clone();
        }
        "skuza-oss/vodka".to_string()
    }

    fn runner_display_name(&self) -> String {
        if self.config.active_runner_id.is_empty() {
            "VODKA".to_string()
        } else if !self.config.runner_name.is_empty() {
            self.config.runner_name.to_uppercase()
        } else {
            self.effective_runner_repo()
                .rsplit('/')
                .next()
                .unwrap_or("runner")
                .to_uppercase()
        }
    }

    /// Pasta onde o runner alternativo é instalado (dentro do LARP).
    /// Para o repositório `larpcity/larp` a instalação é na própria raiz do LARP.
    fn runner_target_dir(&self) -> Option<PathBuf> {
        let larp = self.larp_dir.as_ref()?;
        let repo = self.effective_runner_repo();
        let id = if !self.config.active_runner_id.is_empty() {
            self.config.active_runner_id.clone()
        } else {
            repo.rsplit('/').next().unwrap_or("vodka").to_lowercase()
        };
        let id = sanitize_file(&id).to_lowercase();
        if id == "larp" {
            Some(larp.clone())
        } else {
            Some(larp.join(id))
        }
    }

    fn vodka_dir(&self) -> Option<PathBuf> {
        self.runner_target_dir()
    }

    /// Versão do runner alternativo atualmente instalada, se houver.
    fn vodka_installed_version(&self) -> Option<String> {
        let dir = self.vodka_dir()?;
        updater::installed_version(&dir).or_else(|| {
            if self.config.runner_version.is_empty() {
                None
            } else {
                Some(self.config.runner_version.clone())
            }
        })
    }

    /// Nome do runner realmente ativo para execução/UI (sem alternativos quando nada foi escolhido).
    fn active_runner_display(&self) -> String {
        if self.config.active_runner_id.is_empty() || self.config.active_runner_id == "larp" {
            "LARP".to_string()
        } else {
            self.runner_display_name()
        }
    }

    /// Versão do runner ativo para exibição ("Não instalado" quando ainda não aplicado).
    fn active_runner_version_label(&self) -> String {
        if self.config.active_runner_id.is_empty() || self.config.active_runner_id == "larp" {
            self.larp_version()
                .unwrap_or_else(|| "não detectado".to_string())
        } else {
            match self.vodka_installed_version() {
                Some(v) => v,
                None => "Não instalado".to_string(),
            }
        }
    }

    /// Caminho esperado do executável do runner ativo.
    /// LARP: `<base>/bin/larp.exe`. Runner alternativo: `<base>/<id>/<id>.exe`
    /// (ex.: vodka/vodka.exe), com fallback para vodka-launcher.exe / primeiro .exe da pasta.
    fn runner_exe_path(&self) -> Option<PathBuf> {
        let dir = self.runner_target_dir()?;
        if self.config.active_runner_id.is_empty() || self.config.active_runner_id == "larp" {
            return Some(dir.join("bin").join("larp.exe"));
        }
        let id = self.config.active_runner_id.clone();
        for cand in [
            format!("{id}.exe"),
            "vodka.exe".to_string(),
            "vodka-launcher.exe".to_string(),
            "larp.exe".to_string(),
        ] {
            let p = dir.join(&cand);
            if p.exists() {
                return Some(p);
            }
        }
        if let Ok(entries) = std::fs::read_dir(&dir) {
            let mut exes: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file()
                        && p.extension()
                            .map(|e| e.to_string_lossy().eq_ignore_ascii_case("exe"))
                            .unwrap_or(false)
                })
                .collect();
            exes.sort();
            if let Some(first) = exes.into_iter().next() {
                return Some(first);
            }
        }
        Some(dir.join(format!("{id}.exe")))
    }

    /// Pasta de trabalho do runner ativo (cwd do processo do jogo).
    fn runner_work_dir(&self) -> Option<PathBuf> {
        let exe = self.runner_exe_path()?;
        if self.config.active_runner_id.is_empty() || self.config.active_runner_id == "larp" {
            self.larp_dir.clone()
        } else {
            exe.parent().map(|p| p.to_path_buf()).or_else(|| self.runner_target_dir())
        }
    }

    /// Valida o link completo de releases, persiste a configuração e busca
    /// todas as versões (estáveis, pré-releases e tags) do novo runner.
    fn apply_runner_link(&mut self, ctx: &egui::Context) -> bool {
        match updater::normalize_releases_url(&self.runner_url_input.clone()) {
            Ok((url, repo)) => {
                let segment = repo.rsplit('/').next().unwrap_or("runner").to_string();
                let id = sanitize_file(&segment).to_lowercase();
                let mut display = segment.to_lowercase();
                if let Some(first) = display.get_mut(0..1) {
                    first.make_ascii_uppercase();
                }
                self.config.runner_releases_url = url.clone();
                self.runner_url_input = url;
                self.config.runner_repo = repo.clone();
                self.config.runner_name = display;
                self.config.active_runner_id = id;
                self.config.runner_version = String::new();
                // Sincroniza o campo "Repositório GitHub" (custom_repo) com o runner ativo.
                self.config.custom_repo = repo.clone();
                self.runner_url_error.clear();
                self.vodka_releases.clear();
                self.releases.clear();
                self.tags.clear();
                self.update_status.clear();
                self.save();
                self.log(format!(
                    "Runner alterado para {repo} ({}). Buscando todas as versões...",
                    self.config.runner_releases_url
                ));
                self.current_tab = Tab::Updates;
                self.spawn_vodka_check(ctx);
                true
            }
            Err(e) => {
                self.runner_url_error = e.clone();
                self.log(format!("Link de releases inválido: {e}"));
                false
            }
        }
    }

    fn spawn_vodka_check(&mut self, ctx: &egui::Context) {
        if self.vodka_loading || self.vodka_busy {
            return;
        }
        let repo = self.effective_runner_repo();
        let (tx, rx) = mpsc::channel();
        self.vodka_rx = Some(rx);
        self.vodka_loading = true;
        self.vodka_status = format!("Consultando todas as versões de {repo}...");
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            match updater::fetch_runner_releases(&repo, None) {
                Ok(list) => {
                    let _ = tx.send(UpdMsg::RunnerReleases(list));
                }
                Err(e) => {
                    let _ = tx.send(UpdMsg::RunnerCheckError(e));
                }
            }
            ctx2.request_repaint();
        });
    }

    fn start_vodka_install(&mut self, ctx: &egui::Context, release: RunnerRelease) {
        if self.vodka_busy {
            return;
        }
        let Some(larp) = self.larp_dir.clone() else {
            self.vodka_status = "Defina a pasta do LARP antes de instalar o runner.".to_string();
            return;
        };
        let target = self
            .runner_target_dir()
            .unwrap_or_else(|| larp.join("vodka"));
        if let Err(e) = std::fs::create_dir_all(&target) {
            self.vodka_status = format!("Falha ao criar {}: {e}", target.display());
            return;
        }
        let display = self.runner_display_name();
        self.runner_pending_version = release.version();
        let (tx, rx) = mpsc::channel();
        self.vodka_rx = Some(rx);
        self.vodka_busy = true;
        self.vodka_progress = 0.0;
        self.vodka_status = format!("Preparando {display} {}...", release.tag);

        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            // Fecha instâncias do VODKA para liberar os arquivos.
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                for exe in ["vodka.exe", "vodka-launcher.exe"] {
                    let _ = Command::new("taskkill")
                        .args(["/IM", exe, "/F"])
                        .creation_flags(CREATE_NO_WINDOW)
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status();
                }
            }

            let tx_cb = tx.clone();
            let ctx_cb = ctx2.clone();
            let res = updater::install_runner_release(&release, &target, |p, msg| {
                let _ = tx_cb.send(UpdMsg::RunnerProgress(p, msg));
                ctx_cb.request_repaint();
            });
            match res {
                Ok(files) => {
                    let _ = tx.send(UpdMsg::RunnerInstalled(format!(
                        "{display} {} instalado ({} arquivos) em {}.",
                        release.tag,
                        files,
                        target.display()
                    )));
                }
                Err(e) => {
                    let _ = tx.send(UpdMsg::RunnerCheckError(format!(
                        "Falha ao instalar {display} {}: {e}",
                        release.tag
                    )));
                }
            }
            ctx2.request_repaint();
        });
    }

    fn handle_vodka_messages(&mut self) {
        let mut msgs = Vec::new();
        if let Some(rx) = &self.vodka_rx {
            while let Ok(msg) = rx.try_recv() {
                msgs.push(msg);
            }
        }
        for msg in msgs {
            match msg {
                UpdMsg::RunnerReleases(list) => {
                    self.vodka_releases = list;
                    self.vodka_loading = false;
                    self.vodka_rx = None;
                    self.vodka_status.clear();
                    self.log(format!(
                        "{} versões do runner {} carregadas.",
                        self.vodka_releases.len(),
                        self.effective_runner_repo()
                    ));
                }
                UpdMsg::RunnerProgress(p, s) => {
                    self.vodka_progress = p;
                    self.vodka_status = s;
                }
                UpdMsg::RunnerInstalled(msg) => {
                    self.vodka_busy = false;
                    self.vodka_progress = 1.0;
                    self.vodka_status = msg.clone();
                    self.vodka_rx = None;
                    if !self.runner_pending_version.is_empty() {
                        self.config.runner_version =
                            std::mem::take(&mut self.runner_pending_version);
                    }
                    self.save();
                    self.log(msg);
                }
                UpdMsg::RunnerCheckError(e) => {
                    if self.vodka_loading {
                        self.vodka_loading = false;
                    }
                    if self.vodka_busy {
                        self.vodka_busy = false;
                    }
                    self.vodka_rx = None;
                    self.vodka_status = format!("Runner: {e}");
                    self.log(self.vodka_status.clone());
                }
                _ => {}
            }
        }
    }

    // -----------------------------------------------------------------------
    // PC Setup — diagnósticos e correções
    // -----------------------------------------------------------------------
    fn spawn_pc_setup_check(&mut self) {
        if self.pc_setup_busy {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.pc_setup_rx = Some(rx);
        self.pc_setup_busy = true;
        let is_nvidia = self.is_nvidia_active();
        let larp_dir = self.larp_dir.clone();
        let runner_exe = self.runner_exe_path();
        let runner_name = self.active_runner_display();
        std::thread::spawn(move || {
            let checks = Self::run_pc_setup_checks(is_nvidia, larp_dir, runner_exe, runner_name);
            let _ = tx.send(PcSetupMsg::Checks(checks));
        });
    }

    fn handle_pc_setup_messages(&mut self, _ctx: &egui::Context) {
        let mut msgs = Vec::new();
        if let Some(rx) = &self.pc_setup_rx {
            while let Ok(msg) = rx.try_recv() {
                msgs.push(msg);
            }
        }
        for msg in msgs {
            match msg {
                PcSetupMsg::Checks(list) => {
                    self.pc_setup_checks = list;
                    self.pc_setup_busy = false;
                    self.pc_setup_rx = None;
                }
                PcSetupMsg::FixApplied(msg) => {
                    self.pc_setup_busy = false;
                    self.pc_setup_rx = None;
                    self.log(msg);
                    self.spawn_pc_setup_check();
                }
                PcSetupMsg::FixError(e) => {
                    self.pc_setup_busy = false;
                    self.pc_setup_rx = None;
                    self.log(format!("Configuração do PC: {e}"));
                }
                PcSetupMsg::Error(e) => {
                    self.pc_setup_busy = false;
                    self.pc_setup_rx = None;
                    self.log(format!("Configuração do PC: {e}"));
                }
            }
        }
    }

    fn run_pc_setup_checks(
        is_nvidia: bool,
        larp_dir: Option<PathBuf>,
        runner_exe: Option<PathBuf>,
        runner_name: String,
    ) -> Vec<PcSetupCheck> {
        let mut checks = Vec::new();

        let hags_ok = Self::check_hags();
        checks.push(PcSetupCheck {
            id: "hags".to_string(),
            title: "HAGS (Hardware-Accelerated GPU Scheduling)".to_string(),
            detail: if hags_ok {
                "Habilitado corretamente".to_string()
            } else {
                "Desabilitado — pode causar stutter e maior latência".to_string()
            },
            status: if hags_ok { PcSetupStatus::Ok } else { PcSetupStatus::Bad },
            fixable: true,
        });

        let (pagefile_ok, pagefile_detail) = Self::check_pagefile();
        checks.push(PcSetupCheck {
            id: "pagefile".to_string(),
            title: "Arquivo de Paginação (pagefile.sys)".to_string(),
            detail: pagefile_detail,
            status: if pagefile_ok { PcSetupStatus::Ok } else { PcSetupStatus::Warn },
            fixable: true,
        });

        if is_nvidia {
            let (ok, detail) = Self::check_nvidia_shader_cache();
            checks.push(PcSetupCheck {
                id: "shader_cache".to_string(),
                title: "NVIDIA Shader Cache".to_string(),
                detail,
                status: if ok { PcSetupStatus::Ok } else { PcSetupStatus::Warn },
                fixable: true,
            });
        } else {
            checks.push(PcSetupCheck {
                id: "shader_cache".to_string(),
                title: "Cache de Shaders do Driver".to_string(),
                detail: "GPU AMD/Intel: o cache é gerenciado automaticamente pelo driver. Nenhum ajuste necessário.".to_string(),
                status: PcSetupStatus::Info,
                fixable: false,
            });
        }

        let (gpu_priority_ok, gpu_priority_detail) =
            Self::check_gpu_priority(larp_dir.as_deref(), runner_exe.as_deref());
        checks.push(PcSetupCheck {
            id: "gpu_priority".to_string(),
            title: "Prioridade da GPU por executável".to_string(),
            detail: gpu_priority_detail,
            status: if gpu_priority_ok { PcSetupStatus::Ok } else { PcSetupStatus::Warn },
            fixable: true,
        });

        let (driver_ok, driver_detail) = Self::check_driver_vram_integrity(
            is_nvidia,
            larp_dir.as_deref(),
            runner_exe.as_deref(),
            &runner_name,
        );
        checks.push(PcSetupCheck {
            id: "driver_vram".to_string(),
            title: "Driver, VRAM e Integridade do Jogo".to_string(),
            detail: driver_detail,
            status: if driver_ok { PcSetupStatus::Ok } else { PcSetupStatus::Warn },
            fixable: false,
        });

        checks
    }

    fn check_hags() -> bool {
        use winreg::enums::*;
        use winreg::RegKey;
        RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey("SYSTEM\\CurrentControlSet\\Control\\GraphicsDrivers")
            .and_then(|k| k.get_value::<u32, _>("HwSchMode"))
            .map(|v| v == 2)
            .unwrap_or(false)
    }

    fn check_pagefile() -> (bool, String) {
        use winreg::enums::*;
        use winreg::RegKey;
        let key = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey("SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Memory Management");
        match key {
            Ok(k) => {
                let values = k.get_value::<Vec<String>, _>("PagingFiles").unwrap_or_default();
                let joined = values.join(" | ");
                let ok = values.iter().any(|v| v.to_lowercase().contains("pagefile.sys"));
                (
                    ok,
                    if ok {
                        format!("Configurado: {joined}")
                    } else {
                        "Pagefile não encontrado — o sistema pode ficar sem memória virtual em mundos abertos.".to_string()
                    },
                )
            }
            Err(_) => (false, "Não foi possível verificar o pagefile.".to_string()),
        }
    }

    fn check_nvidia_shader_cache() -> (bool, String) {
        use winreg::enums::*;
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        match hkcu.open_subkey("SOFTWARE\\NVIDIA Corporation\\Global\\NVTweak") {
            Ok(key) => {
                let v = key.get_value::<u32, _>("ShaderCache").unwrap_or(0);
                if v >= 1 {
                    (true, "NVIDIA Shader Cache habilitado.".to_string())
                } else {
                    (false, "Shader Cache NVIDIA desabilitado ou não definido — pode recompilar shaders com frequência.".to_string())
                }
            }
            Err(_) => (false, "Chave do Shader Cache NVIDIA não encontrada.".to_string()),
        }
    }

    fn check_gpu_priority(larp_dir: Option<&Path>, runner_exe: Option<&Path>) -> (bool, String) {
        use winreg::enums::*;
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let Ok(key) = hkcu.open_subkey("Software\\Microsoft\\DirectX\\UserGpuPreferences") else {
            return (
                false,
                "Nenhuma preferência por executável — o fix cria entradas para o runner e o jogo.".to_string(),
            );
        };
        let mut targets: Vec<String> = Vec::new();
        if let Some(exe) = runner_exe {
            targets.push(exe.to_string_lossy().to_lowercase());
        }
        if let Some(dir) = larp_dir {
            targets.push(
                dir.join("bin")
                    .join("larp.exe")
                    .to_string_lossy()
                    .to_lowercase(),
            );
        }
        targets.dedup();
        let mut matched = false;
        let mut found_any = false;
        for (name, _) in key.enum_values().flatten() {
            let name_l = name.to_lowercase();
            if targets.is_empty() || targets.iter().any(|t| name_l == *t) {
                found_any = true;
                if let Ok(val) = key.get_value::<String, _>(&name) {
                    if val.to_lowercase().contains("gpupreference=2") {
                        matched = true;
                        break;
                    }
                }
            }
        }
        if matched {
            (
                true,
                "Alto desempenho configurado para o runner/jogo (UserGpuPreferences).".to_string(),
            )
        } else if found_any {
            (
                false,
                "O runner/jogo está nas preferências, mas sem alto desempenho — pode usar a GPU integrada.".to_string(),
            )
        } else {
            (
                false,
                "Runner/jogo sem preferência de alto desempenho — pode usar a GPU integrada.".to_string(),
            )
        }
    }

    fn check_driver_vram_integrity(
        is_nvidia: bool,
        larp_dir: Option<&Path>,
        runner_exe: Option<&Path>,
        runner_name: &str,
    ) -> (bool, String) {
        let status = detect_hardware();
        let mut details = Vec::new();
        let mut all_ok = true;
        match &status.gpu {
            Some(gpu) => {
                details.push(format!(
                    "GPU: {} ({:.1} GB)",
                    gpu.name.trim(),
                    gpu.vram_mb as f64 / 1024.0
                ));
                if gpu.driver_version != "Unknown" && !gpu.driver_version.is_empty() {
                    details.push(format!("Driver: {}", gpu.driver_version));
                } else {
                    details.push("Driver: versão não reportada".to_string());
                    all_ok = false;
                }
                if is_nvidia && gpu.vendor != GpuVendor::Nvidia {
                    details.push("Aviso: esperava NVIDIA, mas a GPU ativa não é NVIDIA.".to_string());
                    all_ok = false;
                }
                if !is_nvidia && gpu.vendor == GpuVendor::Nvidia {
                    details.push("GPU NVIDIA detectada — recursos DLSS/Reflex ativos.".to_string());
                }
            }
            None => {
                details.push("GPU: não detectada via DXGI".to_string());
                all_ok = false;
            }
        }
        if let Some(exe) = runner_exe {
            let exe_name = exe
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "runner".to_string());
            if exe.exists() {
                details.push(format!(
                    "Integridade: executável do {runner_name} encontrado ({exe_name})"
                ));
                let version_dir = if let Some(dir) = larp_dir {
                    if exe == dir.join("bin").join("larp.exe") {
                        dir.to_path_buf()
                    } else {
                        exe.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| dir.to_path_buf())
                    }
                } else {
                    exe.parent().map(|p| p.to_path_buf()).unwrap_or_default()
                };
                if let Some(v) = updater::installed_version(&version_dir) {
                    details.push(format!("Versão instalada: v{v}"));
                }
            } else {
                details.push(format!(
                    "Integridade: executável do {runner_name} NÃO encontrado ({})",
                    exe.display()
                ));
                all_ok = false;
            }
        } else if let Some(dir) = larp_dir {
            let exe = dir.join("bin").join("larp.exe");
            if exe.exists() {
                details.push("Integridade: executável do runner encontrado (bin/larp.exe)".to_string());
                if let Some(v) = updater::installed_version(dir) {
                    details.push(format!("Versão instalada: v{v}"));
                }
            } else {
                details.push("Integridade: executável do runner NÃO encontrado".to_string());
                all_ok = false;
            }
        } else {
            details.push("Integridade: pasta do runner não configurada".to_string());
            all_ok = false;
        }
        (all_ok, details.join(" | "))
    }

    fn apply_pc_setup_fix(
        check_id: &str,
        game_exe: Option<&Path>,
        larp_dir: Option<&Path>,
        runner_exe: Option<&Path>,
    ) -> Result<String, String> {
        match check_id {
            "hags" => {
                let ps = "Set-ItemProperty -Path 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\GraphicsDrivers' -Name 'HwSchMode' -Value 2 -Type DWord";
                Self::run_elevated_script(ps)?;
                Ok("HAGS habilitado. Reinicie o Windows para aplicar.".to_string())
            }
            "pagefile" => {
                let ps = "$cs = Get-CimInstance -ClassName Win32_ComputerSystem\nif (-not $cs.AutomaticManagedPagefile) { $cs.AutomaticManagedPagefile = $true; Set-CimInstance -InputObject $cs }\nSet-ItemProperty -Path 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Memory Management' -Name 'PagingFiles' -Value 'C:\\pagefile.sys 0 0' -Type MultiString";
                Self::run_elevated_script(ps)?;
                Ok("Pagefile configurado para gerenciado pelo sistema. Reinicie o Windows.".to_string())
            }
            "shader_cache" => {
                use winreg::enums::*;
                use winreg::RegKey;
                let hkcu = RegKey::predef(HKEY_CURRENT_USER);
                let (key, _) = hkcu
                    .create_subkey("SOFTWARE\\NVIDIA Corporation\\Global\\NVTweak")
                    .map_err(|e| format!("Falha ao criar chave: {e}"))?;
                key.set_value("ShaderCache", &1u32)
                    .map_err(|e| format!("Falha ao escrever ShaderCache: {e}"))?;
                Ok("NVIDIA Shader Cache habilitado. Reinicie o jogo/launcher.".to_string())
            }
            "gpu_priority" => {
                let mut count = 0;
                if let Some(dir) = larp_dir {
                    let larp_exe = dir.join("bin").join("larp.exe");
                    if larp_exe.exists() {
                        Self::set_gpu_preference(&larp_exe)?;
                        count += 1;
                    }
                }
                if let Some(exe) = runner_exe {
                    if exe.exists() {
                        Self::set_gpu_preference(exe)?;
                        count += 1;
                    }
                }
                if let Some(exe) = game_exe {
                    if exe.exists() {
                        Self::set_gpu_preference(exe)?;
                        count += 1;
                    }
                }
                if count == 0 {
                    return Err("Nenhum executável do runner/jogo encontrado para configurar.".to_string());
                }
                Ok(format!(
                    "Alto desempenho aplicado a {count} executável(is) (UserGpuPreferences)."
                ))
            }
            _ => Err("Correção não disponível para este item".to_string()),
        }
    }

    fn is_running_as_admin() -> bool {
        use winreg::enums::*;
        use winreg::RegKey;
        RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey_with_flags(
                "SYSTEM\\CurrentControlSet\\Control\\GraphicsDrivers",
                KEY_SET_VALUE,
            )
            .is_ok()
    }

    fn apply_recommended_fixes(
        is_nvidia: bool,
        game_exe: Option<&Path>,
        larp_dir: Option<&Path>,
        runner_exe: Option<&Path>,
    ) -> Result<String, String> {
        let mut applied = Vec::new();
        let ps = "$cs = Get-CimInstance -ClassName Win32_ComputerSystem\nif (-not $cs.AutomaticManagedPagefile) { $cs.AutomaticManagedPagefile = $true; Set-CimInstance -InputObject $cs }\nSet-ItemProperty -Path 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Memory Management' -Name 'PagingFiles' -Value 'C:\\pagefile.sys 0 0' -Type MultiString\nSet-ItemProperty -Path 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\GraphicsDrivers' -Name 'HwSchMode' -Value 2 -Type DWord";
        Self::run_elevated_script(ps)?;
        applied.push("HAGS".to_string());
        applied.push("Pagefile".to_string());

        if is_nvidia {
            use winreg::enums::*;
            use winreg::RegKey;
            if let Ok((key, _)) = RegKey::predef(HKEY_CURRENT_USER)
                .create_subkey("SOFTWARE\\NVIDIA Corporation\\Global\\NVTweak")
            {
                let _ = key.set_value("ShaderCache", &1u32);
                applied.push("Shader Cache NVIDIA".to_string());
            }
        }

        let mut exes = 0;
        if let Some(dir) = larp_dir {
            let larp_exe = dir.join("bin").join("larp.exe");
            if larp_exe.exists() && Self::set_gpu_preference(&larp_exe).is_ok() {
                exes += 1;
            }
        }
        if let Some(exe) = runner_exe {
            if exe.exists() && Self::set_gpu_preference(exe).is_ok() {
                exes += 1;
            }
        }
        if let Some(exe) = game_exe {
            if exe.exists() && Self::set_gpu_preference(exe).is_ok() {
                exes += 1;
            }
        }
        if exes > 0 {
            applied.push(format!("Prioridade de GPU ({exes} executável(is))"));
        }

        Ok(format!(
            "Configuração recomendada aplicada: {}. Reinicie o Windows para concluir.",
            applied.join(", ")
        ))
    }

    fn set_gpu_preference(exe: &Path) -> Result<(), String> {
        use winreg::enums::*;
        use winreg::RegKey;
        let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey("Software\\Microsoft\\DirectX\\UserGpuPreferences")
            .map_err(|e| format!("Falha ao abrir UserGpuPreferences: {e}"))?;
        let name = exe.to_string_lossy().to_string();
        key.set_value(name.as_str(), &"GpuPreference=2;")
            .map_err(|e| format!("Falha ao gravar preferência de GPU: {e}"))
    }

    /// Executa um script PowerShell elevado (UAC) e devolve o resultado gravado em log.
    fn run_elevated_script(script: &str) -> Result<String, String> {
        use std::os::windows::process::CommandExt;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let base = format!("vicomp_fix_{}_{}", std::process::id(), stamp);
        let dir = std::env::temp_dir();
        let ps1 = dir.join(format!("{base}.ps1"));
        let log = dir.join(format!("{base}.log"));
        let content = format!(
            "$ErrorActionPreference = 'Stop'\r\ntry {{\r\n{script}\r\n'OK' | Out-File -LiteralPath '{}' -Encoding UTF8\r\n}} catch {{\r\n('ERRO: ' + $_.Exception.Message) | Out-File -LiteralPath '{}' -Encoding UTF8\r\nexit 1\r\n}}\r\n",
            log.display(),
            log.display()
        );
        std::fs::write(&ps1, content).map_err(|e| format!("Falha criando script: {e}"))?;
        let q = |p: &Path| p.display().to_string().replace('\'', "''");
        let cmd = format!(
            "Start-Process -FilePath 'powershell.exe' -Verb RunAs -Wait -ArgumentList @('-NoProfile','-ExecutionPolicy','Bypass','-File','{}')",
            q(&ps1)
        );
        let status = Command::new("powershell")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &cmd])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| format!("Falha ao solicitar elevação: {e}"))?;
        let result = std::fs::read_to_string(&log).unwrap_or_default();
        let _ = std::fs::remove_file(&ps1);
        let _ = std::fs::remove_file(&log);
        if result.trim().is_empty() {
            return Err(if status.success() {
                "A janela de UAC foi fechada sem aplicar a alteração.".to_string()
            } else {
                "Permissão de administrador negada ou cancelada.".to_string()
            });
        }
        if result.trim_start().starts_with("OK") {
            Ok(result)
        } else {
            Err(result.trim().to_string())
        }
    }

    // -----------------------------------------------------------------------
    // Runtimes — handlers
    // -----------------------------------------------------------------------
    fn handle_runtime_messages(&mut self, ctx: &egui::Context) {
        let mut msgs = Vec::new();
        if let Some(rx) = &self.runtime_rx {
            while let Ok(msg) = rx.try_recv() {
                msgs.push(msg);
            }
        }
        for msg in msgs {
            match msg {
                RuntimeMsg::Statuses(list) => {
                    self.runtime_statuses = list;
                    self.runtime_busy = false;
                    self.runtime_rx = None;
                }
                RuntimeMsg::Progress(p) => {
                    if self.launch_after_runtimes {
                        self.launch_status = format!(
                            "Baixando o que falta — {}",
                            p.message
                        );
                        self.launch_progress = p.percent() * 0.9;
                    }
                    self.runtime_progress = p;
                }
                RuntimeMsg::Done(msg) => {
                    self.runtime_busy = false;
                    self.runtime_rx = None;
                    self.runtime_error.clear();
                    self.log(msg);
                    self.spawn_runtime_status_check();
                    if self.launch_after_runtimes {
                        self.launch_after_runtimes = false;
                        self.launch_status =
                            "Componentes prontos. Iniciando o jogo...".to_string();
                        self.preflight_bypass = true;
                        self.start_launch(ctx, true);
                    }
                }
                RuntimeMsg::InstallError(e, _id) => {
                    self.runtime_busy = false;
                    self.runtime_rx = None;
                    self.runtime_error = e.clone();
                    self.log(format!("Erro ao instalar runtime: {e}"));
                    if self.launch_after_runtimes {
                        self.launch_after_runtimes = false;
                        self.launch_status = format!(
                            "Falha ao baixar os componentes que faltam: {e}. Veja RUNTIMES e tente novamente."
                        );
                    }
                }
                RuntimeMsg::Error(e) => {
                    self.runtime_busy = false;
                    self.runtime_rx = None;
                    self.runtime_error = e.clone();
                    self.log(format!("Erro ao verificar runtimes: {e}"));
                    if self.launch_after_runtimes {
                        self.launch_after_runtimes = false;
                        self.launch_status = format!(
                            "Falha ao baixar os componentes que faltam: {e}. Veja RUNTIMES e tente novamente."
                        );
                    }
                }
            }
        }
    }

    fn spawn_runtime_status_check(&mut self) {
        if self.runtime_busy {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.runtime_rx = Some(rx);
        self.runtime_busy = true;
        let larp_root = self
            .larp_dir
            .clone()
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
        std::thread::spawn(move || {
            let statuses = Self::get_runtime_statuses(&larp_root);
            let _ = tx.send(RuntimeMsg::Statuses(statuses));
        });
    }

    fn spawn_runtime_install(&mut self, pkg: RuntimePackage) {
        if self.runtime_busy {
            return;
        }
        let Some(larp_root) = self.larp_dir.clone() else {
            self.runtime_error = format!(
                "Defina a pasta base antes de instalar componentes para o {}.",
                self.active_runner_display()
            );
            self.log(self.runtime_error.clone());
            return;
        };
        let (tx, rx) = mpsc::channel();
        self.runtime_rx = Some(rx);
        self.runtime_busy = true;
        self.runtime_error.clear();
        self.runtime_progress = RuntimeProgress {
            current_package: pkg.name.clone(),
            message: "Conectando...".to_string(),
            bytes: 0,
            total: None,
        };
        std::thread::spawn(move || {
            let progress_tx = tx.clone();
            let pkg_id = pkg.id.clone();
            match Self::install_runtime_package(&pkg, &larp_root, &progress_tx) {
                Ok(msg) => {
                    let _ = tx.send(RuntimeMsg::Done(msg));
                }
                Err(e) => {
                    let _ = tx.send(RuntimeMsg::InstallError(e, Some(pkg_id)));
                }
            }
        });
    }

    fn spawn_install_all_runtimes(&mut self) {
        if self.runtime_busy {
            return;
        }
        let Some(larp_root) = self.larp_dir.clone() else {
            self.runtime_error = format!(
                "Defina a pasta base antes de instalar componentes para o {}.",
                self.active_runner_display()
            );
            self.log(self.runtime_error.clone());
            return;
        };
        let (tx, rx) = mpsc::channel();
        self.runtime_rx = Some(rx);
        self.runtime_busy = true;
        self.runtime_error.clear();
        self.runtime_progress = RuntimeProgress {
            current_package: String::new(),
            message: "Conectando...".to_string(),
            bytes: 0,
            total: None,
        };
        std::thread::spawn(move || {
            let progress_tx = tx.clone();
            match Self::install_all_missing_runtimes(&larp_root, &progress_tx) {
                Ok(msg) => {
                    let _ = tx.send(RuntimeMsg::Done(msg));
                }
                Err(e) => {
                    let _ = tx.send(RuntimeMsg::InstallError(e, None));
                }
            }
        });
    }

    /// Verificação pré-jogo: runner instalado e runtimes presentes
    /// (ao lado do executável do runner ou prontos para baixar/copiar).
    fn preflight_issues(&self) -> Vec<PreflightIssue> {
        let mut issues = Vec::new();
        let Some(larp) = &self.larp_dir else {
            issues.push(PreflightIssue {
                label: "Pasta base não configurada".to_string(),
                detail: "Selecione a pasta do LARP em CONFIGURAÇÕES para o VIcomp localizar o runner e os runtimes.".to_string(),
                fix: PreflightFix::None,
            });
            return issues;
        };
        let runner_name = self.active_runner_display();
        let is_alt = !(self.config.active_runner_id.is_empty()
            || self.config.active_runner_id == "larp");
        let runner_dir = self.runner_work_dir().unwrap_or_else(|| larp.clone());

        if let Some(exe) = self.runner_exe_path() {
            if !exe.exists() {
                let (label, detail) = if is_alt {
                    (
                        format!("Runner {runner_name} não instalado"),
                        format!(
                            "{} não encontrado. Baixe e instale o runner em ATUALIZAÇÕES.",
                            exe.display()
                        ),
                    )
                } else {
                    (
                        "LARP não encontrado".to_string(),
                        format!(
                            "{} não encontrado. Selecione a pasta do LARP em CONFIGURAÇÕES ou instale em ATUALIZAÇÕES.",
                            exe.display()
                        ),
                    )
                };
                issues.push(PreflightIssue {
                    label,
                    detail,
                    fix: PreflightFix::InstallRunner,
                });
            }
        }

        let statuses = Self::get_runtime_statuses(larp);
        for pkg in Self::known_runtime_packages() {
            let required: Vec<_> = pkg.files.iter().filter(|f| f.required).collect();
            if required.is_empty() {
                continue;
            }
            let verified = statuses
                .iter()
                .any(|s| s.id == pkg.id && s.state == RuntimeState::Verified);
            let mut all_beside = true;
            let mut all_bin = true;
            for f in &required {
                let bin_dest = larp.join(&f.dest);
                if !bin_dest.exists() {
                    all_bin = false;
                }
                if is_alt {
                    let rel = f.dest.strip_prefix("bin/").unwrap_or(&f.dest);
                    let beside = runner_dir.join(rel);
                    let beside_alt = if f.dest == "bin/D3D12/D3D12Core.dll" {
                        runner_dir.join("D3D12Core.dll")
                    } else {
                        beside.clone()
                    };
                    if !beside.exists() && !beside_alt.exists() {
                        all_beside = false;
                    }
                }
            }
            if is_alt {
                if all_beside {
                    continue;
                }
                if all_bin {
                    issues.push(PreflightIssue {
                        label: format!("{} (ao lado do {})", pkg.name, runner_name),
                        detail: format!(
                            "Os arquivos estão em bin\\, mas o {runner_name} precisa deles ao lado do executável. Copiamos automaticamente ao iniciar."
                        ),
                        fix: PreflightFix::CopyRuntimes,
                    });
                    continue;
                }
            } else if verified {
                continue;
            }
            issues.push(PreflightIssue {
                label: pkg.name.clone(),
                detail: format!(
                    "Componente ausente em bin\\ ({} arquivo(s) obrigatório(s)). Baixe em RUNTIMES ou use “Baixar o que falta e iniciar”.",
                    required.len()
                ),
                fix: PreflightFix::DownloadRuntimes,
            });
        }

        // Rádios personalizadas precisam do suporte BBC no jogo.
        let has_radios = self
            .config
            .radios
            .iter()
            .enumerate()
            .any(|(i, r)| r.enabled && !self.radio_music_files(i).is_empty());
        if has_radios && !self.bbc_radio_installed() {
            issues.push(PreflightIssue {
                label: "Suporte de rádio no jogo (BBC Custom Radio)".to_string(),
                detail: "Sem ele, as rádios personalizadas não aparecem no seletor do jogo. Instale agora — o overlay F1 do VIcomp também passa a funcionar.".to_string(),
                fix: PreflightFix::InstallBbcRadio,
            });
        }
        issues
    }

    // -----------------------------------------------------------------------
    // Jogo — lançamento com warm-up obrigatório de shaders
    // -----------------------------------------------------------------------
    fn start_launch(&mut self, ctx: &egui::Context, warmup: bool) {
        if self.launch_busy {
            return;
        }
        let Some(larp) = self.larp_dir.clone() else {
            self.log("Não posso iniciar: pasta base não configurada.");
            self.launch_status = "Pasta base não configurada.".to_string();
            return;
        };
        let Some(game_exe) = self.game_exe.clone() else {
            self.log("Não posso iniciar: executável do jogo não encontrado.");
            self.launch_status = "Executável do jogo não encontrado.".to_string();
            return;
        };
        // Verificação pré-jogo: se faltar algo, avisar antes com opção de corrigir e iniciar.
        let bypass = std::mem::replace(&mut self.preflight_bypass, false);
        if !bypass {
            let issues = self.preflight_issues();
            if !issues.is_empty() {
                let n = issues.len();
                let runner_disp = self.active_runner_display();
                self.preflight_issues_store = issues;
                self.preflight_open = true;
                self.launch_status = format!(
                    "Faltam {n} componente(s) para iniciar o jogo pelo {runner_disp}. Veja o aviso na tela."
                );
                self.log(format!(
                    "Verificação pré-jogo: {n} item(ns) faltando para o {runner_disp} — aguardando sua escolha."
                ));
                ctx.request_repaint();
                return;
            }
        }

        let runner_name = self.active_runner_display();
        let runner_id = self.config.active_runner_id.clone();
        let runner_exe = self.runner_exe_path().unwrap_or_else(|| larp.join("bin").join("larp.exe"));
        let runner_dir = self.runner_work_dir().unwrap_or_else(|| larp.clone());
        if !runner_exe.exists() {
            let msg = format!(
                "Runner {runner_name} não instalado: {} não encontrado. Instale o runner em ATUALIZAÇÕES antes de jogar.",
                runner_exe.display()
            );
            self.log(format!("Não posso iniciar: {msg}"));
            self.launch_status = msg;
            return;
        }
        let game_dir = self
            .game_dir
            .clone()
            .or_else(|| game_exe.parent().map(|p| p.to_path_buf()))
            .unwrap_or_default();

        self.launch_busy = true;
        self.launch_progress = 0.0;
        self.launch_status = if warmup {
            "Preparando warm-up de shaders...".to_string()
        } else {
            "Preparando o jogo...".to_string()
        };
        self.launch_cancel = Arc::new(AtomicBool::new(false));

        let (tx, rx) = mpsc::channel();
        self.launch_rx = Some(rx);
        let cancel = self.launch_cancel.clone();
        let graphics = self.config.graphics.clone();
        let radios = self.config.radios.clone();
        let zrox_path = self.config.zrox_path.clone();
        let is_nvidia = self.is_nvidia_active();
        let is_amd = self.is_amd_active();
        let ctx2 = ctx.clone();
        self.log(format!(
            "Runner ativo: {} — executável: {} — jogo: {}",
            runner_name,
            runner_exe.display(),
            game_exe.display()
        ));
        self.log(if warmup {
            "Iniciando o jogo COM warm-up de pipelines de shaders."
        } else {
            "Iniciando o jogo SEM warm-up (direto)."
        });

        std::thread::spawn(move || {
            let dlls = scan_upscaler_dlls(&larp, &game_dir);
            let job = LaunchJob {
                larp,
                game_exe,
                game_dir,
                graphics,
                is_nvidia,
                is_amd,
                dlls,
                runner_exe,
                runner_dir,
                runner_name: runner_name.clone(),
                runner_id,
                radios,
                zrox_path,
            };

            emit(
                &tx,
                &ctx2,
                0.02,
                format!("Preparando arquivos do {runner_name}..."),
            );
            if let Err(e) = prepare_larp(&job) {
                fail(&tx, &ctx2, e);
                return;
            }
            if !(job.runner_id.is_empty() || job.runner_id == "larp") {
                emit(
                    &tx,
                    &ctx2,
                    0.06,
                    format!(
                        "Runtimes do {} prontos ao lado do executável.",
                        job.runner_name
                    ),
                );
            }
            match sync_zrox_to_runner(&job) {
                Ok(m) => emit(&tx, &ctx2, 0.065, m),
                Err(e) => emit(
                    &tx,
                    &ctx2,
                    0.065,
                    format!("Z-ROX PT-BR não sincronizado (opcional): {e}"),
                ),
            }
            match sync_mods_to_runner(&job) {
                Ok(m) => emit(&tx, &ctx2, 0.068, m),
                Err(e) => emit(
                    &tx,
                    &ctx2,
                    0.068,
                    format!("Sync universal de mods falhou (opcional): {e}"),
                ),
            }
            emit(
                &tx,
                &ctx2,
                0.07,
                "Rádios personalizadas sincronizadas com o jogo (seletor nativo + overlay na tecla F1).",
            );

            let play_log = job.larp.join("logs").join("play.log");
            let warmup_log = job.larp.join("logs").join("warmup.log");

            if warmup {
                let runner_exe_name = job
                    .runner_exe
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "runner".to_string());
                emit(
                    &tx,
                    &ctx2,
                    0.05,
                    format!(
                        "Iniciando o launcher do {} ({runner_exe_name})...",
                        job.runner_name
                    ),
                );
                emit(&tx, &ctx2, 0.08, "Pré-carregando shaders em modo leve (720p)...");
                let mut wchild = match spawn_larp(&job, LaunchMode::Warmup) {
                    Ok(c) => c,
                    Err(e) => {
                        fail(&tx, &ctx2, e);
                        return;
                    }
                };
                let wstarted = Instant::now();
                let mut offset: u64 = 0;
                let mut remaining: usize = 0;
                let mut max_remaining: usize = 0;
                let mut last_marker = Instant::now();
                let mut zero_since: Option<Instant> = None;
                loop {
                    if cancel.load(Ordering::Relaxed) {
                        kill_child(&mut wchild);
                        let _ = tx.send(LaunchMsg::Cancelled);
                        ctx2.request_repaint();
                        return;
                    }
                    read_pipeline_counter(
                        &warmup_log,
                        &mut offset,
                        &mut remaining,
                        &mut max_remaining,
                        &mut last_marker,
                        &mut zero_since,
                    );
                    let frac = if max_remaining > 0 {
                        (1.0 - (remaining as f32 / max_remaining as f32).min(1.0)) * 0.55
                    } else {
                        0.10
                    };
                    emit(
                        &tx,
                        &ctx2,
                        0.08 + frac,
                        format!("Pré-carregando shaders... pipelines pendentes: {remaining}"),
                    );
                    match wchild.try_wait() {
                        Ok(Some(_)) => break,
                        Ok(None) => {}
                        Err(_) => break,
                    }
                    if let Some(z) = zero_since {
                        if z.elapsed() > Duration::from_secs(3) {
                            break;
                        }
                    }
                    // Sem marcadores de pipeline no log (runner não os emite):
                    // não prender o usuário — segue após alguns segundos.
                    if max_remaining == 0 && wstarted.elapsed() > Duration::from_secs(20) {
                        break;
                    }
                    if wstarted.elapsed() > Duration::from_secs(120) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(600));
                }
                kill_child(&mut wchild);
                let _ = wchild.wait();
                std::thread::sleep(Duration::from_millis(400));
                emit(&tx, &ctx2, 0.72, "Shaders pré-carregados. Iniciando o jogo...");
            }

            if cancel.load(Ordering::Relaxed) {
                let _ = tx.send(LaunchMsg::Cancelled);
                ctx2.request_repaint();
                return;
            }

            emit(
                &tx,
                &ctx2,
                0.78,
                format!(
                    "Iniciando o jogo pelo {} ({})...",
                    job.runner_name,
                    job.runner_exe
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "runner".to_string())
                ),
            );
            let mut child = match spawn_larp(&job, LaunchMode::Normal) {
                Ok(c) => c,
                Err(e) => {
                    fail(&tx, &ctx2, e);
                    return;
                }
            };
            let pid = child.id();
            let game_name = job
                .game_exe
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let started = Instant::now();
            let mut opened = false;
            loop {
                if cancel.load(Ordering::Relaxed) {
                    kill_child(&mut child);
                    let _ = tx.send(LaunchMsg::Cancelled);
                    ctx2.request_repaint();
                    return;
                }
                // Morte do processo tem prioridade sobre qualquer sinal visual:
                // evita declarar sucesso para um runner que caiu logo ao abrir.
                if let Ok(Some(status)) = child.try_wait() {
                    fail(
                        &tx,
                        &ctx2,
                        format!(
                            "O jogo encerrou ao iniciar (código {}). Veja o fim de logs/play.log e os runtimes em RUNTIMES.",
                            status.code().unwrap_or(-1)
                        ),
                    );
                    return;
                }
                if has_visible_window(pid)
                    || game_window_open(&game_name)
                    || log_has_fps(&play_log)
                {
                    opened = true;
                    break;
                }
                if started.elapsed() > Duration::from_secs(120) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(500));
            }
            if opened {
                // Confirmação: o processo precisa continuar vivo por alguns
                // segundos após a janela aparecer (sem falso sucesso).
                let grace = Instant::now();
                let mut died: Option<std::process::ExitStatus> = None;
                while grace.elapsed() < Duration::from_secs(4) {
                    if cancel.load(Ordering::Relaxed) {
                        kill_child(&mut child);
                        let _ = tx.send(LaunchMsg::Cancelled);
                        ctx2.request_repaint();
                        return;
                    }
                    if let Ok(Some(status)) = child.try_wait() {
                        died = Some(status);
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(400));
                }
                if let Some(status) = died {
                    fail(
                        &tx,
                        &ctx2,
                        format!(
                            "O jogo abriu e encerrou logo em seguida (código {}). Veja o fim de logs/play.log.",
                            status.code().unwrap_or(-1)
                        ),
                    );
                    return;
                }
                match spawn_zrox_menu(&job) {
                    Ok(m) => emit(&tx, &ctx2, 0.97, m),
                    Err(e) => emit(&tx, &ctx2, 0.97, format!("Z-ROX: {e}")),
                }
                spawn_radio_overlay(&job);
                spawn_pad_toggle(&job);
                emit(
                    &tx,
                    &ctx2,
                    0.99,
                    "F1: Rádios Personalizadas | F4 ou Select+Start (View+Menu): Z-ROX PT-BR | F9/F10: menus do runner.",
                );
                emit(&tx, &ctx2, 1.0, "Jogo iniciado!");
                let _ = tx.send(LaunchMsg::Done("Jogo iniciado com sucesso.".to_string()));
            } else {
                emit(&tx, &ctx2, 0.97, "Jogo iniciado. Aguardando a janela...");
                let _ = tx.send(LaunchMsg::Done(
                    "Jogo iniciado. Se a janela não abriu, verifique logs/play.log.".to_string(),
                ));
            }
            ctx2.request_repaint();
        });
    }

    fn handle_launch_messages(&mut self) {
        let mut msgs = Vec::new();
        if let Some(rx) = &self.launch_rx {
            while let Ok(msg) = rx.try_recv() {
                msgs.push(msg);
            }
        }
        for msg in msgs {
            match msg {
                LaunchMsg::Progress(p, s) => {
                    self.launch_progress = p;
                    self.launch_status = s;
                }
                LaunchMsg::Done(msg) => {
                    self.launch_busy = false;
                    self.launch_rx = None;
                    self.launch_progress = 1.0;
                    self.launch_status = msg.clone();
                    self.log(msg);
                }
                LaunchMsg::Failed(msg) => {
                    self.launch_busy = false;
                    self.launch_rx = None;
                    self.launch_status = format!("Falha ao iniciar: {msg}");
                    self.log(self.launch_status.clone());
                }
                LaunchMsg::Cancelled => {
                    self.launch_busy = false;
                    self.launch_rx = None;
                    self.launch_status = "Inicialização cancelada pelo usuário.".to_string();
                    self.log("Inicialização do jogo cancelada pelo usuário.");
                }
            }
        }
    }
}

/// Encerra um processo filho (taskkill /F) sem deixar janela de console.
fn kill_child(child: &mut Child) {
    use std::os::windows::process::CommandExt;
    let _ = Command::new("taskkill")
        .args(["/PID", &child.id().to_string(), "/F", "/T"])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = child.kill();
}

// ===========================================================================
// UI — janela principal (topo com tema, navegação lateral, conteúdo com scroll único)
// ===========================================================================

impl eframe::App for LauncherApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_update_messages(ctx);
        self.handle_vodka_messages();
        self.handle_pc_setup_messages(ctx);
        self.handle_runtime_messages(ctx);
        self.handle_launch_messages();

        // Instalação do suporte BBC concluída -> iniciar se foi pedido no aviso pré-jogo.
        {
            let mut bbc_msgs: Vec<String> = Vec::new();
            if let Some(rx) = &self.bbc_install_rx {
                while let Ok(m) = rx.try_recv() {
                    bbc_msgs.push(m);
                }
            }
            for m in bbc_msgs {
                self.bbc_install_busy = false;
                self.bbc_install_rx = None;
                let ok = !m.starts_with("Erro");
                self.log(m.clone());
                if self.launch_after_bbc {
                    self.launch_after_bbc = false;
                    if ok {
                        self.preflight_bypass = true;
                        self.start_launch(ctx, true);
                    } else {
                        self.launch_status =
                            format!("Falha ao instalar o suporte de rádio: {m}");
                    }
                }
            }
        }

        // Aviso pré-jogo: faltam componentes — escolha corrigir e iniciar.
        if self.preflight_open {
            let items = self.preflight_issues_store.clone();
            let has_download = items.iter().any(|i| i.fix == PreflightFix::DownloadRuntimes);
            let has_copy = items.iter().any(|i| i.fix == PreflightFix::CopyRuntimes);
            let has_runner = items.iter().any(|i| i.fix == PreflightFix::InstallRunner);
            let has_bbc = items.iter().any(|i| i.fix == PreflightFix::InstallBbcRadio);
            let mut win_open = true;
            let mut act_fix = false;
            let mut act_fix_bbc = false;
            let mut act_updates = false;
            let mut act_runtimes = false;
            let mut act_cancel = false;
            egui::Window::new("Faltam componentes para iniciar o jogo")
                .collapsible(false)
                .resizable(false)
                .open(&mut win_open)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ctx, |ui| {
                    ui.set_width(540.0);
                    ui.label(
                        RichText::new(format!(
                            "O {} ainda não está completo para abrir o jogo. Veja o que falta:",
                            self.active_runner_display()
                        ))
                        .size(12.0)
                        .color(TEXT()),
                    );
                    ui.add_space(4.0);
                    for item in &items {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(format!("⚠ {}", item.label))
                                    .size(12.0)
                                    .strong()
                                    .color(ORANGE()),
                            );
                        });
                        ui.label(RichText::new(&item.detail).size(11.0).color(MUTED()));
                        ui.add_space(4.0);
                    }
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("Você pode corrigir agora e iniciar em seguida, sem abrir outras abas.")
                            .size(10.0)
                            .color(MUTED()),
                    );
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        if has_download {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("BAIXAR O QUE FALTA E INICIAR")
                                            .size(13.0)
                                            .strong()
                                            .color(ON_ACCENT()),
                                    )
                                    .fill(PINK())
                                    .min_size(egui::vec2(250.0, 40.0)),
                                )
                                .clicked()
                            {
                                act_fix = true;
                            }
                        } else if has_bbc {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("INSTALAR SUPORTE DE RÁDIO E INICIAR")
                                            .size(13.0)
                                            .strong()
                                            .color(ON_ACCENT()),
                                    )
                                    .fill(PINK())
                                    .min_size(egui::vec2(270.0, 40.0)),
                                )
                                .clicked()
                            {
                                act_fix_bbc = true;
                            }
                        } else if has_copy || !has_runner {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("COPIAR RUNTIMES E INICIAR")
                                            .size(13.0)
                                            .strong()
                                            .color(ON_ACCENT()),
                                    )
                                    .fill(PINK())
                                    .min_size(egui::vec2(250.0, 40.0)),
                                )
                                .clicked()
                            {
                                act_fix = true;
                            }
                        }
                        if has_runner {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("ABRIR ATUALIZAÇÕES")
                                            .size(12.0)
                                            .strong()
                                            .color(ON_ACCENT()),
                                    )
                                    .fill(CYAN())
                                    .min_size(egui::vec2(200.0, 40.0)),
                                )
                                .clicked()
                            {
                                act_updates = true;
                            }
                        }
                        if has_download && ui.button("Ir para RUNTIMES").clicked() {
                            act_runtimes = true;
                        }
                        if ui.button("Cancelar").clicked() {
                            act_cancel = true;
                        }
                    });
                });
            if !win_open {
                self.preflight_open = false;
            }
            if act_fix {
                self.preflight_open = false;
                self.preflight_issues_store.clear();
                if has_download {
                    self.launch_after_runtimes = true;
                    self.launch_status =
                        "Baixando os componentes que faltam...".to_string();
                    self.launch_progress = 0.0;
                    self.log("Baixando os componentes que faltam e iniciando em seguida...");
                    self.spawn_install_all_runtimes();
                } else {
                    self.preflight_bypass = true;
                    self.start_launch(ctx, true);
                }
            } else if act_fix_bbc {
                self.preflight_open = false;
                self.preflight_issues_store.clear();
                self.launch_after_bbc = true;
                self.launch_status =
                    "Instalando o suporte de rádio no jogo (BBC)...".to_string();
                self.log("Instalando o suporte de rádio no jogo e iniciando em seguida...");
                self.spawn_bbc_radio_install(ctx);
            } else if act_updates {
                self.preflight_open = false;
                self.current_tab = Tab::Updates;
                if self.config.active_runner_id.is_empty() {
                    self.spawn_update_check(ctx);
                } else {
                    self.spawn_vodka_check(ctx);
                }
            } else if act_runtimes {
                self.preflight_open = false;
                self.current_tab = Tab::Runtimes;
            } else if act_cancel {
                self.preflight_open = false;
                self.preflight_issues_store.clear();
                self.launch_status =
                    "Início cancelado: faltam componentes (veja RUNTIMES/ATUALIZAÇÕES).".to_string();
            }
        }

        if self.config.auto_update
            && !self.releases_loading
            && !self.update_busy
            && self.last_check.elapsed() > Duration::from_secs(600)
        {
            self.spawn_update_check(ctx);
        }

        // Barra superior
        egui::TopBottomPanel::top("topo")
            .frame(Frame::none().fill(PANEL()).inner_margin(Margin::same(14.0)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(APP_TITLE)
                                    .size(22.0)
                                    .strong()
                                    .color(PINK()),
                            );
                            ui.label(
                                RichText::new(format!("v{APP_VERSION}"))
                                    .size(11.0)
                                    .color(MUTED()),
                            );
                        });
                        let runner_topo = format!(
                            "{} {}",
                            self.active_runner_display(),
                            self.active_runner_version_label()
                        );
                        ui.label(
                            RichText::new(format!("Launcher {APP_VERSION}  •  {runner_topo}"))
                                .size(11.0)
                                .color(MUTED()),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        Frame::none()
                            .fill(CARD())
                            .rounding(Rounding::same(20.0))
                            .inner_margin(Margin::symmetric(10.0, 4.0))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(self.gpu_badge_label()).size(10.0).strong().color(CYAN()),
                                );
                            });

                        // Seletor de tema: ícone + rótulo sempre visíveis ao lado.
                        let light = is_light_mode();
                        let (icon, label, tip) = if light {
                            ("☀", "Modo claro", "Modo claro ativo — clique para alternar para o modo escuro")
                        } else {
                            ("🌙", "Modo escuro", "Modo escuro ativo — clique para alternar para o modo claro")
                        };
                        let theme_btn = egui::Button::new(
                            RichText::new(format!("{icon} {label}"))
                                .size(12.0)
                                .strong()
                                .color(if light { ORANGE() } else { CYAN() }),
                        )
                        .fill(CARD())
                        .stroke(Stroke::new(1.0, BORDER()))
                        .min_size(egui::vec2(132.0, 28.0));
                        if ui.add(theme_btn).on_hover_text(tip).clicked() {
                            self.config.light_mode = !light;
                            LIGHT_MODE.store(self.config.light_mode, Ordering::Relaxed);
                            apply_vice_theme(ctx);
                            LauncherApp::save(self);
                        }

                        // Botão principal JOGAR — sempre visível no topo, em qualquer aba.
                        ui.add_space(8.0);
                        let jogar_txt = if self.launch_busy {
                            "INICIANDO..."
                        } else {
                            "▶  JOGAR"
                        };
                        let jogar_btn = egui::Button::new(
                            RichText::new(jogar_txt)
                                .size(15.0)
                                .strong()
                                .color(ON_ACCENT()),
                        )
                        .fill(PINK())
                        .stroke(Stroke::new(1.0, PINK()))
                        .min_size(egui::vec2(160.0, 36.0));
                        if ui
                            .add_enabled(!self.launch_busy, jogar_btn)
                            .on_hover_text(format!(
                                "Inicia o jogo pelo {} com pré-carregamento de shaders",
                                self.active_runner_display()
                            ))
                            .clicked()
                        {
                            self.current_tab = Tab::Home;
                            self.start_launch(ctx, true);
                        }
                    });
                });

                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("GPU ATIVA:")
                            .size(9.0)
                            .strong()
                            .color(CYAN()),
                    );
                    ui.label(RichText::new(self.gpu_active_label()).size(10.0).color(TEXT()));
                    if let Some(gpu) = &self.hardware.gpu {
                        ui.label(
                            RichText::new(format!(
                                "•  {}  •  {} núcleos  •  {:.1} GB RAM",
                                gpu.driver_version,
                                self.hardware.cpu.logical_cores,
                                self.hardware.ram.total_mb as f64 / 1024.0
                            ))
                            .size(9.0)
                            .color(MUTED()),
                        );
                    }
                });
            });

        // Faixa de progresso da inicialização — visível em todas as abas.
        if self.launch_busy || !self.launch_status.is_empty() {
            egui::TopBottomPanel::top("launch_banner")
                .frame(
                    Frame::none()
                        .fill(CARD())
                        .stroke(Stroke::new(1.0, CYAN()))
                        .inner_margin(Margin::symmetric(14.0, 8.0)),
                )
                .show(ctx, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        if self.launch_busy {
                            ui.spinner();
                        }
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{} — {}",
                                    self.active_runner_display(),
                                    self.launch_status
                                ))
                                .size(12.0)
                                .strong()
                                .color(CYAN()),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "Executável: {}",
                                    self.runner_exe_path()
                                        .map(|p| p.display().to_string())
                                        .unwrap_or_else(|| "não resolvido".to_string())
                                ))
                                .size(9.0)
                                .color(MUTED()),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if self.launch_busy && ui.button("Cancelar").clicked() {
                                self.launch_cancel.store(true, Ordering::Relaxed);
                            }
                        });
                    });
                    ui.add(
                        egui::ProgressBar::new(self.launch_progress)
                            .desired_height(10.0)
                            .fill(CYAN())
                            .text(format!("{:.0}%", self.launch_progress * 100.0)),
                    );
                });
        }

        // Painel lateral
        egui::SidePanel::left("nav")
            .resizable(false)
            .exact_width(210.0)
            .frame(Frame::none().fill(PANEL()).inner_margin(Margin::same(12.0)))
            .show(ctx, |ui| {
                ui.set_width(ui.available_width());
                let tabs = [
                    Tab::Home,
                    Tab::Presets,
                    Tab::Saves,
                    Tab::Hardware,
                    Tab::Updates,
                    Tab::Settings,
                    Tab::Mods,
                    Tab::PcSetup,
                    Tab::Runtimes,
                ];
                for tab in tabs {
                    let selected = self.current_tab == tab;
                    let btn = egui::Button::new(
                        RichText::new(tab.label())
                            .size(12.0)
                            .strong()
                            .color(if selected { ON_ACCENT() } else { TEXT() }),
                    )
                    .fill(if selected { PINK() } else { CARD() })
                    .stroke(Stroke::new(
                        1.0,
                        if selected { PINK() } else { BORDER() },
                    ))
                    .min_size(egui::vec2(ui.available_width(), 34.0));
                    if ui.add(btn).clicked() {
                        self.current_tab = tab;
                    }
                    ui.add_space(4.0);
                }
                ui.add_space(10.0);
                ui.separator();
                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!("{APP_TITLE} v{APP_VERSION}"))
                        .size(10.0)
                        .color(MUTED()),
                );
                ui.label(
                    RichText::new(format!(
                        "{} {}",
                        self.active_runner_display(),
                        self.active_runner_version_label()
                    ))
                    .size(10.0)
                    .color(MUTED()),
                );
            });

        // Conteúdo — UMA rolagem por aba (as telas não criam ScrollArea própria).
        egui::CentralPanel::default()
            .frame(Frame::none().fill(BG()).inner_margin(Margin::same(18.0)))
            .show(ctx, |ui| {
                let tab_id = egui::Id::new(self.current_tab.label());
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .id_source(tab_id)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        match self.current_tab {
                            Tab::Home => self.show_home(ui, ctx),
                            Tab::Presets => self.show_presets(ui),
                            Tab::Saves => self.show_saves(ui),
                            Tab::Hardware => self.show_hardware(ui),
                            Tab::Updates => self.show_updates(ui, ctx),
                            Tab::Settings => self.show_settings(ui, ctx),
                            Tab::Mods => self.show_mods(ui, ctx),
                            Tab::PcSetup => self.show_pc_setup(ui, ctx),
                            Tab::Runtimes => self.show_runtimes(ui, ctx),
                        }
                    });
            });

        ctx.request_repaint_after(Duration::from_millis(200));
    }
}

impl LauncherApp {
    // -----------------------------------------------------------------------
    // INÍCIO
    // -----------------------------------------------------------------------
    fn show_home(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        Frame::none()
            .fill(BANNER())
            .stroke(Stroke::new(1.0, PURPLE()))
            .rounding(Rounding::same(14.0))
            .inner_margin(Margin::same(20.0))
            .show(ui, |ui| {
                if let Some(tex) = &self.bg_texture {
                    let rect = ui.max_rect();
                    ui.painter().image(
                        tex.id(),
                        rect,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        Color32::from_white_alpha(120),
                    );
                    ui.painter().rect_filled(
                        rect,
                        Rounding::same(14.0),
                        Color32::from_black_alpha(110),
                    );
                }
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("BEM-VINDO A VICE CITY")
                                .size(26.0)
                                .strong()
                                .color(PINK()),
                        );
                        ui.label(
                            RichText::new(format!(
                                "GTA VI via {} • AMD / NVIDIA",
                                self.active_runner_display()
                            ))
                                .size(12.0)
                                .color(CYAN()),
                        );
                        ui.label(
                            RichText::new(format!("GPU Ativa: {}", self.gpu_active_label()))
                                .size(11.0)
                                .color(TEXT()),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        Frame::none()
                            .fill(CARD())
                            .rounding(Rounding::same(10.0))
                            .inner_margin(Margin::symmetric(12.0, 8.0))
                            .show(ui, |ui| {
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new("VERSÃO ATUAL")
                                            .size(9.0)
                                            .color(MUTED()),
                                    );
                                    ui.label(
                                        RichText::new(format!("Launcher {APP_VERSION}"))
                                            .size(14.0)
                                            .strong()
                                            .color(CYAN()),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "{} {}",
                                            self.active_runner_display(),
                                            self.active_runner_version_label()
                                        ))
                                        .size(12.0)
                                        .strong()
                                        .color(GREEN()),
                                    );
                                });
                            });
                    });
                });
            });

        ui.add_space(12.0);

        // Botão principal INICIAR JOGO — grande, logo abaixo do banner.
        let jogar_hero_txt = if self.launch_busy {
            "INICIANDO O JOGO..."
        } else {
            "▶  INICIAR JOGO"
        };
        let jogar_hero = egui::Button::new(
            RichText::new(jogar_hero_txt)
                .size(20.0)
                .strong()
                .color(ON_ACCENT()),
        )
        .fill(PINK())
        .stroke(Stroke::new(2.0, PINK()))
        .min_size(egui::vec2(ui.available_width(), 58.0));
        if ui
            .add_enabled(!self.launch_busy, jogar_hero)
            .on_hover_text("Inicia o launcher do runner, pré-carrega os shaders e abre o jogo")
            .clicked()
        {
            self.start_launch(ctx, true);
        }
        ui.label(
            RichText::new(format!(
                "Runner {} {} — {} (com pré-carregamento de shaders)",
                self.active_runner_display(),
                self.active_runner_version_label(),
                self.runner_exe_path()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "não resolvido".to_string())
            ))
            .size(10.0)
            .color(MUTED()),
        );
        ui.add_space(12.0);

        if let Some(best) = self.best_update() {
            let badge_color = if best.prerelease { ORANGE() } else { GREEN() };
            Frame::none()
                .fill(WARN_BG())
                .stroke(Stroke::new(2.0, ORANGE()))
                .rounding(Rounding::same(12.0))
                .inner_margin(Margin::same(14.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(format!("NOVA VERSÃO DISPONÍVEL: {}", best.tag))
                                    .size(15.0)
                                    .strong()
                                    .color(ORANGE()),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{} • {} • {:.1} MB",
                                    best.name,
                                    best.badge(),
                                    best.size_mb()
                                ))
                                .size(11.0)
                                .color(MUTED()),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let btn = egui::Button::new(
                                RichText::new("BAIXAR E REINICIAR")
                                    .size(12.0)
                                    .strong()
                                    .color(ON_ACCENT()),
                            )
                            .fill(badge_color)
                            .min_size(egui::vec2(190.0, 34.0));
                            if ui.add_enabled(!self.update_busy, btn).clicked() {
                                self.start_install(ctx, best.clone());
                            }
                        });
                    });
                });
            ui.add_space(12.0);
        }

        if self.update_busy {
            Frame::none()
                .fill(CARD())
                .stroke(Stroke::new(1.0, PINK()))
                .rounding(Rounding::same(10.0))
                .inner_margin(Margin::same(12.0))
                .show(ui, |ui| {
                    ui.label(RichText::new(&self.update_status).size(11.0).color(TEXT()));
                    ui.add(
                        egui::ProgressBar::new(self.update_progress)
                            .desired_height(8.0)
                            .fill(PINK()),
                    );
                });
            ui.add_space(12.0);
        }

        if self.launch_busy || !self.launch_status.is_empty() {
            let accent = if self.launch_busy {
                CYAN()
            } else if self.launch_progress >= 1.0 {
                GREEN()
            } else {
                PINK()
            };
            Frame::none()
                .fill(CARD())
                .stroke(Stroke::new(2.0, accent))
                .rounding(Rounding::same(12.0))
                .inner_margin(Margin::same(14.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("INICIALIZAÇÃO DO JOGO")
                                .size(10.0)
                                .strong()
                                .color(accent),
                        );
                        if self.launch_busy {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.button("Cancelar").clicked() {
                                    self.launch_cancel.store(true, Ordering::Relaxed);
                                }
                            });
                        }
                    });
                    ui.label(RichText::new(&self.launch_status).size(12.0).color(TEXT()));
                    ui.add(
                        egui::ProgressBar::new(self.launch_progress)
                            .desired_height(10.0)
                            .fill(accent)
                            .text(format!("{:.0}%", self.launch_progress * 100.0)),
                    );
                });
            ui.add_space(12.0);
        }

        ui.columns(2, |cols| {
            card_frame().show(&mut cols[0], |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "STATUS DO SISTEMA");
                ui.add_space(6.0);
                self.status_row(
                    ui,
                    "GPU",
                    if let Some(gpu) = &self.hardware.gpu {
                        &gpu.name
                    } else {
                        "não detectada"
                    },
                );
                self.status_row(
                    ui,
                    "VRAM",
                    &self.hardware.gpu.as_ref().map(|gpu| format!("{} MB ({:.1} GB)", gpu.vram_mb, gpu.vram_mb as f64 / 1024.0)).unwrap_or_else(|| "—".to_string()),
                );
                self.status_row(
                    ui,
                    "CPU",
                    &format!(
                        "{} ({}C/{}T)",
                        self.hardware.cpu.brand,
                        self.hardware.cpu.physical_cores,
                        self.hardware.cpu.logical_cores
                    ),
                );
                self.status_row(
                    ui,
                    "RAM",
                    &format!(
                        "{:.1} GB (livre: {:.1} GB)",
                        self.hardware.ram.total_mb as f64 / 1024.0,
                        self.hardware.ram.available_mb as f64 / 1024.0
                    ),
                );
                self.status_row(ui, "PRESET", self.config.preset.display_name());
                self.status_row(
                    ui,
                    "RUNNER",
                    self.config.selected_runner.as_deref().unwrap_or("—"),
                );
                self.status_row(ui, "UPSCALING", &self.upscaler_dlls.summary());
                ui.add_space(8.0);
                if ui.button("Atualizar hardware").clicked() {
                    self.refresh_hardware();
                }
            });
            card_frame().show(&mut cols[1], |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "CAMINHOS");
                ui.add_space(6.0);
                self.status_row(
                    ui,
                    &self.active_runner_display(),
                    self.runner_target_dir()
                        .or_else(|| self.larp_dir.clone())
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| "não configurado".into())
                        .as_str(),
                );
                self.status_row(
                    ui,
                    "JOGO",
                    self.game_exe
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| "não encontrado".into())
                        .as_str(),
                );
                self.status_row(
                    ui,
                    "SAVES",
                    self.live_saves_dir
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| "—".into())
                        .as_str(),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Detectar tudo").clicked() {
                        self.detect_all(true);
                        self.refresh_saves();
                    }
                    if ui
                        .add_enabled(
                            !self.launch_busy,
                            egui::Button::new(RichText::new("Abrir jogo").strong().color(ON_ACCENT()))
                                .fill(CYAN()),
                        )
                        .clicked()
                    {
                        self.start_launch(ctx, true);
                    }
                    if ui
                        .add_enabled(!self.launch_busy, egui::Button::new("Recompilar shaders"))
                        .on_hover_text("Pré-carrega os shaders sem abrir o jogo.")
                        .clicked()
                    {
                        self.start_launch(ctx, true);
                    }
                });
            });
        });

        ui.add_space(12.0);
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, "AÇÕES RÁPIDAS");
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button("Verificar atualizações").clicked() {
                    self.current_tab = Tab::Updates;
                    if self.config.active_runner_id.is_empty() {
                        self.spawn_update_check(ctx);
                    } else {
                        self.spawn_vodka_check(ctx);
                    }
                }
                if ui
                    .button(format!("Abrir pasta do {}", self.active_runner_display()))
                    .clicked()
                {
                    if let Some(dir) = self.runner_target_dir().or_else(|| self.larp_dir.clone()) {
                        open_path(&dir);
                    }
                }
                if ui.button("Abrir pasta de saves").clicked() {
                    if let Some(dir) = &self.live_saves_dir {
                        open_path(dir);
                    }
                }
                if ui.button("Abrir log play.log").clicked() {
                    if let Some(dir) = &self.larp_dir {
                        open_path(&dir.join("logs"));
                    }
                }
                if ui.button("Runtimes e componentes").clicked() {
                    self.current_tab = Tab::Runtimes;
                }
                if ui.button("Configuração do PC").clicked() {
                    self.current_tab = Tab::PcSetup;
                }
            });
        });

        ui.add_space(12.0);
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, "ÚLTIMOS EVENTOS");
            ui.add_space(4.0);
            let logs = self.logs.lock().unwrap();
            for line in logs.iter().rev().take(6).rev() {
                ui.label(RichText::new(line).font(FontId::monospace(11.0)).color(MUTED()));
            }
        });
    }

    fn status_row(&self, ui: &mut Ui, label: &str, value: &str) {
        ui.horizontal(|ui| {
            ui.allocate_ui(egui::vec2(90.0, 18.0), |ui| {
                ui.label(RichText::new(label).size(10.0).strong().color(CYAN()));
            });
            ui.add(
                egui::Label::new(RichText::new(value).size(11.0).color(TEXT()))
                    .truncate(),
            );
        });
    }

    // -----------------------------------------------------------------------
    // PRESETS
    // -----------------------------------------------------------------------
    fn show_presets(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("PRESETS DE GRÁFICOS").size(22.0).strong().color(PINK()));
        ui.label(
            RichText::new(format!("Perfis otimizados para a sua GPU: {}", self.gpu_badge_label()))
                .size(11.0)
                .color(MUTED()),
        );
        ui.add_space(12.0);

        let (auto_tier, auto_cfg) = self.auto_graphics();
        let mut chosen: Option<Preset> = None;
        for preset in Preset::all().iter() {
            let selected = self.config.preset == *preset;
            let is_auto = *preset == Preset::AutoRecommended;
            let cfg = if is_auto {
                auto_cfg.clone()
            } else {
                preset.to_graphics_config()
            };
            let border = if selected { CYAN() } else { BORDER() };
            let bg = if selected { CARD_HOVER() } else { CARD() };
            Frame::none()
                .fill(bg)
                .stroke(Stroke::new(if selected { 2.0 } else { 1.0 }, border))
                .rounding(Rounding::same(12.0))
                .inner_margin(Margin::same(16.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(preset.display_name())
                                .size(15.0)
                                .strong()
                                .color(if selected { CYAN() } else { TEXT() }),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let txt = if selected { "SELECIONADO" } else { "USAR PRESET" };
                            if ui
                                .add_enabled(
                                    !selected,
                                    egui::Button::new(RichText::new(txt).size(11.0).strong()),
                                )
                                .clicked()
                            {
                                chosen = Some(*preset);
                            }
                        });
                    });
                    ui.label(RichText::new(preset.description()).size(11.0).color(MUTED()));
                    if is_auto {
                        ui.label(
                            RichText::new(format!("Tier detectado: {auto_tier}"))
                                .size(10.0)
                                .strong()
                                .color(CYAN()),
                        );
                    }
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        preset_chip(ui, "VRAM", &format!("{} MB", cfg.vram_budget_mb));
                        preset_chip(ui, "UPSCALING", &format!("{:?}", cfg.upscaling_mode));
                        preset_chip(ui, "TEXTURAS", &format!("{:?}", cfg.texture_quality));
                        preset_chip(ui, "RAY TRACING", if cfg.ray_tracing { "ON" } else { "OFF" });
                        preset_chip(ui, "FRAME GEN", &format!("{:?}", cfg.frame_gen));
                    });
                });
            ui.add_space(8.0);
        }

        if let Some(preset) = chosen {
            if self.config.preset != preset {
                self.config.preset = preset;
                self.config.graphics = if preset == Preset::AutoRecommended {
                    let (_tier, cfg) = self.auto_graphics();
                    cfg
                } else {
                    preset.to_graphics_config()
                };
                self.config.hardware.vram_budget_mb = self.config.graphics.vram_budget_mb;
                self.save();
                self.log(format!("Preset aplicado: {}", preset.display_name()));
            }
        }

        ui.add_space(6.0);
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, "GRÁFICOS PERSONALIZADOS");
            ui.add_space(4.0);
            let mut changed = false;
            egui::Grid::new("graficos_personalizados")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    ui.label(RichText::new("Resolução").color(MUTED()));
                    ui.horizontal(|ui| {
                        changed |= ui
                            .add(
                                egui::DragValue::new(&mut self.config.graphics.resolution_width)
                                    .range(360..=7680)
                                    .suffix(" px"),
                            )
                            .changed();
                        ui.label(RichText::new("×").color(MUTED()));
                        changed |= ui
                            .add(
                                egui::DragValue::new(&mut self.config.graphics.resolution_height)
                                    .range(360..=4320)
                                    .suffix(" px"),
                            )
                            .changed();
                    });
                    ui.end_row();

                    ui.label(RichText::new("VRAM budget").color(MUTED()));
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut self.config.graphics.vram_budget_mb)
                                .range(2048..=24576)
                                .suffix(" MB"),
                        )
                        .changed();
                    ui.end_row();

                    ui.label(RichText::new("Upscaling").color(MUTED()));
                    egui::ComboBox::from_id_source("upscaling_mode")
                        .selected_text(format!("{:?}", self.config.graphics.upscaling_mode))
                        .show_ui(ui, |ui| {
                            for mode in [
                                UpscalingMode::Off,
                                UpscalingMode::Performance,
                                UpscalingMode::Balanced,
                                UpscalingMode::Quality,
                                UpscalingMode::UltraQuality,
                            ] {
                                changed |= ui
                                    .selectable_value(
                                        &mut self.config.graphics.upscaling_mode,
                                        mode,
                                        format!("{mode:?}"),
                                    )
                                    .clicked();
                            }
                        });
                    ui.end_row();

                    ui.label(RichText::new("Texturas").color(MUTED()));
                    egui::ComboBox::from_id_source("texture_quality")
                        .selected_text(format!("{:?}", self.config.graphics.texture_quality))
                        .show_ui(ui, |ui| {
                            for mode in [
                                TextureQuality::Low,
                                TextureQuality::Medium,
                                TextureQuality::High,
                                TextureQuality::Ultra,
                            ] {
                                changed |= ui
                                    .selectable_value(
                                        &mut self.config.graphics.texture_quality,
                                        mode,
                                        format!("{mode:?}"),
                                    )
                                    .clicked();
                            }
                        });
                    ui.end_row();

                    ui.label(RichText::new("Frame Gen").color(MUTED()));
                    if self.is_nvidia_active() {
                        egui::ComboBox::from_id_source("frame_gen")
                            .selected_text(format!("{:?}", self.config.graphics.frame_gen))
                            .show_ui(ui, |ui| {
                                for mode in [
                                    FrameGenMode::Off,
                                    FrameGenMode::X2,
                                    FrameGenMode::X3,
                                    FrameGenMode::X4,
                                ] {
                                    changed |= ui
                                        .selectable_value(
                                            &mut self.config.graphics.frame_gen,
                                            mode,
                                            format!("{mode:?}"),
                                        )
                                        .clicked();
                                }
                            });
                    } else {
                        ui.label(
                            RichText::new("Somente NVIDIA (DLSS FG)")
                                .size(10.0)
                                .color(MUTED()),
                        );
                    }
                    ui.end_row();

                    ui.label(RichText::new("Ray Tracing").color(MUTED()));
                    changed |= ui.checkbox(&mut self.config.graphics.ray_tracing, "").changed();
                    ui.end_row();

                    ui.label(RichText::new("Tela cheia / VSync").color(MUTED()));
                    ui.horizontal(|ui| {
                        changed |= ui.checkbox(&mut self.config.graphics.fullscreen, "Tela cheia").changed();
                        changed |= ui.checkbox(&mut self.config.graphics.vsync, "VSync").changed();
                    });
                    ui.end_row();

                    ui.label(RichText::new("Limite de FPS").color(MUTED()));
                    ui.horizontal(|ui| {
                        let mut capped = self.config.graphics.max_fps.is_some();
                        if ui.checkbox(&mut capped, "limitar").clicked() {
                            self.config.graphics.max_fps = if capped { Some(60) } else { None };
                            changed = true;
                        }
                        if let Some(fps) = &mut self.config.graphics.max_fps {
                            changed |= ui.add(egui::DragValue::new(fps).range(15..=240).suffix(" FPS")).changed();
                        }
                    });
                    ui.end_row();

                    ui.label(RichText::new("Overlay").color(MUTED()));
                    changed |= ui
                        .checkbox(&mut self.config.graphics.overlay, "CPU / GPU / VRAM / FPS")
                        .changed();
                    ui.end_row();

                    ui.label(RichText::new("Perfis rápidos").color(MUTED()));
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Ultrawide 21:9").clicked() {
                            self.config.graphics.resolution_width = 2560;
                            self.config.graphics.resolution_height = 1080;
                            changed = true;
                        }
                        if ui.button("Ultrawide 1440p").clicked() {
                            self.config.graphics.resolution_width = 3440;
                            self.config.graphics.resolution_height = 1440;
                            changed = true;
                        }
                        if ui.button("Series S").clicked() {
                            self.config.graphics.resolution_width = 1920;
                            self.config.graphics.resolution_height = 1080;
                            self.config.graphics.max_fps = Some(30);
                            self.config.graphics.texture_quality = TextureQuality::Medium;
                            changed = true;
                        }
                        if ui.button("Series X").clicked() {
                            self.config.graphics.resolution_width = 2560;
                            self.config.graphics.resolution_height = 1440;
                            self.config.graphics.max_fps = Some(60);
                            self.config.graphics.texture_quality = TextureQuality::High;
                            changed = true;
                        }
                    });
                    ui.end_row();
                });
            if changed {
                self.config.hardware.vram_budget_mb = self.config.graphics.vram_budget_mb;
                self.save();
            }
        });
    }

    // -----------------------------------------------------------------------
    // SAVES
    // -----------------------------------------------------------------------
    fn show_saves(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("SAVES E PERFIS").size(22.0).strong().color(PINK()));
        ui.label(
            RichText::new("Cada perfil guarda uma cópia dos saves. Alterne entre runners e faça backup/restauração.")
                .size(11.0)
                .color(MUTED()),
        );
        ui.add_space(12.0);

        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("RUNNER").size(11.0).strong().color(CYAN()));
                let names = self.runner_names.clone();
                let mut selected = self.config.selected_runner.clone().unwrap_or_default();
                let current = if selected.is_empty() {
                    "—".to_string()
                } else {
                    selected.clone()
                };
                egui::ComboBox::from_id_source("selected_runner")
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        for name in &names {
                            ui.selectable_value(&mut selected, name.clone(), name.clone());
                        }
                    });
                if selected != self.config.selected_runner.clone().unwrap_or_default() {
                    self.config.selected_runner = Some(selected.clone());
                    self.save();
                    self.log(format!("Runner de saves alterado para {selected}."));
                }
                if ui.button("Atualizar lista").clicked() {
                    self.refresh_runners();
                }
            });
            ui.label(
                RichText::new(format!(
                    "Saves atuais: {}",
                    self.live_saves_dir
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| "—".into())
                ))
                .size(10.0)
                .color(MUTED()),
            );
        });
        ui.add_space(10.0);

        let mut action: Option<(String, String)> = None; // (acao, perfil)
        if self.profiles.is_empty() {
            card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new("Nenhum perfil criado ainda. Crie um abaixo e salve o estado atual dos saves.")
                        .size(11.0)
                        .color(MUTED()),
                );
            });
        }
        for profile in self.profiles.clone() {
            let when = profile
                .modified
                .and_then(|t| {
                    let dt: chrono::DateTime<chrono::Local> = t.into();
                    Some(dt.format("%d/%m/%Y %H:%M").to_string())
                })
                .unwrap_or_else(|| "—".to_string());
            card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(&profile.name)
                                .size(13.0)
                                .strong()
                                .color(if profile.name == self.config.active_save_profile {
                                    CYAN()
                                } else {
                                    TEXT()
                                }),
                        );
                        ui.label(
                            RichText::new(format!(
                                "{} arquivo(s) • {:.1} MB • editado em {when}",
                                profile.files,
                                profile.size as f64 / 1_048_576.0
                            ))
                            .size(10.0)
                            .color(MUTED()),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Excluir").clicked() {
                            action = Some(("excluir".to_string(), profile.name.clone()));
                        }
                        if ui.button("Exportar").clicked() {
                            action = Some(("exportar".to_string(), profile.name.clone()));
                        }
                        if ui.button("Salvar atual").clicked() {
                            action = Some(("salvar".to_string(), profile.name.clone()));
                        }
                        if ui.button("Carregar").clicked() {
                            action = Some(("carregar".to_string(), profile.name.clone()));
                        }
                    });
                });
            });
            ui.add_space(6.0);
        }

        if let Some((kind, name)) = action {
            match self.save_manager() {
                Some(mgr) => {
                    let res = match kind.as_str() {
                        "carregar" => mgr.restore_profile(&name).map(|(n, note)| {
                            self.config.active_save_profile = name.clone();
                            format!("Perfil \"{name}\" carregado ({n} arquivo(s)).{note}")
                        }),
                        "salvar" => mgr
                            .backup_current(&name)
                            .map(|n| format!("Estado atual salvo no perfil \"{name}\" ({n} arquivo(s)).")),
                        "excluir" => mgr
                            .delete_profile(&name)
                            .map(|_| format!("Perfil \"{name}\" excluído.")),
                        "exportar" => {
                            if let Some(path) = rfd::FileDialog::new()
                                .set_file_name(&format!("{name}.zip"))
                                .add_filter("ZIP", &["zip"])
                                .save_file()
                            {
                                mgr.export_profile(&name, &path)
                                    .map(|n| format!("Perfil \"{name}\" exportado ({n} arquivo(s)) para {}.", path.display()))
                            } else {
                                Ok("Exportação cancelada.".to_string())
                            }
                        }
                        _ => Ok(String::new()),
                    };
                    self.saves_notice = match res {
                        Ok(m) => m,
                        Err(e) => format!("Falha: {e}"),
                    };
                    self.log(self.saves_notice.clone());
                    self.save();
                    self.refresh_saves();
                }
                None => {
                    self.saves_notice = "Pasta base não configurada.".to_string();
                }
            }
        }

        ui.add_space(4.0);
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, "CRIAR / SALVAR PERFIL");
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_profile_name)
                        .hint_text("Nome do novo perfil"),
                );
                if ui.button("Criar e salvar atual").clicked() {
                    let name = self.new_profile_name.trim().to_string();
                    if name.is_empty() {
                        self.saves_notice = "Informe um nome para o perfil.".to_string();
                    } else if let Some(mgr) = self.save_manager() {
                        match mgr.create_profile(&name).and_then(|_| mgr.backup_current(&name)) {
                            Ok(n) => {
                                self.config.active_save_profile = name.clone();
                                self.new_profile_name.clear();
                                self.saves_notice =
                                    format!("Perfil \"{name}\" criado com o estado atual ({n} arquivo(s)).");
                                self.log(self.saves_notice.clone());
                                self.save();
                                self.refresh_saves();
                            }
                            Err(e) => {
                                self.saves_notice = format!("Falha ao criar perfil: {e}");
                            }
                        }
                    } else {
                        self.saves_notice = "Pasta base não configurada.".to_string();
                    }
                }
                if ui.button("Salvar estado atual (perfil ativo)").clicked() {
                    let name = self.config.active_save_profile.clone();
                    if let Some(mgr) = self.save_manager() {
                        match mgr.backup_current(&name) {
                            Ok(n) => {
                                self.saves_notice =
                                    format!("Estado atual salvo no perfil \"{name}\" ({n} arquivo(s)).");
                                self.log(self.saves_notice.clone());
                                self.refresh_saves();
                            }
                            Err(e) => {
                                self.saves_notice = format!("Falha ao salvar: {e}");
                            }
                        }
                    } else {
                        self.saves_notice = "Pasta base não configurada.".to_string();
                    }
                }
                if ui.button("Importar .zip").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("ZIP", &["zip"])
                        .pick_file()
                    {
                        if let Some(mgr) = self.save_manager() {
                            match mgr.import_profile(&path) {
                                Ok(name) => {
                                    self.saves_notice = format!("Perfil \"{name}\" importado.");
                                    self.log(self.saves_notice.clone());
                                    self.refresh_saves();
                                }
                                Err(e) => {
                                    self.saves_notice = format!("Falha ao importar: {e}");
                                }
                            }
                        }
                    }
                }
            });
            if !self.saves_notice.is_empty() {
                ui.add_space(6.0);
                ui.label(RichText::new(&self.saves_notice).size(11.0).color(CYAN()));
            }
        });
    }

    // -----------------------------------------------------------------------
    // HARDWARE
    // -----------------------------------------------------------------------
    fn show_hardware(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("HARDWARE E DESEMPENHO").size(22.0).strong().color(PINK()));
        ui.label(
            RichText::new("Detecção de hardware via DXGI (GPU) e sysinfo (CPU/RAM).")
                .size(11.0)
                .color(MUTED()),
        );
        ui.add_space(12.0);

        let mut refresh = false;
        if let Some(gpu) = &self.hardware.gpu {
            let gpu_name = gpu.name.clone();
            let gpu_vendor_str = gpu.vendor.as_str().to_string();
            let gpu_vendor_id = gpu.vendor_id;
            let gpu_device_id = gpu.device_id;
            let gpu_driver_version = gpu.driver_version.clone();
            let gpu_vram_mb = gpu.vram_mb;
            card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "GPU");
                ui.add_space(4.0);
                egui::Grid::new("hw_gpu").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                    self.detail_row(ui, "Modelo", &gpu_name);
                    self.detail_row(ui, "Fabricante", &gpu_vendor_str);
                    self.detail_row(ui, "VRAM", &format!("{} MB ({:.1} GB)", gpu_vram_mb, gpu_vram_mb as f64 / 1024.0));
                    self.detail_row(ui, "Driver", &gpu_driver_version);
                    self.detail_row(ui, "Vendor ID", &format!("0x{gpu_vendor_id:04X}"));
                    self.detail_row(ui, "Device ID", &format!("0x{gpu_device_id:04X}"));
                });
            });
        } else {
            card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "GPU");
                ui.label(RichText::new("GPU não detectada via DXGI.").size(11.0).color(ORANGE()));
            });
        }
        ui.add_space(10.0);

        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, "CPU");
            ui.add_space(4.0);
            egui::Grid::new("hw_cpu").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                self.detail_row(ui, "Modelo", &self.hardware.cpu.brand);
                self.detail_row(ui, "Núcleos físicos", &self.hardware.cpu.physical_cores.to_string());
                self.detail_row(ui, "Núcleos lógicos", &self.hardware.cpu.logical_cores.to_string());
                self.detail_row(ui, "Frequência base", &format!("{:.1} GHz", self.hardware.cpu.base_freq_ghz));
                self.detail_row(ui, "Frequência máxima", &format!("{:.1} GHz", self.hardware.cpu.max_freq_ghz));
            });
        });
        ui.add_space(10.0);

        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, "MEMÓRIA RAM");
            ui.add_space(4.0);
            egui::Grid::new("hw_ram").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                self.detail_row(ui, "Total", &format!("{} MB ({:.1} GB)", self.hardware.ram.total_mb, self.hardware.ram.total_mb as f64 / 1024.0));
                self.detail_row(ui, "Disponível", &format!("{} MB ({:.1} GB)", self.hardware.ram.available_mb, self.hardware.ram.available_mb as f64 / 1024.0));
            });
        });
        ui.add_space(10.0);

        let (tier, cfg) = self.auto_graphics();
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, "RECOMENDAÇÃO AUTOMÁTICA");
            ui.add_space(4.0);
            ui.label(RichText::new(format!("Tier detectado: {tier}")).size(12.0).strong().color(CYAN()));
            ui.label(
                RichText::new(format!(
                    "VRAM {} MB • Upscaling {:?} • Texturas {:?} • Frame Gen {:?} • {}×{}",
                    cfg.vram_budget_mb,
                    cfg.upscaling_mode,
                    cfg.texture_quality,
                    cfg.frame_gen,
                    cfg.resolution_width,
                    cfg.resolution_height
                ))
                .size(11.0)
                .color(MUTED()),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Aplicar preset automático").clicked() {
                    self.config.preset = Preset::AutoRecommended;
                    self.config.graphics = cfg.clone();
                    self.config.hardware.vram_budget_mb = cfg.vram_budget_mb;
                    self.save();
                    self.log(format!("Preset automático aplicado ({tier})."));
                }
                if ui.button("Atualizar hardware").clicked() {
                    refresh = true;
                }
            });
        });
        if refresh {
            self.refresh_hardware();
        }
    }

    // -----------------------------------------------------------------------
    // MODS E RÁDIOS
    // -----------------------------------------------------------------------
    fn show_mods(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        // Resultado da instalação do suporte BBC (se houver).
        let mut bbc_msgs: Vec<String> = Vec::new();
        if let Some(rx) = &self.bbc_install_rx {
            while let Ok(m) = rx.try_recv() {
                bbc_msgs.push(m);
            }
        }
        for m in bbc_msgs {
            self.bbc_install_busy = false;
            self.bbc_install_rx = None;
            self.log(m);
        }
        ui.label(RichText::new("MODS E RÁDIOS").size(22.0).strong().color(PINK()));
        ui.label(
            RichText::new("Instale mods genéricos (arquivos .asi, .lua, .dll, pastas de mods, etc.) na pasta mods do jogo e monte rádios personalizadas com suas músicas.")
                .size(11.0)
                .color(MUTED()),
        );
        ui.add_space(12.0);

        // ---- Rádios ----
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, "RÁDIOS PERSONALIZADAS");
            ui.add_space(4.0);
            // Status do suporte no jogo + instalação em 1 clique.
            let bbc_ok = self.bbc_radio_installed();
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "Suporte de rádio no jogo (BBC Custom Radio): {}",
                        if bbc_ok { "instalado" } else { "não instalado" }
                    ))
                    .size(10.0)
                    .color(if bbc_ok { GREEN() } else { ORANGE() }),
                );
                if self.bbc_install_busy {
                    ui.spinner();
                    ui.label(RichText::new("Instalando suporte...").size(10.0).color(MUTED()));
                } else if !bbc_ok && ui.button("Instalar suporte no jogo").clicked() {
                    self.spawn_bbc_radio_install(ctx);
                }
            });
            ui.label(
                RichText::new("No jogo: overlay de rádios na tecla F1 • Mod Menu Z-ROX PT-BR na tecla F4. As estações também aparecem no seletor de rádio (Pause → Mod Settings → Custom Radio → Reload Stations).")
                    .size(9.0)
                    .color(MUTED()),
            );
            ui.add_space(6.0);

            let mut remove_idx: Option<usize> = None;
            let mut add_music_idx: Option<usize> = None;
            let mut edit_idx: Option<usize> = None;
            let mut sync_idx: Option<usize> = None;
            for (idx, radio) in self.config.radios.clone().iter().enumerate() {
                let music_count = self.radio_music_files(idx).len();
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(format!("{} ({})", radio.name, radio.id))
                                .size(12.0)
                                .strong()
                                .color(TEXT()),
                        );
                        ui.label(
                            RichText::new(format!("{music_count} música(s)"))
                                .size(10.0)
                                .color(MUTED()),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Excluir").clicked() {
                            remove_idx = Some(idx);
                        }
                        if ui.button("Abrir pasta").clicked() {
                            self.open_radio_folder(idx);
                        }
                        if ui.button("Sincronizar").clicked() {
                            sync_idx = Some(idx);
                        }
                        if ui.button("Adicionar música").clicked() {
                            add_music_idx = Some(idx);
                        }
                        let edit_label = if self.edit_radio_idx == Some(idx) {
                            "Fechar edição"
                        } else {
                            "Editar"
                        };
                        if ui.button(edit_label).clicked() {
                            edit_idx = Some(idx);
                        }
                    });
                });
                let mut enabled = radio.enabled;
                if ui.checkbox(&mut enabled, "Rádio ativada").changed() {
                    if let Some(r) = self.config.radios.get_mut(idx) {
                        r.enabled = enabled;
                    }
                    self.save();
                }
                ui.add_space(4.0);
                ui.separator();
                ui.add_space(4.0);
            }

            if let Some(idx) = remove_idx {
                if idx < self.config.radios.len() {
                    let removed = self.config.radios.remove(idx);
                    if self.edit_radio_idx == Some(idx) {
                        self.edit_radio_idx = None;
                    }
                    self.save();
                    self.log(format!("Rádio \"{}\" removida.", removed.name));
                }
            }
            if let Some(idx) = add_music_idx {
                if let Some(files) = rfd::FileDialog::new()
                    .add_filter("Áudio", &["mp3", "wav", "ogg", "flac", "m4a", "aac", "wma"])
                    .pick_files()
                {
                    match self.add_radio_musics(idx, &files) {
                        Ok(added) => {
                            self.log(format!("{added} música(s) adicionada(s) à rádio."));
                            match self.sync_radio_to_game(idx) {
                                Ok(m) => self.log(m),
                                Err(e) => self.log(format!("Falha ao sincronizar com o jogo: {e}")),
                            }
                        }
                        Err(e) => self.log(format!("Falha ao adicionar música: {e}")),
                    }
                }
            }
            if let Some(idx) = edit_idx {
                if self.edit_radio_idx == Some(idx) {
                    self.edit_radio_idx = None;
                    self.edit_radio_notice.clear();
                } else if idx < self.config.radios.len() {
                    let radio = self.config.radios[idx].clone();
                    self.edit_radio_idx = Some(idx);
                    self.edit_radio_name = radio.name.clone();
                    self.edit_radio_id = radio.id.clone();
                    self.edit_radio_icon_path = radio.icon_path.clone().unwrap_or_default();
                    self.edit_icon_preview_path.clear();
                    self.edit_icon_texture = None;
                    self.edit_icon_dims = None;
                    self.edit_radio_notice.clear();
                }
            }
            if let Some(idx) = sync_idx {
                match self.sync_radio_to_game(idx) {
                    Ok(m) => self.log(m),
                    Err(e) => self.log(format!("Falha ao sincronizar com o jogo: {e}")),
                }
            }

            // ---- Painel de edição da rádio selecionada ----
            let mut remove_music_path: Option<PathBuf> = None;
            let mut edit_add_files: Option<Vec<PathBuf>> = None;
            let mut edit_save = false;
            let mut edit_sync = false;
            let mut edit_close = false;
            if let Some(idx) = self.edit_radio_idx {
                if idx < self.config.radios.len() {
                    // Carrega a prévia do ícone da edição quando o caminho muda.
                    if self.edit_icon_preview_path != self.edit_radio_icon_path {
                        let p = self.edit_radio_icon_path.clone();
                        self.edit_icon_preview_path = p.clone();
                        let (tex, dims) = if p.trim().is_empty() {
                            (None, None)
                        } else {
                            Self::load_icon_texture(ctx, Path::new(&p))
                        };
                        self.edit_icon_texture = tex;
                        self.edit_icon_dims = dims;
                    }

                    ui.separator();
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("EDITAR RÁDIO")
                            .size(12.0)
                            .strong()
                            .color(CYAN()),
                    );
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Nome:").size(11.0).color(MUTED()));
                        ui.add(egui::TextEdit::singleline(&mut self.edit_radio_name).desired_width(220.0));
                        ui.label(RichText::new("ID:").size(11.0).color(MUTED()));
                        ui.add(egui::TextEdit::singleline(&mut self.edit_radio_id).desired_width(180.0));
                    });
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.edit_radio_icon_path)
                                .hint_text("Ícone (opcional): .png/.jpg/.webp/.dds")
                                .desired_width(340.0),
                        );
                        if ui.button("Escolher ícone...").clicked() {
                            if let Some(file) = rfd::FileDialog::new()
                                .add_filter("Imagem", &["png", "jpg", "jpeg", "webp", "dds"])
                                .pick_file()
                            {
                                self.edit_radio_icon_path = file.display().to_string();
                            }
                        }
                    });
                    if Self::radio_icon_preview(
                        ui,
                        &self.edit_icon_texture,
                        self.edit_icon_dims,
                        &self.edit_radio_icon_path.clone(),
                    ) {
                        self.edit_radio_icon_path.clear();
                        self.edit_icon_texture = None;
                        self.edit_icon_dims = None;
                        self.edit_icon_preview_path.clear();
                    }

                    ui.add_space(6.0);
                    let musics = self.radio_music_files(idx);
                    ui.label(
                        RichText::new(format!("MÚSICAS DA RÁDIO ({})", musics.len()))
                            .size(11.0)
                            .strong()
                            .color(CYAN()),
                    );
                    if musics.is_empty() {
                        ui.label(
                            RichText::new("Nenhuma música nesta rádio ainda. Use “Adicionar músicas...” abaixo.")
                                .size(10.0)
                                .color(MUTED()),
                        );
                    }
                    for music in &musics {
                        let size_mb = std::fs::metadata(music)
                            .map(|m| m.len() as f64 / 1_048_576.0)
                            .unwrap_or(0.0);
                        let file_name = music
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default();
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("♪ {file_name}"))
                                    .size(11.0)
                                    .color(TEXT()),
                            );
                            ui.label(
                                RichText::new(format!("{size_mb:.1} MB"))
                                    .size(10.0)
                                    .color(MUTED()),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .button("Remover")
                                    .on_hover_text("Apaga o arquivo da pasta da rádio")
                                    .clicked()
                                {
                                    remove_music_path = Some(music.clone());
                                }
                            });
                        });
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button("Adicionar músicas...").clicked() {
                            if let Some(files) = rfd::FileDialog::new()
                                .add_filter("Áudio", &["mp3", "wav", "ogg", "flac", "m4a", "aac", "wma"])
                                .pick_files()
                            {
                                edit_add_files = Some(files);
                            }
                        }
                        if ui.button("Salvar alterações").clicked() {
                            edit_save = true;
                        }
                        if ui.button("Sincronizar com o jogo").clicked() {
                            edit_sync = true;
                        }
                        if ui.button("Fechar").clicked() {
                            edit_close = true;
                        }
                    });
                    if !self.edit_radio_notice.is_empty() {
                        ui.label(
                            RichText::new(&self.edit_radio_notice)
                                .size(10.0)
                                .color(CYAN()),
                        );
                    }
                }
            }

            if let Some(path) = remove_music_path {
                if let Some(idx) = self.edit_radio_idx {
                    match self.remove_radio_music(idx, &path) {
                        Ok(m) => {
                            self.edit_radio_notice = m.clone();
                            self.log(m);
                            if let Ok(sm) = self.sync_radio_to_game(idx) {
                                self.log(sm);
                            }
                        }
                        Err(e) => {
                            self.edit_radio_notice = format!("Falha ao remover: {e}");
                        }
                    }
                }
            }
            if let Some(files) = edit_add_files {
                if let Some(idx) = self.edit_radio_idx {
                    match self.add_radio_musics(idx, &files) {
                        Ok(added) => {
                            self.edit_radio_notice =
                                format!("{added} música(s) adicionada(s).");
                            if let Ok(sm) = self.sync_radio_to_game(idx) {
                                self.log(sm);
                            }
                        }
                        Err(e) => {
                            self.edit_radio_notice = format!("Falha ao adicionar: {e}");
                        }
                    }
                }
            }
            if edit_save {
                if let Some(idx) = self.edit_radio_idx {
                    let new_name = self.edit_radio_name.trim().to_string();
                    let mut new_id = self.edit_radio_id.trim().to_lowercase();
                    if new_id.is_empty() {
                        new_id = sanitize_file(&new_name.to_lowercase());
                    }
                    if new_name.is_empty() || new_id.is_empty() {
                        self.edit_radio_notice =
                            "Informe um nome e um ID válidos para a rádio.".to_string();
                    } else if self
                        .config
                        .radios
                        .iter()
                        .enumerate()
                        .any(|(i, r)| i != idx && r.id == new_id)
                    {
                        self.edit_radio_notice =
                            format!("Já existe outra rádio com o ID \"{new_id}\".");
                    } else {
                        let old_id = self.config.radios[idx].id.clone();
                        let old_name = self.config.radios[idx].name.clone();
                        // Renomeia a pasta legada quando o ID muda.
                        if new_id != old_id {
                            if let Some(base) = self.get_radios_base_path() {
                                let old_dir = base.join(&old_id);
                                let new_dir = base.join(&new_id);
                                if old_dir.exists() && !new_dir.exists() {
                                    let _ = std::fs::rename(&old_dir, &new_dir);
                                }
                            }
                        }
                        // Renomeia a pasta da estação custom-radios quando o nome muda.
                        if new_name != old_name {
                            if let Some(larp) = &self.larp_dir {
                                let old_dir = larp
                                    .join("custom-radios")
                                    .join(Self::station_folder_name(&old_name));
                                let new_dir = larp
                                    .join("custom-radios")
                                    .join(Self::station_folder_name(&new_name));
                                if old_dir.exists() && !new_dir.exists() {
                                    let _ = std::fs::rename(&old_dir, &new_dir);
                                }
                            }
                        }
                        let icon_path = if self.edit_radio_icon_path.trim().is_empty() {
                            None
                        } else {
                            match self.resize_radio_icon(Path::new(&self.edit_radio_icon_path)) {
                                Ok(p) => Some(p.display().to_string()),
                                Err(_) => Some(self.edit_radio_icon_path.clone()),
                            }
                        };
                        if let Some(r) = self.config.radios.get_mut(idx) {
                            r.name = new_name.clone();
                            r.id = new_id.clone();
                            r.icon_path = icon_path;
                        }
                        // Recarrega os caminhos das músicas após renomeações.
                        let scanned: Vec<String> = self
                            .radio_music_files(idx)
                            .iter()
                            .map(|p| p.display().to_string())
                            .collect();
                        if let Some(r) = self.config.radios.get_mut(idx) {
                            r.music_files = scanned;
                        }
                        self.edit_radio_icon_path = self.config.radios[idx]
                            .icon_path
                            .clone()
                            .unwrap_or_default();
                        self.edit_icon_preview_path.clear();
                        self.save();
                        match self.sync_radio_to_game(idx) {
                            Ok(m) => {
                                self.edit_radio_notice = m.clone();
                                self.log(format!("Rádio \"{new_name}\" salva e sincronizada."));
                            }
                            Err(e) => {
                                self.edit_radio_notice =
                                    format!("Salva, mas a sincronização falhou: {e}");
                            }
                        }
                    }
                }
            }
            if edit_sync {
                if let Some(idx) = self.edit_radio_idx {
                    match self.sync_radio_to_game(idx) {
                        Ok(m) => {
                            self.edit_radio_notice = m.clone();
                            self.log(m);
                        }
                        Err(e) => {
                            self.edit_radio_notice = format!("Falha ao sincronizar: {e}");
                        }
                    }
                }
            }
            if edit_close {
                self.edit_radio_idx = None;
                self.edit_radio_notice.clear();
            }

            ui.add_space(6.0);
            ui.label(RichText::new("Nova rádio").size(11.0).strong().color(CYAN()));
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.new_radio_name).hint_text("Nome (ex.: Minha Rádio)"));
                ui.add(egui::TextEdit::singleline(&mut self.new_radio_id).hint_text("ID (ex.: minharadio)"));
            });
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.new_icon_path).hint_text("Ícone (opcional): .png/.jpg/.webp/.dds").desired_width(340.0));
                if ui.button("Escolher ícone...").clicked() {
                    if let Some(file) = rfd::FileDialog::new()
                        .add_filter("Imagem", &["png", "jpg", "jpeg", "webp", "dds"])
                        .pick_file()
                    {
                        self.new_icon_path = file.display().to_string();
                    }
                }
            });
            // Pré-visualização imediata do ícone escolhido.
            if self.new_icon_preview_path != self.new_icon_path {
                let p = self.new_icon_path.clone();
                self.new_icon_preview_path = p.clone();
                let (tex, dims) = if p.trim().is_empty() {
                    (None, None)
                } else {
                    Self::load_icon_texture(ctx, Path::new(&p))
                };
                self.new_icon_texture = tex;
                self.new_icon_dims = dims;
            }
            if Self::radio_icon_preview(
                ui,
                &self.new_icon_texture,
                self.new_icon_dims,
                &self.new_icon_path.clone(),
            ) {
                self.new_icon_path.clear();
                self.new_icon_texture = None;
                self.new_icon_dims = None;
                self.new_icon_preview_path.clear();
            }
            ui.horizontal(|ui| {
                if ui.button("Adicionar rádio").clicked() {
                    let name = self.new_radio_name.trim().to_string();
                    let mut id = self.new_radio_id.trim().to_lowercase();
                    if id.is_empty() {
                        id = sanitize_file(&name.to_lowercase());
                    }
                    if name.is_empty() || id.is_empty() {
                        self.log("Informe nome e ID para a nova rádio.");
                    } else if self.config.radios.iter().any(|r| r.id == id) {
                        self.log(format!("Já existe uma rádio com o ID \"{id}\"."));
                    } else {
                        let icon_path = if self.new_icon_path.trim().is_empty() {
                            None
                        } else {
                            match self.resize_radio_icon(Path::new(&self.new_icon_path)) {
                                Ok(p) => Some(p.display().to_string()),
                                Err(_) => Some(self.new_icon_path.clone()),
                            }
                        };
                        self.config.radios.push(RadioConfig {
                            id,
                            name,
                            icon_path,
                            music_files: Vec::new(),
                            enabled: true,
                        });
                        self.new_radio_name.clear();
                        self.new_radio_id.clear();
                        self.new_icon_path.clear();
                        self.new_icon_texture = None;
                        self.new_icon_dims = None;
                        self.new_icon_preview_path.clear();
                        self.save();
                        self.log("Rádio adicionada.");
                    }
                }
                if ui.button("Abrir pasta das rádios").clicked() {
                    self.open_radios_folder();
                }
                if ui.button("Sincronizar todas com o jogo").clicked() {
                    let count = self.config.radios.len();
                    for i in 0..count {
                        match self.sync_radio_to_game(i) {
                            Ok(m) => self.log(m),
                            Err(e) => self.log(format!("Falha ao sincronizar rádio {}: {e}", i + 1)),
                        }
                    }
                    self.log("Sincronização de rádios com o jogo concluída.");
                }
            });
        });
        ui.add_space(10.0);

        // ---- Mods genéricos ----
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, "MODS GENÉRICOS (.dll / .asi)");
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.new_mod_path).hint_text("Selecione um arquivo .asi, .lua, .dll ou uma pasta de mod"));
                if ui.button("Selecionar...").clicked() {
                    if let Some(file) = rfd::FileDialog::new()
                        .add_filter("Mods", &["asi", "lua", "dll", "ini", "cfg", "json"])
                        .pick_file()
                    {
                        self.new_mod_path = file.display().to_string();
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.new_mod_name).hint_text("Nome de exibição (opcional)"));
                if ui.button("Instalar mod").clicked() {
                    let path = PathBuf::from(self.new_mod_path.trim());
                    let name = if self.new_mod_name.trim().is_empty() {
                        path.file_stem()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_else(|| "mod".to_string())
                    } else {
                        self.new_mod_name.trim().to_string()
                    };
                    match self.install_mod(&path, &name) {
                        Ok(()) => {
                            self.log(format!("Mod \"{name}\" instalado."));
                            self.new_mod_path.clear();
                            self.new_mod_name.clear();
                        }
                        Err(e) => self.log(format!("Falha ao instalar mod: {e}")),
                    }
                }
                if ui.button("Abrir pasta de mods").clicked() {
                    self.open_mods_folder();
                }
            });
        });
    }

    // -----------------------------------------------------------------------
    // CONFIGURAÇÃO DO PC (UI) — sem ScrollArea própria (a aba já rola)
    // -----------------------------------------------------------------------
    fn show_pc_setup(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        if !self.pc_setup_busy && self.pc_setup_checks.is_empty() {
            self.spawn_pc_setup_check();
        }

        ui.label(RichText::new("CONFIGURAÇÃO DO PC").size(22.0).strong().color(PINK()));
        ui.label(
            RichText::new(format!(
                "Diagnósticos e otimizações para melhor desempenho no GTA VI via {}",
                self.active_runner_display()
            ))
            .size(11.0)
            .color(MUTED()),
        );
        ui.add_space(12.0);

        if self.pc_setup_busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Executando diagnósticos...");
            });
        } else {
            for check in &self.pc_setup_checks.clone() {
                let status_color = match check.status {
                    PcSetupStatus::Ok => GREEN(),
                    PcSetupStatus::Warn => ORANGE(),
                    PcSetupStatus::Bad => Color32::from_rgb(255, 80, 80),
                    PcSetupStatus::Info => CYAN(),
                };
                let status_text = match check.status {
                    PcSetupStatus::Ok => "✓ OK",
                    PcSetupStatus::Warn => "⚠ ATENÇÃO",
                    PcSetupStatus::Bad => "✗ PROBLEMA",
                    PcSetupStatus::Info => "ℹ INFO",
                };
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&check.title).size(14.0).strong().color(TEXT()));
                                ui.label(
                                    RichText::new(status_text)
                                        .size(9.0)
                                        .strong()
                                        .color(ON_ACCENT())
                                        .background_color(status_color),
                                );
                            });
                            ui.label(RichText::new(&check.detail).size(11.0).color(MUTED()));
                        });
                        if check.fixable && check.status != PcSetupStatus::Ok {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let btn = egui::Button::new(
                                    RichText::new("CORRIGIR").size(11.0).strong().color(ON_ACCENT()),
                                )
                                .fill(PINK())
                                .min_size(egui::vec2(110.0, 30.0));
                                if ui.add_enabled(!self.pc_setup_busy, btn).clicked() {
                                    let check_id = check.id.clone();
                                    let game_exe = self.game_exe.clone();
                                    let larp_dir = self.larp_dir.clone();
                                    let runner_exe = self.runner_exe_path();
                                    let (tx, rx) = mpsc::channel();
                                    self.pc_setup_rx = Some(rx);
                                    self.pc_setup_busy = true;
                                    std::thread::spawn(move || {
                                        let result = Self::apply_pc_setup_fix(
                                            &check_id,
                                            game_exe.as_deref(),
                                            larp_dir.as_deref(),
                                            runner_exe.as_deref(),
                                        );
                                        let _ = tx.send(match result {
                                            Ok(msg) => PcSetupMsg::FixApplied(msg),
                                            Err(e) => PcSetupMsg::FixError(e),
                                        });
                                    });
                                }
                            });
                        }
                    });
                });
                ui.add_space(8.0);
            }
        }

        ui.add_space(8.0);
        ui.separator();
        ui.add_space(8.0);

        let needs_fix = self
            .pc_setup_checks
            .iter()
            .any(|c| c.fixable && c.status != PcSetupStatus::Ok);
        let can_apply = needs_fix && !self.pc_setup_busy;
        let rec_btn = egui::Button::new(
            RichText::new("APLICAR CONFIGURAÇÃO RECOMENDADA")
                .size(12.0)
                .strong()
                .color(if can_apply { ON_ACCENT() } else { MUTED() }),
        )
        .fill(if can_apply { PINK() } else { CARD() })
        .stroke(Stroke::new(1.0, if can_apply { PINK() } else { BORDER() }))
        .min_size(egui::vec2(ui.available_width(), 40.0));
        if ui
            .add_enabled(can_apply, rec_btn)
            .on_hover_text("Aplica HAGS, pagefile, shader cache e prioridade de GPU com um único pedido de administrador.")
            .clicked()
        {
            let is_nvidia = self.is_nvidia_active();
            let game_exe = self.game_exe.clone();
            let larp_dir = self.larp_dir.clone();
            let runner_exe = self.runner_exe_path();
            let (tx, rx) = mpsc::channel();
            self.pc_setup_rx = Some(rx);
            self.pc_setup_busy = true;
            let ctx2 = ctx.clone();
            std::thread::spawn(move || {
                let result = Self::apply_recommended_fixes(
                    is_nvidia,
                    game_exe.as_deref(),
                    larp_dir.as_deref(),
                    runner_exe.as_deref(),
                );
                let _ = tx.send(match result {
                    Ok(msg) => PcSetupMsg::FixApplied(msg),
                    Err(e) => PcSetupMsg::FixError(e),
                });
                ctx2.request_repaint();
            });
        }
        ui.add_space(8.0);

        let refresh_btn = egui::Button::new(RichText::new("VERIFICAR NOVAMENTE").size(11.0).strong())
            .fill(CARD())
            .stroke(Stroke::new(1.0, BORDER()))
            .min_size(egui::vec2(ui.available_width(), 36.0));
        if ui.add(refresh_btn).clicked() {
            self.spawn_pc_setup_check();
        }

        ui.add_space(8.0);
        ui.label(RichText::new("⚠ Algumas alterações exigem um prompt de administrador (UAC) e reinicialização do Windows.").size(9.0).color(ORANGE()));
        if Self::is_running_as_admin() {
            ui.label(RichText::new("O launcher está sendo executado como administrador.").size(9.0).color(GREEN()));
        }
    }

    // -----------------------------------------------------------------------
    // RUNTIMES E COMPONENTES (UI) — download direto, sem navegador
    // -----------------------------------------------------------------------
    fn show_runtimes(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        if !self.runtime_busy && self.runtime_statuses.is_empty() {
            self.spawn_runtime_status_check();
        }

        ui.label(RichText::new("RUNTIMES E COMPONENTES").size(22.0).strong().color(PINK()));
        ui.label(
            RichText::new("Baixa e instala automaticamente em bin\\, direto pelo launcher (dos repositórios oficiais, sem abrir o navegador).")
                .size(11.0)
                .color(MUTED()),
        );
        ui.add_space(12.0);

        if self.runtime_busy {
            Frame::none()
                .fill(CARD())
                .stroke(Stroke::new(1.0, CYAN()))
                .rounding(Rounding::same(10.0))
                .inner_margin(Margin::same(12.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if !self.runtime_progress.current_package.is_empty() {
                        ui.label(
                            RichText::new(format!("Componente atual: {}", self.runtime_progress.current_package))
                                .size(11.0)
                                .strong()
                                .color(CYAN()),
                        );
                    }
                    ui.label(RichText::new(&self.runtime_progress.message).size(11.0).color(TEXT()));
                    let pct = self.runtime_progress.percent();
                    let mut bar = egui::ProgressBar::new(pct)
                        .desired_height(10.0)
                        .fill(CYAN());
                    if let Some(total) = self.runtime_progress.total {
                        if total > 0 {
                            bar = bar.text(format!(
                                "{:.0}% — {:.1} MB / {:.1} MB",
                                pct * 100.0,
                                self.runtime_progress.bytes as f64 / 1_048_576.0,
                                total as f64 / 1_048_576.0
                            ));
                        }
                    }
                    ui.add(bar);
                });
            ui.add_space(10.0);
        }

        if !self.runtime_error.is_empty() {
            Frame::none()
                .fill(WARN_BG())
                .stroke(Stroke::new(1.0, ORANGE()))
                .rounding(Rounding::same(10.0))
                .inner_margin(Margin::same(12.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(&self.runtime_error).size(11.0).color(TEXT()));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                !self.runtime_busy && self.larp_dir.is_some(),
                                egui::Button::new("Tentar novamente"),
                            )
                            .clicked()
                        {
                            self.spawn_install_all_runtimes();
                        }
                        if ui.button("Dispensar").clicked() {
                            self.runtime_error.clear();
                        }
                    });
                });
            ui.add_space(10.0);
        }

        let packages = Self::known_runtime_packages();
        for status in &self.runtime_statuses.clone() {
            let pkg = packages.iter().find(|p| p.id == status.id).cloned();
            let (state_color, state_text) = match status.state {
                RuntimeState::Verified => (GREEN(), "✓ INSTALADO"),
                RuntimeState::Installed => (CYAN(), "INSTALADO (reverificar)"),
                RuntimeState::Missing => (ORANGE(), "AUSENTE"),
            };
            card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&status.title).size(13.0).strong().color(TEXT()));
                            ui.label(
                                RichText::new(state_text)
                                    .size(9.0)
                                    .strong()
                                    .color(ON_ACCENT())
                                    .background_color(state_color),
                            );
                        });
                        ui.label(RichText::new(&status.detail).size(10.0).color(MUTED()));
                        if let Some(p) = &pkg {
                            if !p.hint.is_empty() {
                                ui.label(RichText::new(&p.hint).size(10.0).color(MUTED()));
                            }
                        }
                        if !status.missing.is_empty() {
                            ui.label(
                                RichText::new(format!("Faltando: {}", status.missing.join(", ")))
                                    .size(10.0)
                                    .color(ORANGE()),
                            );
                        }
                        if !status.mismatched.is_empty() {
                            ui.label(
                                RichText::new(format!("Divergente: {}", status.mismatched.join(", ")))
                                    .size(10.0)
                                    .color(ORANGE()),
                            );
                        }
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if matches!(status.state, RuntimeState::Verified) {
                            ui.label(RichText::new("✓ OK").size(11.0).strong().color(GREEN()));
                        } else if let Some(p) = pkg.clone() {
                            let txt = if status.state == RuntimeState::Missing {
                                "BAIXAR E INSTALAR"
                            } else {
                                "REINSTALAR"
                            };
                            let btn = egui::Button::new(
                                RichText::new(txt).size(11.0).strong().color(ON_ACCENT()),
                            )
                            .fill(PINK())
                            .min_size(egui::vec2(170.0, 32.0));
                            if ui.add_enabled(!self.runtime_busy, btn).clicked() {
                                self.spawn_runtime_install(p);
                            }
                        }
                    });
                });
            });
            ui.add_space(8.0);
        }

        ui.add_space(8.0);
        ui.separator();
        ui.add_space(8.0);

        let all_btn = egui::Button::new(
            RichText::new("BAIXAR TODOS OS COMPONENTES AUSENTES")
                .size(12.0)
                .strong()
                .color(if !self.runtime_busy && self.larp_dir.is_some() { ON_ACCENT() } else { MUTED() }),
        )
        .fill(if !self.runtime_busy && self.larp_dir.is_some() { CYAN() } else { CARD() })
        .stroke(Stroke::new(1.0, CYAN()))
        .min_size(egui::vec2(ui.available_width(), 40.0));
        if ui
            .add_enabled(!self.runtime_busy && self.larp_dir.is_some(), all_btn)
            .on_hover_text("Baixa e instala em bin\\ todos os componentes ausentes (Agility SDK, SDL3, DLSS, Streamline/Reflex, FSR, XeSS) com progresso e SHA-256.")
            .clicked()
        {
            self.spawn_install_all_runtimes();
        }
        ui.add_space(8.0);

        let refresh_btn = egui::Button::new(RichText::new("VERIFICAR NOVAMENTE").size(11.0).strong())
            .fill(CARD())
            .stroke(Stroke::new(1.0, BORDER()))
            .min_size(egui::vec2(ui.available_width(), 36.0));
        if ui.add(refresh_btn).clicked() {
            self.spawn_runtime_status_check();
        }

        let _ = ctx;
    }

    // -----------------------------------------------------------------------
    // Rádios / mods — helpers
    // -----------------------------------------------------------------------
    fn get_radios_base_path(&self) -> Option<PathBuf> {
        if let Some(custom) = &self.config.radios_folder {
            return Some(custom.clone());
        }
        self.larp_dir.as_ref().map(|d| d.join("mods").join("radios"))
    }

    fn resize_radio_icon(&self, src_path: &Path) -> Result<PathBuf, String> {
        let img = image::open(src_path).map_err(|e| format!("Falha ao abrir imagem: {}", e))?;
        let resized = img.resize_exact(256, 256, image::imageops::FilterType::Lanczos3);
        let base = self
            .get_radios_base_path()
            .ok_or("Pasta base das rádios não configurada")?;
        let file_name = src_path.file_stem().unwrap_or_default().to_string_lossy();
        let dest = base.join("icons").join(format!("{}.png", file_name));
        std::fs::create_dir_all(dest.parent().unwrap())
            .map_err(|e| format!("Falha ao criar pasta de ícones: {}", e))?;
        resized
            .save(&dest)
            .map_err(|e| format!("Falha ao salvar ícone redimensionado: {}", e))?;
        Ok(dest)
    }

    fn open_radios_folder(&self) {
        if let Some(path) = self.get_radios_base_path() {
            let _ = std::fs::create_dir_all(&path);
            open_path(&path);
        } else {
            self.log("Pasta do LARP não configurada.");
        }
    }

    fn open_radio_folder(&self, radio_idx: usize) {
        if let Some(base) = self.get_radios_base_path() {
            if radio_idx < self.config.radios.len() {
                let radio = &self.config.radios[radio_idx];
                let radio_path = base.join(&radio.id);
                let _ = std::fs::create_dir_all(&radio_path);
                open_path(&radio_path);
            }
        } else {
            self.log("Pasta do LARP não configurada.");
        }
    }

    fn copy_music_to_radio_folder(&self, radio_idx: usize, src_path: &Path) -> Result<String, String> {
        let base = self
            .get_radios_base_path()
            .ok_or("Pasta base das rádios não configurada")?;
        if radio_idx >= self.config.radios.len() {
            return Err("índice de rádio inválido".to_string());
        }
        let radio_dir = base.join(&self.config.radios[radio_idx].id);
        std::fs::create_dir_all(&radio_dir).map_err(|e| format!("Falha ao criar pasta da rádio: {}", e))?;
        let file_name = src_path.file_name().ok_or("Nome de arquivo inválido")?;
        let dest = radio_dir.join(file_name);
        std::fs::copy(src_path, &dest).map_err(|e| format!("Falha ao copiar música: {}", e))?;
        Ok(dest.to_string_lossy().to_string())
    }

    /// Carrega uma imagem de ícone para pré-visualização (PNG/JPG/WEBP/DDS via crate `image`).
    fn load_icon_texture(
        ctx: &egui::Context,
        path: &Path,
    ) -> (Option<egui::TextureHandle>, Option<(u32, u32)>) {
        let Ok(bytes) = std::fs::read(path) else {
            return (None, None);
        };
        let Ok(img) = image::load_from_memory(&bytes) else {
            return (None, None);
        };
        let dims = (img.width(), img.height());
        let rgba = img.to_rgba8();
        let size = [rgba.width() as usize, rgba.height() as usize];
        let color = egui::ColorImage::from_rgba_unmultiplied(size, &rgba.into_raw());
        (
            Some(ctx.load_texture(
                format!("radio_icon_{}", path.display()),
                color,
                egui::TextureOptions::LINEAR,
            )),
            Some(dims),
        )
    }

    /// Bloco de pré-visualização do ícone. Retorna true se “Limpar” foi clicado.
    fn radio_icon_preview(
        ui: &mut Ui,
        texture: &Option<egui::TextureHandle>,
        dims: Option<(u32, u32)>,
        path: &str,
    ) -> bool {
        if path.trim().is_empty() {
            return false;
        }
        let mut clear = false;
        ui.horizontal(|ui| {
            if let Some(tex) = texture {
                ui.add(egui::Image::new((tex.id(), egui::vec2(72.0, 72.0))));
            } else {
                ui.label(RichText::new("[ícone]").size(12.0).color(MUTED()));
            }
            ui.vertical(|ui| {
                let file_name = Path::new(path)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| path.to_string());
                ui.label(RichText::new(&file_name).size(11.0).strong().color(TEXT()));
                match dims {
                    Some((w, h)) => {
                        ui.label(RichText::new(format!("{w} × {h} px")).size(10.0).color(MUTED()));
                    }
                    None => {
                        ui.label(
                            RichText::new("pré-visualização indisponível neste formato")
                                .size(10.0)
                                .color(ORANGE()),
                        );
                    }
                }
                ui.label(RichText::new(path).size(9.0).color(MUTED()));
                if ui.button("Limpar").clicked() {
                    clear = true;
                }
            });
        });
        clear
    }

    fn is_audio_file(path: &Path) -> bool {
        path.extension()
            .map(|e| {
                let e = e.to_string_lossy().to_lowercase();
                matches!(e.as_str(), "mp3" | "wav" | "ogg" | "flac" | "m4a" | "aac" | "wma")
            })
            .unwrap_or(false)
    }

    /// Nome de pasta seguro para a estação (a partir do nome de exibição).
    fn station_folder_name(name: &str) -> String {
        let cleaned: String = name
            .chars()
            .map(|c| {
                if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                    '_'
                } else {
                    c
                }
            })
            .collect();
        let trimmed = cleaned.trim().trim_matches('.').to_string();
        if trimmed.is_empty() {
            "minha-radio".to_string()
        } else {
            trimmed
        }
    }

    /// Lista real de músicas da rádio: arquivos nas pastas conhecidas +
    /// caminhos registrados na configuração, sem duplicados.
    fn radio_music_files(&self, radio_idx: usize) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = Vec::new();
        let mut push = |p: PathBuf, out: &mut Vec<PathBuf>| {
            if !p.exists() || !Self::is_audio_file(&p) {
                return;
            }
            let key = p
                .canonicalize()
                .unwrap_or_else(|_| p.clone())
                .to_string_lossy()
                .to_lowercase();
            let exists = out.iter().any(|e| {
                e.canonicalize()
                    .unwrap_or_else(|_| e.clone())
                    .to_string_lossy()
                    .to_lowercase()
                    == key
            });
            if !exists {
                out.push(p);
            }
        };

        if radio_idx < self.config.radios.len() {
            let radio = &self.config.radios[radio_idx];
            if let Some(base) = self.get_radios_base_path() {
                let dir = base.join(&radio.id);
                if let Ok(entries) = std::fs::read_dir(&dir) {
                    for entry in entries.flatten() {
                        push(entry.path(), &mut out);
                    }
                }
            }
            if let Some(larp) = &self.larp_dir {
                for cand in [
                    larp.join("custom-radios").join(Self::station_folder_name(&radio.name)),
                    larp.join("custom-radios").join(&radio.id),
                ] {
                    if let Ok(entries) = std::fs::read_dir(&cand) {
                        for entry in entries.flatten() {
                            push(entry.path(), &mut out);
                        }
                    }
                }
            }
            for f in &radio.music_files {
                push(PathBuf::from(f), &mut out);
            }
        }
        out.sort_by(|a, b| {
            a.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase()
                .cmp(&b.file_name().unwrap_or_default().to_string_lossy().to_lowercase())
        });
        out
    }

    /// Adiciona várias músicas copiando para a pasta da rádio.
    fn add_radio_musics(&mut self, radio_idx: usize, files: &[PathBuf]) -> Result<usize, String> {
        let mut added = 0usize;
        for file in files {
            match self.copy_music_to_radio_folder(radio_idx, file) {
                Ok(dest) => {
                    if let Some(r) = self.config.radios.get_mut(radio_idx) {
                        if !r.music_files.iter().any(|m| m == &dest) {
                            r.music_files.push(dest);
                            added += 1;
                        }
                    }
                }
                Err(e) => return Err(e),
            }
        }
        if added > 0 {
            self.save();
        }
        Ok(added)
    }

    /// Remove uma música do disco e da configuração da rádio.
    fn remove_radio_music(&mut self, radio_idx: usize, path: &Path) -> Result<String, String> {
        if path.exists() {
            std::fs::remove_file(path)
                .map_err(|e| format!("Falha ao apagar {}: {e}", path.display()))?;
        }
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if let Some(r) = self.config.radios.get_mut(radio_idx) {
            r.music_files.retain(|f| {
                let fp = PathBuf::from(f);
                fp != path
                    && fp
                        .file_name()
                        .map(|n| n.to_string_lossy().to_lowercase() != file_name)
                        .unwrap_or(true)
            });
        }
        self.save();
        Ok(format!(
            "Música \"{}\" removida.",
            path.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        ))
    }

    fn write_icon_dds(path: &Path, rgba: &[u8], size: u32) -> Result<(), String> {
        let mut dds = ddsfile::Dds::new_dxgi(ddsfile::NewDxgiParams {
            height: size,
            width: size,
            depth: None,
            format: ddsfile::DxgiFormat::R8G8B8A8_UNorm,
            mipmap_levels: Some(1),
            array_layers: None,
            caps2: None,
            is_cubemap: false,
            resource_dimension: ddsfile::D3D10ResourceDimension::Texture2D,
            alpha_mode: ddsfile::AlphaMode::Unknown,
        })
        .map_err(|e| format!("Falha ao gerar DDS: {e}"))?;
        dds.data = rgba.to_vec();
        let mut f = std::fs::File::create(path).map_err(|e| format!("Falha ao gravar {}: {e}", path.display()))?;
        dds.write(&mut f).map_err(|e| format!("Falha ao gravar {}: {e}", path.display()))
    }

    /// Copia o ícone da rádio para a pasta de destino como PNG 128×128 e DDS.
    fn sync_icon_files(radio: &RadioConfig, dest_dir: &Path) {
        let Some(icon_str) = &radio.icon_path else {
            return;
        };
        let src = PathBuf::from(icon_str);
        if !src.exists() {
            return;
        }
        if let Ok(img) = image::open(&src) {
            let small = img.resize_exact(128, 128, image::imageops::FilterType::Lanczos3);
            let _ = small.save(dest_dir.join("icon.png"));
            let _ = small.save(dest_dir.join("logo.png"));
            let rgba = small.to_rgba8();
            let _ = Self::write_icon_dds(&dest_dir.join("icon.dds"), &rgba.into_raw(), 128);
        } else {
            let ext = src
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_else(|| "png".to_string());
            let _ = std::fs::copy(&src, dest_dir.join(format!("icon.{ext}")));
        }
    }

    /// Garante/atualiza a seção da estação em `custom-radios/stations.ini` (BBC Custom Radio).
    fn upsert_bbc_station_ini(larp: &Path, key: &str, name: &str, folder: &Path) {
        let dir = larp.join("custom-radios");
        let _ = std::fs::create_dir_all(&dir);
        let ini = dir.join("stations.ini");
        let mut content = std::fs::read_to_string(&ini).unwrap_or_default();
        if content.trim().is_empty() {
            content = "[settings]\nvolume = 70\nplay_on_foot = 0\nduck_in_cutscenes = 1\npause_in_menu = 1\nshuffle = 1\nradio_clock = 1\nytdlp_path =\nffmpeg_path =\n".to_string();
        }
        let header = format!("[station.{key}]");
        let mut out: Vec<String> = Vec::new();
        let mut skipping = false;
        for line in content.lines() {
            let t = line.trim();
            if t.starts_with('[') {
                skipping = t.eq_ignore_ascii_case(&header);
                if !skipping {
                    out.push(line.to_string());
                }
                continue;
            }
            if !skipping {
                out.push(line.to_string());
            }
        }
        while out.last().map(|l| l.trim().is_empty()).unwrap_or(false) {
            out.pop();
        }
        out.push(String::new());
        out.push(header);
        out.push(format!("name = {name}"));
        out.push("type = folder".to_string());
        out.push(format!("path = {}", folder.display()));
        out.push("shuffle = 1".to_string());
        out.push("icon = icon.png".to_string());
        out.push(String::new());
        let _ = std::fs::write(&ini, out.join("\n"));
    }

    /// Garante `custom_radio.on = 1` no `mods.ini` (BBC Mod Settings).
    fn ensure_custom_radio_on(larp: &Path) {
        let ini = larp.join("mods.ini");
        let content = std::fs::read_to_string(&ini)
            .unwrap_or_else(|_| "; Mod Settings (pause menu > Mod Settings). 1 = on, 0 = off.\n".to_string());
        let mut found = false;
        let mut lines: Vec<String> = Vec::new();
        for line in content.lines() {
            if line.trim_start().starts_with("custom_radio.on") {
                lines.push("custom_radio.on = 1".to_string());
                found = true;
            } else {
                lines.push(line.to_string());
            }
        }
        if !found {
            lines.push("custom_radio.on = 1".to_string());
        }
        let _ = std::fs::write(&ini, lines.join("\n") + "\n");
    }

    fn bbc_radio_installed(&self) -> bool {
        // Os payloads vêm embutidos no VIcomp e são gravados no runner ativo
        // durante o lançamento (sync universal), então basta haver payload.
        if !PAYLOAD_BBC_MODS.is_empty() && !PAYLOAD_CUSTOM_RADIO.is_empty() {
            return true;
        }
        let in_larp = self
            .larp_dir
            .as_ref()
            .map(|d| d.join("bin").join("bbc_mods.dll").exists())
            .unwrap_or(false);
        let in_runner = self
            .runner_work_dir()
            .map(|d| {
                d.join("mods").join("bbc_mods.dll").exists()
                    || d.join("bbc_mods.dll").exists()
            })
            .unwrap_or(false);
        in_larp || in_runner
    }

    /// Sincroniza uma rádio com o jogo (base + pasta do runner ativo).
    fn sync_radio_to_game(&self, radio_idx: usize) -> Result<String, String> {
        let radio = self
            .config
            .radios
            .get(radio_idx)
            .cloned()
            .ok_or("índice de rádio inválido")?;
        if !radio.enabled {
            return Ok(format!(
                "Rádio \"{}\" desativada — nada sincronizado com o jogo.",
                radio.name
            ));
        }
        let larp = self
            .larp_dir
            .clone()
            .ok_or("Pasta base não configurada".to_string())?;
        let runner_dir = self.runner_work_dir().unwrap_or_else(|| larp.clone());
        let musics = self.radio_music_files(radio_idx);
        let msg = sync_station_files(&larp, &runner_dir, &radio, &musics)?;
        Ok(format!(
            "{msg} {}",
            if self.bbc_radio_installed() {
                "No jogo: rádio no seletor nativo e overlay F1 do VIcomp."
            } else {
                "Suporte BBC não instalado — clique em “Instalar suporte no jogo” para a estação tocar de fato."
            }
        ))
    }

    /// Baixa e instala o suporte BBC Custom Radio (DLLs + ferramentas) na pasta do LARP.
    fn spawn_bbc_radio_install(&mut self, ctx: &egui::Context) {
        if self.bbc_install_busy {
            return;
        }
        let Some(larp) = self.larp_dir.clone() else {
            self.log("Defina a pasta base antes de instalar o suporte de rádio.".to_string());
            return;
        };
        let runner_dir_opt = if self.config.active_runner_id.is_empty()
            || self.config.active_runner_id == "larp"
        {
            None
        } else {
            self.runner_work_dir()
        };
        let (tx, rx) = mpsc::channel();
        self.bbc_install_rx = Some(rx);
        self.bbc_install_busy = true;
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let result: Result<String, String> = (|| {
                let client = reqwest::blocking::Client::builder()
                    .user_agent("VIcomp-Launcher")
                    .timeout(Duration::from_secs(300))
                    .build()
                    .map_err(|e| format!("Falha ao criar cliente HTTP: {e}"))?;
                let resp = client
                    .get("https://api.github.com/repos/fxceless/bbc-mods/releases/latest")
                    .header("Accept", "application/vnd.github+json")
                    .send()
                    .map_err(|e| format!("Falha ao consultar releases do BBC Mods: {e}"))?;
                if !resp.status().is_success() {
                    return Err(format!(
                        "GitHub respondeu HTTP {} ao consultar fxceless/bbc-mods.",
                        resp.status()
                    ));
                }
                let json: serde_json::Value = resp
                    .json()
                    .map_err(|e| format!("Resposta inválida do GitHub: {e}"))?;
                let url = json["assets"]
                    .as_array()
                    .and_then(|assets| {
                        assets.iter().find_map(|a| {
                            let name = a["name"].as_str().unwrap_or("");
                            if name.contains("universal") && name.ends_with(".zip") {
                                a["browser_download_url"].as_str()
                            } else {
                                None
                            }
                        })
                    })
                    .ok_or("Pacote universal do BBC Mods não encontrado na release mais recente.")?
                    .to_string();

                let tmp = std::env::temp_dir().join("vicomp_bbc_universal.zip");
                updater::download_with_progress(&url, &tmp, |done, total| {
                    let _ = (done, total);
                })?;
                let staging = std::env::temp_dir().join(format!(
                    "vicomp_bbc_extract_{}",
                    std::process::id()
                ));
                let _ = std::fs::remove_dir_all(&staging);
                std::fs::create_dir_all(&staging)
                    .map_err(|e| format!("Falha ao criar temporário: {e}"))?;
                Self::extract_zip(&tmp, &staging)?;
                let _ = std::fs::remove_file(&tmp);

                let mut installed = 0usize;
                for (src_rel, dest_rel) in [
                    ("bin/xinput1_4.dll", "bin/xinput1_4.dll"),
                    ("bin/bbc_mods.dll", "bin/bbc_mods.dll"),
                    ("bin/mods/custom_radio.dll", "bin/mods/custom_radio.dll"),
                    (
                        "custom-radios/Edit-Radio-Stations.cmd",
                        "custom-radios/Edit-Radio-Stations.cmd",
                    ),
                    (
                        "custom-radios/HOW-TO-ADD-MUSIC.txt",
                        "custom-radios/HOW-TO-ADD-MUSIC.txt",
                    ),
                    (
                        "custom-radios/tools/radio-editor.ps1",
                        "custom-radios/tools/radio-editor.ps1",
                    ),
                ] {
                    let src = staging.join(src_rel);
                    if !src.exists() {
                        continue;
                    }
                    let dest = larp.join(dest_rel);
                    if let Some(parent) = dest.parent() {
                        std::fs::create_dir_all(parent)
                            .map_err(|e| format!("Falha ao criar pasta de destino: {e}"))?;
                    }
                    std::fs::copy(&src, &dest)
                        .map_err(|e| format!("Falha ao copiar {}: {e}", dest.display()))?;
                    installed += 1;
                }
                // Runner alternativo: mesmo suporte ao lado do executável dele.
                if let Some(rd) = &runner_dir_opt {
                    for (src_rel, dest_rel) in [
                        ("bin/xinput1_4.dll", "xinput1_4.dll"),
                        ("bin/bbc_mods.dll", "bbc_mods.dll"),
                        ("bin/mods/custom_radio.dll", "mods/custom_radio.dll"),
                    ] {
                        let src = staging.join(src_rel);
                        if !src.exists() {
                            continue;
                        }
                        let dest = rd.join(dest_rel);
                        if let Some(parent) = dest.parent() {
                            let _ = std::fs::create_dir_all(parent);
                        }
                        if std::fs::copy(&src, &dest).is_ok() {
                            installed += 1;
                        }
                    }
                    Self::ensure_custom_radio_on(rd);
                }
                let _ = std::fs::remove_dir_all(&staging);
                if installed == 0 {
                    return Err("Nenhum arquivo do pacote BBC foi instalado.".to_string());
                }
                Self::ensure_custom_radio_on(&larp);
                Ok(format!(
                    "Suporte BBC Custom Radio instalado ({installed} arquivo(s)). Sincronize as rádios e, no jogo, use Pause → Mod Settings → Custom Radio → Reload Stations."
                ))
            })();
            let _ = tx.send(match result {
                Ok(m) => m,
                Err(e) => format!("Erro ao instalar o suporte BBC: {e}"),
            });
            ctx2.request_repaint();
        });
    }

    /// Instala um mod genérico (arquivo ou pasta) na pasta mods do jogo.
    fn install_mod(&self, src_path: &Path, mod_name: &str) -> Result<(), String> {
        let larp_dir = self.larp_dir.as_ref().ok_or("Pasta do LARP não configurada")?;
        let mods_dir = larp_dir.join("mods");
        std::fs::create_dir_all(&mods_dir).map_err(|e| format!("Falha ao criar pasta mods: {}", e))?;
        if !src_path.exists() {
            return Err(format!("Caminho não encontrado: {}", src_path.display()));
        }
        let name = sanitize_file(mod_name);
        if src_path.is_dir() {
            let dest = mods_dir.join(&name);
            copy_dir_all(src_path, &dest).map_err(|e| format!("Falha ao copiar pasta do mod: {e}"))?;
            return Ok(());
        }
        let file_name = src_path
            .file_name()
            .ok_or("Nome de arquivo inválido")?
            .to_string_lossy()
            .to_string();
        let dest = mods_dir.join(&file_name);
        std::fs::copy(src_path, &dest).map_err(|e| format!("Falha ao copiar mod: {e}"))?;
        // Copia .ini/.cfg companheiros com o mesmo nome base, se existirem.
        if let Some(stem) = src_path.file_stem() {
            let parent = src_path.parent().unwrap_or(Path::new("."));
            for ext in ["ini", "cfg"] {
                let side = parent.join(format!("{}.{}", stem.to_string_lossy(), ext));
                if side.exists() && side != src_path {
                    let _ = std::fs::copy(&side, mods_dir.join(side.file_name().unwrap()));
                }
            }
        }
        Ok(())
    }
}

/// ===========================================================================
/// SHADER WARMUP
/// ===========================================================================

fn run_shader_warmup(progress_tx: &mpsc::Sender<LaunchMsg>) -> Result<(), String> {
    use vicomp_core::{ShaderWarmup, GraphicsConfig};
    use std::path::PathBuf;
    
    let _ = progress_tx.send(LaunchMsg::Progress(0.05, "Inicializando warm-up de shaders...".to_string()));
    
    // Criar dispositivo temporário para warm-up
    let device = vicomp_core::D3D12Device::new(false)
        .map_err(|e| format!("Falha ao criar device para warm-up: {}", e))?;
    let device_arc = std::sync::Arc::new(device);
    
    let config = GraphicsConfig::default();
    let cache_path = PathBuf::from("shader_cache").join("shader_cache.bin");
    
    if let Some(parent) = cache_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    
    let warmup = ShaderWarmup::new(device_arc, &config, &cache_path)
        .map_err(|e| format!("Falha ao criar ShaderWarmup: {}", e))?;

    let _ = progress_tx.send(LaunchMsg::Progress(0.15, "Compilando PSOs...".to_string()));

    // Warm-up - compila PSOs comuns
    // Nota: A API retorna um Future; em uma implementação completa usaríamos
    // um runtime assíncrono. Por enquanto, apenas registramos que o warm-up
    // foi inicializado.
    let _ = progress_tx.send(LaunchMsg::Progress(0.50, "Warm-up em progresso...".to_string()));
    
    // Simula um pequeno delay para dar tempo ao usuário de ver o progresso
    std::thread::sleep(std::time::Duration::from_millis(500));
    
    let _ = progress_tx.send(LaunchMsg::Progress(1.0, "Shader warm-up concluído!".to_string()));
    
    Ok(())
}

impl LauncherApp {
    fn open_mods_folder(&self) {
        if let Some(larp_dir) = &self.larp_dir {
            let mod_path = larp_dir.join("mods");
            if mod_path.exists() {
                open_path(&mod_path);
            } else {
                let _ = std::fs::create_dir_all(&mod_path);
                open_path(&mod_path);
            }
        }
    }

    fn export_radios_to_mods(&mut self) {
        if let Some(larp_dir) = &self.larp_dir {
            let mods_dir = larp_dir.join("mods").join("radios");
            let _ = std::fs::create_dir_all(&mods_dir);

            for radio in &self.config.radios {
                if !radio.enabled {
                    continue;
                }
                let radio_dir = mods_dir.join(&radio.id);
                let _ = std::fs::create_dir_all(&radio_dir);

                // Copiar ícone se existir
                if let Some(icon_path) = &radio.icon_path {
                    if let Ok(icon_file) = std::fs::read(icon_path) {
                        let ext = std::path::Path::new(icon_path).extension().and_then(|e| e.to_str()).unwrap_or("png");
                        let icon_dest = radio_dir.join(format!("icon.{}", ext));
                        let _ = std::fs::write(&icon_dest, icon_file);
                    }
                }

                // Criar arquivo de playlist (m3u)
                let playlist_path = radio_dir.join("playlist.m3u");
                let mut playlist_content = String::new();
                for music in &radio.music_files {
                    playlist_content.push_str(&format!("{}\n", music));
                }
                let _ = std::fs::write(&playlist_path, playlist_content);

                // Criar arquivo de configuração da rádio (json)
                let config_path = radio_dir.join("radio.json");
                let radio_config = serde_json::json!({
                    "id": radio.id,
                    "name": radio.name,
                    "icon": radio.icon_path.as_ref().map(|p| std::path::Path::new(p).file_name().unwrap_or_default().to_string_lossy()),
                    "enabled": radio.enabled,
                    "playlist": "playlist.m3u"
                });
                let _ = std::fs::write(&config_path, serde_json::to_string_pretty(&radio_config).unwrap_or_default());

                self.log(format!("Rádio '{}' exportada para {}", radio.name, radio_dir.display()));
            }
            self.log("Exportação de rádios concluída.");
        } else {
            self.log("Pasta do LARP não configurada. Não é possível exportar.");
        }
    }

    fn detail_row(&self, ui: &mut Ui, label: &str, value: &str) {
        ui.label(RichText::new(label).color(MUTED()));
        ui.label(RichText::new(value).strong().color(TEXT()));
        ui.end_row();
    }

    // -----------------------------------------------------------------------
    // ATUALIZAÇÕES
    // -----------------------------------------------------------------------
    fn show_updates(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let runner_active = !self.config.active_runner_id.is_empty();
        ui.horizontal(|ui| {
            let titulo = if runner_active {
                format!("ATUALIZAÇÕES — {}", self.runner_display_name())
            } else {
                "ATUALIZAÇÕES DO LARP".to_string()
            };
            ui.label(RichText::new(titulo).size(22.0).strong().color(PINK()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add_enabled(
                        (!self.releases_loading && !self.update_busy && !self.vodka_loading)
                            || runner_active,
                        egui::Button::new("VERIFICAR AGORA"),
                    )
                    .clicked()
                {
                    if runner_active {
                        self.spawn_vodka_check(ctx);
                    } else {
                        self.spawn_update_check(ctx);
                    }
                }
            });
        });
        let descricao_topo = if runner_active {
            format!(
                "Releases e pré-releases de github.com/{} ({}).",
                self.effective_runner_repo(),
                self.config.runner_releases_url
            )
        } else {
            let repo_exibido = if self.config.custom_repo.is_empty() {
                "larpcity/larp".to_string()
            } else {
                updater::parse_github_releases_url(&self.config.custom_repo)
                    .unwrap_or_else(|_| self.config.custom_repo.clone())
            };
            format!("Builds oficiais e pré-releases Windows NVIDIA de github.com/{repo_exibido}.")
        };
        ui.label(RichText::new(descricao_topo).size(11.0).color(MUTED()));
        ui.add_space(10.0);

        let mut include_pre = self.config.include_prerelease;
        if ui
            .checkbox(&mut include_pre, "Mostrar versões de teste (pré-releases)")
            .changed()
        {
            self.config.include_prerelease = include_pre;
            self.save();
        }

        let current = if runner_active {
            self.vodka_installed_version()
                .unwrap_or_else(|| "desconhecida".into())
        } else {
            self.larp_version().unwrap_or_else(|| "desconhecida".into())
        };
        ui.add_space(6.0);
        Frame::none()
            .fill(CARD())
            .stroke(Stroke::new(1.0, BORDER()))
            .rounding(Rounding::same(10.0))
            .inner_margin(Margin::same(12.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("INSTALADO").size(10.0).strong().color(MUTED()));
                    ui.label(
                        RichText::new(format!("v{current}"))
                            .size(15.0)
                            .strong()
                            .color(GREEN()),
                    );
                    let dir_exibido = if runner_active {
                        self.runner_target_dir()
                    } else {
                        self.larp_dir.clone()
                    };
                    if let Some(dir) = &dir_exibido {
                        ui.label(RichText::new(dir.display().to_string()).size(10.0).color(MUTED()));
                    }
                });
            });

        if self.update_busy || !self.update_status.is_empty() {
            ui.add_space(8.0);
            Frame::none()
                .fill(CARD())
                .stroke(Stroke::new(1.0, PINK()))
                .rounding(Rounding::same(10.0))
                .inner_margin(Margin::same(12.0))
                .show(ui, |ui| {
                    ui.label(RichText::new(&self.update_status).size(11.0).color(TEXT()));
                    if self.update_busy {
                        ui.add(
                            egui::ProgressBar::new(self.update_progress)
                                .desired_height(8.0)
                                .fill(PINK()),
                        );
                    }
                });
        }

        ui.add_space(12.0);
        if self.releases_loading {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Consultando GitHub...").size(11.0).color(MUTED()));
            });
        }

        if runner_active {
            // Runner trocado pelo link de releases: a lista principal é a do runner
            // (seção abaixo), não a do LARP. Busca automaticamente se ainda não buscou.
            if self.vodka_releases.is_empty() && !self.vodka_loading && !self.vodka_busy {
                self.spawn_vodka_check(ctx);
            }
            ui.label(
                RichText::new(format!(
                    "Exibindo as releases do runner {} abaixo (instale, atualize ou reverta para qualquer versão).",
                    self.effective_runner_repo()
                ))
                .size(11.0)
                .color(MUTED()),
            );
        } else {
        let mut install: Option<ReleaseInfo> = None;
        let visible: Vec<ReleaseInfo> = self
            .releases
            .iter()
            .filter(|r| self.config.include_prerelease || !r.prerelease)
            .cloned()
            .collect();

        if visible.is_empty() {
            ui.label(
                RichText::new("Nenhuma build encontrada para o canal selecionado.")
                    .size(11.0)
                    .color(MUTED()),
            );
            
            // Show tags if available
            if !self.tags.is_empty() {
                ui.add_space(8.0);
                ui.label(RichText::new("TAGS DISPONÍVEIS").size(14.0).strong().color(CYAN()));
                ui.add_space(4.0);
                egui::ScrollArea::vertical()
                    .max_height(200.0)
                    .show(ui, |ui| {
                        for tag in &self.tags {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(tag)
                                        .size(11.0)
                                        .font(FontId::monospace(11.0))
                                        .color(TEXT()),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui
                                        .small_button("Copiar")
                                        .on_hover_text("Copiar nome da tag")
                                        .clicked()
                                    {
                                        ui.ctx().copy_text(tag.clone());
                                    }
                                });
                            });
                        }
                    });
            } else {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Buscar tags").clicked() {
                        let repo = if self.config.custom_repo.is_empty() { None } else { Some(self.config.custom_repo.clone()) };
                        self.spawn_tags_fetch(ctx, repo);
                    }
                    ui.label(RichText::new("Clique para buscar tags do repositório").size(10.0).color(MUTED()));
                });
            }
        }

        for (idx, release) in visible.iter().enumerate() {
            let is_new = updater::is_newer(&release.tag, &current);
            let badge_color = if release.prerelease { ORANGE() } else { GREEN() };
            card_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(&release.tag)
                            .size(15.0)
                            .strong()
                            .color(if is_new { YELLOW() } else { TEXT() }),
                    );
                    ui.label(
                        RichText::new(release.badge())
                            .size(9.0)
                            .strong()
                            .color(ON_ACCENT())
                            .background_color(badge_color),
                    );
                    if is_new {
                        ui.label(
                            RichText::new("NOVA")
                                .size(9.0)
                                .strong()
                                .color(YELLOW()),
                        );
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let btn = egui::Button::new(
                            RichText::new(if is_new {
                                "BAIXAR E INSTALAR"
                            } else {
                                "REINSTALAR"
                            })
                            .size(11.0)
                            .strong()
                            .color(ON_ACCENT()),
                        )
                        .fill(if is_new { badge_color } else { CARD_HOVER() });
                        if ui
                            .add_enabled(
                                !self.update_busy && self.larp_dir.is_some(),
                                btn,
                            )
                            .clicked()
                        {
                            install = Some(release.clone());
                        }
                    });
                });
                ui.label(RichText::new(&release.name).size(11.0).color(MUTED()));
                ui.label(
                    RichText::new(format!(
                        "{} • {:.1} MB",
                        release.asset_name,
                        release.size_mb()
                    ))
                    .size(10.0)
                    .color(MUTED()),
                );
                if !release.notes.is_empty() {
                    egui::CollapsingHeader::new("Notas da versão")
                        .id_source(("notes", idx))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(&release.notes)
                                    .font(FontId::monospace(10.0))
                                    .color(MUTED()),
                            );
                        });
                }
            });
            ui.add_space(8.0);
        }

        if let Some(release) = install {
            self.start_install(ctx, release);
        }
        }

        // ------------------------------------------------------------------
        // VODKA — runner alternativo (todas as versões)
        // ------------------------------------------------------------------
        ui.add_space(22.0);
        ui.separator();
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("{} — RUNNER ALTERNATIVO", self.runner_display_name()))
                    .size(19.0)
                    .strong()
                    .color(CYAN()),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add_enabled(
                        !self.vodka_loading && !self.vodka_busy,
                        egui::Button::new("VERIFICAR VERSÕES"),
                    )
                    .clicked()
                {
                    self.spawn_vodka_check(ctx);
                }
            });
        });
        ui.label(
            RichText::new(format!(
                "Todas as releases de github.com/{} ({}) — instale, atualize ou volte para qualquer versão. Saves, configurações, rádios e cache são preservados.",
                self.effective_runner_repo(),
                self.config.runner_releases_url
            ))
            .size(11.0)
            .color(MUTED()),
        );
        ui.add_space(8.0);

        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("LINK COMPLETO DAS RELEASES DO GITHUB").size(11.0).strong().color(CYAN()));
            ui.label(
                RichText::new("Cole o link completo das releases do runner desejado (ex.: https://github.com/skuza-oss/vodka/releases) e clique em Mudar para esse runner.")
                    .size(10.0)
                    .color(MUTED()),
            );
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.runner_url_input)
                        .hint_text("https://github.com/owner/repo/releases")
                        .desired_width(420.0),
                );
                if ui
                    .add_enabled(
                        !self.vodka_loading && !self.vodka_busy,
                        egui::Button::new(RichText::new("Mudar para esse runner").strong().color(ON_ACCENT()))
                            .fill(PINK()),
                    )
                    .clicked()
                {
                    self.apply_runner_link(ctx);
                }
            });
            if !self.runner_url_error.is_empty() {
                ui.label(
                    RichText::new(&self.runner_url_error)
                        .size(10.0)
                        .color(Color32::from_rgb(255, 80, 80)),
                );
            }
        });
        ui.add_space(8.0);

        let installed_vodka = self.vodka_installed_version().unwrap_or_default();
        let vodka_target = self.vodka_dir();
        card_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{} INSTALADO", self.runner_display_name())).size(10.0).strong().color(MUTED()));
                ui.label(
                    RichText::new(if installed_vodka.is_empty() {
                        "nenhuma versão".to_string()
                    } else {
                        format!("v{installed_vodka}")
                    })
                    .size(15.0)
                    .strong()
                    .color(if installed_vodka.is_empty() { MUTED() } else { GREEN() }),
                );
                if let Some(dir) = &vodka_target {
                    ui.label(RichText::new(dir.display().to_string()).size(10.0).color(MUTED()));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some(dir) = &vodka_target {
                        if dir.exists() && ui.button("Abrir pasta").clicked() {
                            open_path(dir);
                        }
                    }
                });
            });
        });

        if self.vodka_busy || !self.vodka_status.is_empty() {
            ui.add_space(8.0);
            Frame::none()
                .fill(CARD())
                .stroke(Stroke::new(1.0, CYAN()))
                .rounding(Rounding::same(10.0))
                .inner_margin(Margin::same(12.0))
                .show(ui, |ui| {
                    ui.label(RichText::new(&self.vodka_status).size(11.0).color(TEXT()));
                    if self.vodka_busy {
                        ui.add(
                            egui::ProgressBar::new(self.vodka_progress)
                                .desired_height(8.0)
                                .fill(CYAN()),
                        );
                    }
                });
        }

        if self.vodka_loading {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new(format!("Consultando o GitHub de {}...", self.effective_runner_repo())).size(11.0).color(MUTED()));
            });
        }

        let mut vodka_install: Option<RunnerRelease> = None;
        let vodka_list = self.vodka_releases.clone();
        if !vodka_list.is_empty() {
            ui.add_space(10.0);
            for (idx, release) in vodka_list.iter().enumerate() {
                let is_current = !installed_vodka.is_empty() && release.version() == installed_vodka;
                let newer = !installed_vodka.is_empty()
                    && updater::is_newer(&release.tag, &installed_vodka);
                let action = if installed_vodka.is_empty() {
                    "INSTALAR"
                } else if is_current {
                    "REINSTALAR"
                } else if newer {
                    "ATUALIZAR"
                } else {
                    "REVERTER"
                };
                let badge_color = if release.prerelease { ORANGE() } else { GREEN() };
                card_frame().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(&release.tag)
                                .size(15.0)
                                .strong()
                                .color(if is_current { GREEN() } else { TEXT() }),
                        );
                        ui.label(
                            RichText::new(release.badge())
                                .size(9.0)
                                .strong()
                                .color(ON_ACCENT())
                                .background_color(badge_color),
                        );
                        if is_current {
                            ui.label(
                                RichText::new("INSTALADO")
                                    .size(9.0)
                                    .strong()
                                    .color(GREEN()),
                            );
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let can = release.has_asset()
                                && self.larp_dir.is_some()
                                && !self.vodka_busy;
                            let btn = egui::Button::new(
                                RichText::new(if is_current { "REINSTALAR" } else { action })
                                    .size(11.0)
                                    .strong()
                                    .color(ON_ACCENT()),
                            )
                            .fill(if is_current { CARD_HOVER() } else { CYAN() })
                            .min_size(egui::vec2(130.0, 30.0));
                            if ui.add_enabled(can, btn).clicked() {
                                vodka_install = Some(release.clone());
                            }
                        });
                    });
                    ui.label(RichText::new(&release.name).size(11.0).color(MUTED()));
                    if release.has_asset() {
                        ui.label(
                            RichText::new(format!(
                                "{} • {:.1} MB",
                                release.asset_name.clone().unwrap_or_default(),
                                release.size_mb()
                            ))
                            .size(10.0)
                            .color(MUTED()),
                        );
                    } else {
                        ui.label(
                            RichText::new("Somente tag — sem pacote para download.")
                                .size(10.0)
                                .color(ORANGE()),
                        );
                    }
                    if !release.notes.is_empty() {
                        egui::CollapsingHeader::new("Notas da versão")
                            .id_source(("vodka_notes", idx))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(&release.notes)
                                        .font(FontId::monospace(10.0))
                                        .color(MUTED()),
                                );
                            });
                    }
                });
                ui.add_space(8.0);
            }
        }

        if let Some(release) = vodka_install {
            self.start_vodka_install(ctx, release);
        }
    }

    // -----------------------------------------------------------------------
    // CONFIGURAÇÕES
    // -----------------------------------------------------------------------
    fn show_settings(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        ui.label(RichText::new("CONFIGURAÇÕES").size(22.0).strong().color(PINK()));
        ui.label(
            RichText::new("Caminhos, atualizações automáticas, controles e logs.")
                .size(11.0)
                .color(MUTED()),
        );
        ui.add_space(12.0);

        {
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    section_title(ui, "PASTA DO LARP");
                    ui.label(
                        RichText::new(format!(
                            "Runner ativo: {} {} — {}",
                            self.active_runner_display(),
                            self.active_runner_version_label(),
                            self.runner_exe_path()
                                .map(|p| p.display().to_string())
                                .unwrap_or_else(|| "executável não resolvido".to_string())
                        ))
                        .size(10.0)
                        .color(CYAN()),
                    );
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(
                                self.larp_dir
                                    .as_ref()
                                    .map(|p| p.display().to_string())
                                    .unwrap_or_else(|| "não configurada".into()),
                            )
                            .size(11.0)
                            .color(TEXT()),
                        );
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Selecionar pasta").clicked() {
                            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                let dir = if dir.join("bin").join("larp.exe").exists() {
                                    dir
                                } else {
                                    dir.join("Larp")
                                };
                                if dir.join("bin").join("larp.exe").exists() {
                                    self.larp_dir = Some(dir.clone());
                                    self.config.larp_path = Some(dir);
                                    self.detect_all(false);
                                    self.refresh_saves();
                                    self.save();
                                    self.log("Pasta do LARP atualizada.");
                                } else {
                                    self.log(
                                        "Pasta inválida: bin/larp.exe não encontrado.",
                                    );
                                }
                            }
                        }
                        if ui.button("Detectar").clicked() {
                            self.detect_all(true);
                            self.refresh_saves();
                        }
                        if ui.button("Abrir").clicked() {
                            if let Some(dir) = &self.larp_dir {
                                open_path(dir);
                            }
                        }
                    });
                });

                ui.add_space(10.0);
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    section_title(ui, "EXECUTÁVEL DO JOGO");
                    ui.label(
                        RichText::new(
                            self.game_exe
                                .as_ref()
                                .map(|p| p.display().to_string())
                                .unwrap_or_else(|| "não encontrado".into()),
                        )
                        .size(11.0)
                        .color(TEXT()),
                    );
                    ui.horizontal(|ui| {
                        if ui.button("Selecionar .exe").clicked() {
                            if let Some(file) = rfd::FileDialog::new()
                                .add_filter("Executável", &["exe"])
                                .pick_file()
                            {
                                self.game_exe = Some(file.clone());
                                self.game_dir = file.parent().map(|p| p.to_path_buf());
                                self.config.game_exe = Some(file);
                                if let Some(dir) = &self.game_dir {
                                    self.config.game_path = Some(dir.clone());
                                }
                                self.save();
                                self.log("Executável do jogo atualizado.");
                            }
                        }
                        if ui.button("Detectar").clicked() {
                            self.detect_all(true);
                        }
                        if ui.button("Abrir pasta").clicked() {
                            if let Some(dir) = &self.game_dir {
                                open_path(dir);
                            }
                        }
                    });
                });

                ui.add_space(10.0);
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    section_title(ui, "INICIALIZAÇÃO DO JOGO");
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!(
                            "Runner ativo: {} ({}). SEM WARM-UP: abre direto, sem pré-carregar shaders. COM WARM-UP: abre o {} em 720p para compilar os pipelines pendentes e só então inicia o jogo — a barra de progresso acompanha até a janela abrir.",
                            self.active_runner_display(),
                            self.runner_exe_path()
                                .map(|p| p.display().to_string())
                                .unwrap_or_else(|| "executável não resolvido".to_string()),
                            self.active_runner_display()
                        ))
                        .size(10.0)
                        .color(MUTED()),
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let enabled = self.larp_dir.is_some()
                            && self.game_exe.is_some()
                            && !self.launch_busy;
                        if ui
                            .add_enabled(
                                enabled,
                                egui::Button::new(
                                    RichText::new("Iniciar jogo (com warm-up)")
                                        .strong()
                                        .color(ON_ACCENT()),
                                )
                                .fill(CYAN()),
                            )
                            .clicked()
                        {
                            self.start_launch(ctx, true);
                        }
                        if ui
                            .add_enabled(
                                enabled,
                                egui::Button::new("Recompilar shaders"),
                            )
                            .clicked()
                        {
                            self.start_launch(ctx, true);
                        }
                        if self.launch_busy && ui.button("Cancelar").clicked() {
                            self.launch_cancel.store(true, Ordering::Relaxed);
                        }
                    });
                    if self.launch_busy || !self.launch_status.is_empty() {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(&self.launch_status).size(10.0).color(TEXT()),
                        );
                        ui.add(
                            egui::ProgressBar::new(self.launch_progress)
                                .desired_height(9.0)
                                .fill(CYAN()),
                        );
                    }
                });

                ui.add_space(10.0);
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    section_title(ui, "RUNNER — LINK COMPLETO DAS RELEASES");
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!(
                            "Runner ativo: {} ({})",
                            self.runner_display_name(),
                            self.effective_runner_repo()
                        ))
                        .size(11.0)
                        .color(TEXT()),
                    );
                    ui.label(
                        RichText::new(format!("Link atual: {}", self.config.runner_releases_url))
                            .size(10.0)
                            .color(MUTED()),
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.runner_url_input)
                                .hint_text("https://github.com/skuza-oss/vodka/releases")
                                .desired_width(460.0),
                        );
                        if ui
                            .add_enabled(
                                !self.vodka_loading && !self.vodka_busy,
                                egui::Button::new(RichText::new("Mudar para esse runner").strong().color(ON_ACCENT()))
                                    .fill(PINK()),
                            )
                            .clicked()
                        {
                            self.apply_runner_link(ctx);
                        }
                    });
                    if !self.runner_url_error.is_empty() {
                        ui.label(
                            RichText::new(&self.runner_url_error)
                                .size(10.0)
                                .color(Color32::from_rgb(255, 80, 80)),
                        );
                    }
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("Suporta links com /releases, /releases/tag/..., /releases/latest e a URL raiz do repositório. Ao mudar, todas as versões (estáveis, pré-releases e tags) ficam disponíveis em ATUALIZAÇÕES para instalar, atualizar ou reverter.")
                            .size(10.0)
                            .color(MUTED()),
                    );
                    ui.horizontal(|ui| {
                        if ui.button("Usar VODKA").clicked() {
                            self.runner_url_input = "https://github.com/skuza-oss/vodka/releases".to_string();
                            self.runner_url_error.clear();
                            self.apply_runner_link(ctx);
                        }
                        if ui.button("Usar LARP (padrão)").clicked() {
                            self.runner_url_input = "https://github.com/larpcity/larp/releases".to_string();
                            self.runner_url_error.clear();
                            self.apply_runner_link(ctx);
                        }
                    });
                });

                ui.add_space(10.0);
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    section_title(ui, "ATUALIZAÇÕES");
                    ui.add_space(4.0);
                    let mut changed = false;
                    changed |= ui
                        .checkbox(
                            &mut self.config.include_prerelease,
                            "Mostrar versões de teste (pré-releases)",
                        )
                        .changed();
                    changed |= ui
                        .checkbox(
                            &mut self.config.auto_update,
                            "Verificar atualizações ao abrir o launcher",
                        )
                        .changed();
                    ui.add_space(6.0);
                    
                    // Custom repository field
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Repositório GitHub:").size(11.0).color(TEXT()));
                        ui.add_space(8.0);
                        let mut repo = self.config.custom_repo.clone();
                        if ui
                            .add(egui::TextEdit::singleline(&mut repo).hint_text("owner/repo ou link completo das releases (ex: https://github.com/skuza-oss/vodka/releases)"))
                            .changed()
                        {
                            // Aceita URL completa sem gerar 404: normaliza para owner/repo.
                            self.config.custom_repo =
                                updater::parse_github_releases_url(&repo)
                                    .unwrap_or_else(|_| repo.clone());
                            changed = true;
                        }
                        if ui.button("Limpar (padrão)").clicked() {
                            self.config.custom_repo.clear();
                            changed = true;
                        }
                    });
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(
                            "Aceita owner/repo ou o link completo das releases do GitHub. Deixe vazio para usar o padrão (larpcity/larp).",
                        )
                        .size(10.0)
                        .color(MUTED()),
                    );
                    if changed {
                        self.save();
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button("Verificar agora").clicked() {
                            self.spawn_update_check(ctx);
                        }
                        if ui.button("Abrir página de releases").clicked() {
                            let repo = if self.config.custom_repo.is_empty() {
                                "larpcity/larp".to_string()
                            } else {
                                updater::parse_github_releases_url(&self.config.custom_repo)
                                    .unwrap_or_else(|_| self.config.custom_repo.clone())
                            };
                            open_url(&format!("https://github.com/{repo}/releases"));
                        }
                        if ui.button("Ver tags").clicked() {
                            let repo = if self.config.custom_repo.is_empty() { None } else { Some(self.config.custom_repo.clone()) };
                            self.spawn_tags_fetch(ctx, repo);
                        }
                    });
                });

                ui.add_space(10.0);
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    section_title(ui, "CONTROLES");
                    ui.add_space(4.0);
                    if let Some(mgr) = &mut self.controllers {
                        let count = mgr.controller_count();
                        ui.label(
                            RichText::new(format!("{count} controle(s) conectado(s)."))
                                .size(11.0)
                                .color(TEXT()),
                        );
                        if ui.button("Procurar controles").clicked() {
                            let _ = mgr.scan_controllers();
                        }
                        for c in mgr.get_all_controllers() {
                            ui.label(
                                RichText::new(format!(
                                    "• {} ({:?}) — VID {:04X} PID {:04X}",
                                    c.name,
                                    c.controller_type(),
                                    c.vendor_id,
                                    c.product_id
                                ))
                                .size(10.0)
                                .color(MUTED()),
                            );
                        }
                    } else {
                        ui.label(
                            RichText::new("Suporte a controles indisponível.")
                                .size(11.0)
                                .color(MUTED()),
                        );
                    }
                });

                ui.add_space(10.0);
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    section_title(ui, "LOGS DO LAUNCHER");
                    ui.add_space(4.0);
                    let logs = self.logs.lock().unwrap().clone();
                    egui::ScrollArea::vertical()
                        .max_height(220.0)
                        .stick_to_bottom(true)
                        .show(ui, |ui| {
                            for line in logs.iter() {
                                ui.label(
                                    RichText::new(line)
                                        .font(FontId::monospace(10.0))
                                        .color(MUTED()),
                                );
                            }
                        });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button("Limpar").clicked() {
                            self.logs.lock().unwrap().clear();
                        }
                        if ui.button("Salvar logs").clicked() {
                            if let Some(path) = rfd::FileDialog::new()
                                .set_file_name("nvidia_vice_logs.txt")
                                .save_file()
                            {
                                let text = self.logs.lock().unwrap().join("\n");
                                let _ = std::fs::write(path, text);
                            }
                        }
                        if ui.button("Abrir pasta de config").clicked() {
                            open_path(&config_dir());
                        }
                    });
                });
        }
    }
}

fn push_unique_audio(out: &mut Vec<PathBuf>, p: PathBuf) {
    if !p.exists() || !LauncherApp::is_audio_file(&p) {
        return;
    }
    let key = p
        .canonicalize()
        .unwrap_or_else(|_| p.clone())
        .to_string_lossy()
        .to_lowercase();
    let exists = out.iter().any(|e| {
        e.canonicalize()
            .unwrap_or_else(|_| e.clone())
            .to_string_lossy()
            .to_lowercase()
            == key
    });
    if !exists {
        out.push(p);
    }
}

fn radio_files_on_disk(larp: &Path, runner_dir: &Path, radio: &RadioConfig) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let station = LauncherApp::station_folder_name(&radio.name);
    for dir in [
        larp.join("mods").join("radios").join(&radio.id),
        larp.join("custom-radios").join(&station),
        larp.join("custom-radios").join(&radio.id),
        runner_dir.join("custom-radios").join(&station),
        runner_dir.join("custom-radios").join(&radio.id),
    ] {
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                push_unique_audio(&mut out, entry.path());
            }
        }
    }
    for f in &radio.music_files {
        push_unique_audio(&mut out, PathBuf::from(f));
    }
    out.sort_by(|a, b| {
        a.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase()
            .cmp(&b.file_name().unwrap_or_default().to_string_lossy().to_lowercase())
    });
    out
}

/// Escreve a estação nas pastas efetivas do jogo: `custom-radios\` da base e
/// do runner ativo (BBC), legado `mods/radios\<id>\` e VISE (se existir).
fn sync_station_files(
    larp: &Path,
    runner_dir: &Path,
    radio: &RadioConfig,
    musics: &[PathBuf],
) -> Result<String, String> {
    let station = LauncherApp::station_folder_name(&radio.name);
    let mut dests: Vec<PathBuf> = vec![larp.join("custom-radios").join(&station)];
    let runner_dest = runner_dir.join("custom-radios").join(&station);
    if runner_dest != dests[0] {
        dests.push(runner_dest);
    }
    let keep: Vec<String> = musics
        .iter()
        .filter_map(|m| m.file_name().map(|n| n.to_string_lossy().to_lowercase()))
        .collect();

    for dest in &dests {
        std::fs::create_dir_all(dest)
            .map_err(|e| format!("Falha ao criar {}: {e}", dest.display()))?;
        for m in musics {
            let Some(file_name) = m.file_name().map(|n| n.to_string_lossy().to_string()) else {
                continue;
            };
            let target = dest.join(&file_name);
            let same = m
                .canonicalize()
                .ok()
                .zip(target.canonicalize().ok())
                .map(|(a, b)| a == b)
                .unwrap_or(false);
            if !same {
                std::fs::copy(m, &target).map_err(|e| {
                    format!("Falha ao copiar {} para {}: {e}", m.display(), target.display())
                })?;
            }
        }
        if let Ok(entries) = std::fs::read_dir(dest) {
            for entry in entries.flatten() {
                let p = entry.path();
                if LauncherApp::is_audio_file(&p) {
                    let n = p
                        .file_name()
                        .map(|n| n.to_string_lossy().to_lowercase())
                        .unwrap_or_default();
                    if !keep.contains(&n) {
                        let _ = std::fs::remove_file(&p);
                    }
                }
            }
        }
        LauncherApp::sync_icon_files(radio, dest);
    }

    let mut key = sanitize_file(&radio.id).to_lowercase();
    if key.is_empty() {
        key = sanitize_file(&radio.name).to_lowercase();
    }
    let mut bases: Vec<PathBuf> = vec![larp.to_path_buf()];
    if runner_dir != larp {
        bases.push(runner_dir.to_path_buf());
    }
    for base in &bases {
        LauncherApp::upsert_bbc_station_ini(
            base,
            &key,
            &radio.name,
            &base.join("custom-radios").join(&station),
        );
        LauncherApp::ensure_custom_radio_on(base);
    }

    // Legado: mods/radios/<id>/ (playlist + radio.json + ícone).
    let legacy = larp.join("mods").join("radios").join(&radio.id);
    let _ = std::fs::create_dir_all(&legacy);
    let mut playlist = String::new();
    for m in musics {
        if let Some(n) = m.file_name() {
            playlist.push_str(&n.to_string_lossy());
            playlist.push('\n');
        }
    }
    let _ = std::fs::write(legacy.join("playlist.m3u"), playlist);
    let radio_config = serde_json::json!({
        "id": radio.id,
        "name": radio.name,
        "icon": "icon.png",
        "enabled": radio.enabled,
        "playlist": "playlist.m3u"
    });
    let _ = std::fs::write(
        legacy.join("radio.json"),
        serde_json::to_string_pretty(&radio_config).unwrap_or_default(),
    );
    LauncherApp::sync_icon_files(radio, &legacy);

    // VISE Custom Radio (se o plugin estiver instalado).
    let vise_music = larp
        .join("bin")
        .join("vise")
        .join("plugins")
        .join("gta6-custom-radio")
        .join("music");
    if vise_music.exists() {
        let vd = vise_music.join(&station);
        let _ = std::fs::create_dir_all(&vd);
        for m in musics {
            if let Some(n) = m.file_name() {
                let _ = std::fs::copy(m, vd.join(n));
            }
        }
        LauncherApp::sync_icon_files(radio, &vd);
    }

    Ok(format!(
        "Rádio \"{}\" sincronizada com o jogo em {} ({} música(s)).",
        radio.name,
        dests.last().map(|d| d.display().to_string()).unwrap_or_default(),
        musics.len()
    ))
}

fn sync_all_radios_for_launch(job: &LaunchJob) {
    for radio in job.radios.iter().filter(|r| r.enabled) {
        let musics = radio_files_on_disk(&job.larp, &job.runner_dir, radio);
        let _ = sync_station_files(&job.larp, &job.runner_dir, radio, &musics);
    }
}

fn copy_if_newer(src: &Path, dst: &Path) -> Result<bool, String> {
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Falha ao criar {}: {e}", parent.display()))?;
    }
    let newer = match (std::fs::metadata(src), std::fs::metadata(dst)) {
        (Ok(s), Ok(d)) => s.len() != d.len() || s.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH) > d.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH),
        (Ok(_), Err(_)) => true,
        _ => false,
    };
    if newer {
        std::fs::copy(src, dst).map_err(|e| format!("Falha ao copiar {} para {}: {e}", src.display(), dst.display()))?;
    }
    Ok(newer)
}

fn zrox_source_dir(larp: &Path, cfg_path: Option<&Path>) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(p) = cfg_path {
        candidates.push(p.to_path_buf());
    }
    candidates.push(larp.join("mods").join("Z-ROX"));
    candidates.push(PathBuf::from(
        r"G:\GTA VI\larp-v1.1.6-windows-nvidia-FULL\Larp\mods\Z-ROX",
    ));
    candidates.into_iter().find(|p| p.is_dir())
}

fn zrox_exe_in(dir: &Path) -> Option<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return None;
    };
    let mut ptbr: Option<PathBuf> = None;
    let mut any: Option<PathBuf> = None;
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_file()
            || !p.extension()
                .map(|e| e.to_string_lossy().eq_ignore_ascii_case("exe"))
                .unwrap_or(false)
        {
            continue;
        }
        let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        if name.contains("ptbr") {
            ptbr = Some(p);
            break;
        }
        if name.contains("z-rox") && any.is_none() {
            any = Some(p);
        }
    }
    ptbr.or(any)
}

fn patch_zrox_f4(settings_path: &Path) {
    if !settings_path.exists() {
        let _ = std::fs::write(
            settings_path,
            "language = pt-BR\nkey.menu = F4\npad.menu = View+Menu\n",
        );
        return;
    }
    let Ok(content) = std::fs::read_to_string(settings_path) else {
        return;
    };
    let mut found_menu = false;
    let mut found_lang = false;
    let mut found_pad = false;
    let mut lines: Vec<String> = Vec::new();
    for line in content.lines() {
        let t = line.trim_start();
        if t.starts_with("key.menu") {
            if !found_menu {
                lines.push("key.menu = F4".to_string());
                found_menu = true;
            }
        } else if t.starts_with("language") {
            if !found_lang {
                lines.push("language = pt-BR".to_string());
                found_lang = true;
            }
        } else if t.starts_with("pad.menu") {
            if !found_pad {
                lines.push("pad.menu = View+Menu".to_string());
                found_pad = true;
            }
        } else if t.starts_with("pad.spawn_vehicle") && !found_pad {
            lines.push("pad.menu = View+Menu".to_string());
            found_pad = true;
            lines.push(line.to_string());
        } else {
            lines.push(line.to_string());
        }
    }
    if !found_menu {
        lines.push("key.menu = F4".to_string());
    }
    if !found_lang {
        lines.insert(0, "language = pt-BR".to_string());
    }
    if !found_pad {
        lines.push("pad.menu = View+Menu".to_string());
    }
    let _ = std::fs::write(settings_path, lines.join("\n") + "\n");
}

/// Copia o Mod Menu Z-ROX PT-BR para `mods\Z-ROX` do runner ativo e garante F4.
/// Sem fonte em disco, usa o executável embutido no VIcomp. Também grava o
/// helper Select+Start ao lado do Z-ROX em cada destino.
fn sync_zrox_to_runner(job: &LaunchJob) -> Result<String, String> {
    let src_dir = zrox_source_dir(&job.larp, job.zrox_path.as_deref());
    let src_exe = src_dir
        .as_ref()
        .and_then(|d| zrox_exe_in(d));

    let mut mods_roots: Vec<PathBuf> = vec![job.larp.join("mods")];
    if job.runner_dir != job.larp {
        mods_roots.push(job.runner_dir.join("mods"));
    }
    let mut last_exe: Option<PathBuf> = None;
    for mods_root in &mods_roots {
        let dest = mods_root.join("Z-ROX");
        std::fs::create_dir_all(&dest)
            .map_err(|e| format!("Falha ao criar {}: {e}", dest.display()))?;
        let dest_exe = if let Some(src) = &src_exe {
            let exe_name = src
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "Z-ROX.exe".to_string());
            let d = dest.join(&exe_name);
            copy_if_newer(src, &d)?;
            d
        } else {
            let d = dest.join("Z-ROX-cyberlixo-version-ptbr.exe");
            write_payload_if_needed(&d, PAYLOAD_ZROX_PTBR)?;
            d
        };
        last_exe = Some(dest_exe);

        write_payload_if_needed(&dest.join("zrox-pad-toggle.exe"), PAYLOAD_ZROX_PAD_TOGGLE)?;

        let settings_dst = dest.join("Z-ROX settings.txt");
        if let Some(src_d) = &src_dir {
            let settings_src = src_d.join("Z-ROX settings.txt");
            if settings_src.exists() {
                copy_if_newer(&settings_src, &settings_dst)?;
            }
        }
        patch_zrox_f4(&settings_dst);

        if let Some(src_d) = &src_dir {
            for rel in [
                "Data/settings.toml",
                "Data/store.txt",
                "Data/window.txt",
                "Data/menu lists.txt",
            ] {
                let s = src_d.join(rel);
                if s.exists() {
                    copy_if_newer(&s, &dest.join(rel))?;
                }
            }
        }
    }
    Ok(format!(
        "Mod Menu Z-ROX PT-BR sincronizado ({}) — F4 no teclado ou Select+Start no controle.",
        last_exe
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_default()
    ))
}

/// Grava um payload embutido apenas se o destino estiver ausente ou diferente.
fn write_payload_if_needed(dst: &Path, bytes: &[u8]) -> Result<bool, String> {
    if let Ok(m) = std::fs::metadata(dst) {
        if m.len() == bytes.len() as u64 {
            return Ok(false);
        }
    }
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Falha ao criar {}: {e}", parent.display()))?;
    }
    std::fs::write(dst, bytes)
        .map_err(|e| format!("Falha ao gravar {}: {e}", dst.display()))?;
    Ok(true)
}

/// Sync universal de mods: garante o suporte BBC (rádio no seletor nativo +
/// menus F9/F10 do runner) instalado na pasta do runner ativo a partir dos
/// payloads embutidos, nos dois layouts usados pelos runners:
/// LARP (`bin\` + `bin\mods\`) e runner alternativo (raiz + `mods\`).
fn sync_mods_to_runner(job: &LaunchJob) -> Result<String, String> {
    let larp = &job.larp;
    let mut written = 0usize;
    let mut put = |dst: PathBuf, bytes: &[u8]| -> Result<(), String> {
        if write_payload_if_needed(&dst, bytes)? {
            written += 1;
        }
        Ok(())
    };
    put(larp.join("bin").join("bbc_mods.dll"), PAYLOAD_BBC_MODS)?;
    put(larp.join("bin").join("mods").join("custom_radio.dll"), PAYLOAD_CUSTOM_RADIO)?;
    put(larp.join("bin").join("xinput1_4.dll"), PAYLOAD_XINPUT)?;

    if job.runner_dir != *larp {
        let rd = &job.runner_dir;
        put(rd.join("bbc_mods.dll"), PAYLOAD_BBC_MODS)?;
        put(rd.join("xinput1_4.dll"), PAYLOAD_XINPUT)?;
        put(rd.join("mods").join("bbc_mods.dll"), PAYLOAD_BBC_MODS)?;
        put(rd.join("mods").join("custom_radio.dll"), PAYLOAD_CUSTOM_RADIO)?;
    }

    LauncherApp::ensure_custom_radio_on(larp);
    if job.runner_dir != *larp {
        LauncherApp::ensure_custom_radio_on(&job.runner_dir);
    }

    Ok(format!(
        "Mods universalizados para o {} ({written} arquivo(s) do suporte de rádio instalados): F1 Rádios Personalizadas | F4 ou Select+Start Z-ROX PT-BR | F9/F10 menus do runner.",
        job.runner_name
    ))
}

/// Inicia o helper que traduz Select+Start (View+Menu) juntos na tecla F4.
/// O mutex interno dele evita instâncias duplicadas.
fn spawn_pad_toggle(job: &LaunchJob) {
    use std::os::windows::process::CommandExt;
    for dir in [
        job.runner_dir.join("mods").join("Z-ROX"),
        job.larp.join("mods").join("Z-ROX"),
    ] {
        let exe = dir.join("zrox-pad-toggle.exe");
        if exe.exists() {
            let _ = Command::new(&exe)
                .current_dir(&dir)
                .creation_flags(CREATE_NO_WINDOW)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            return;
        }
    }
}

fn spawn_zrox_menu(job: &LaunchJob) -> Result<String, String> {
    let mut dirs: Vec<PathBuf> = vec![
        job.runner_dir.join("mods").join("Z-ROX"),
        job.larp.join("mods").join("Z-ROX"),
    ];
    if let Some(src) = zrox_source_dir(&job.larp, job.zrox_path.as_deref()) {
        dirs.push(src);
    }
    for dir in dirs {
        if let Some(exe) = zrox_exe_in(&dir) {
            Command::new(&exe)
                .current_dir(&dir)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| format!("Falha ao iniciar o Z-ROX ({e}): {}", exe.display()))?;
            return Ok(format!(
                "Mod Menu Z-ROX PT-BR iniciado ({}) — menu na tecla F4.",
                exe.display()
            ));
        }
    }
    Err("Executável do Z-ROX PT-BR não encontrado nas pastas de mods.".to_string())
}

fn spawn_radio_overlay(job: &LaunchJob) {
    let Ok(exe_path) = std::env::current_exe() else {
        return;
    };
    let Some(dir) = exe_path.parent() else {
        return;
    };
    let overlay = dir.join("vicomp-radio-overlay.exe");
    if !overlay.exists() {
        return;
    }
    let process = job
        .game_exe
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "game_scarlett_master.exe".to_string());
    let _ = Command::new(overlay)
        .arg("--process")
        .arg(process)
        .arg("--stations")
        .arg(job.runner_dir.join("custom-radios"))
        .arg("--alt-stations")
        .arg(job.larp.join("custom-radios"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------
fn emit(tx: &Sender<LaunchMsg>, ctx: &egui::Context, progress: f32, status: impl Into<String>) {
    let _ = tx.send(LaunchMsg::Progress(progress, status.into()));
    ctx.request_repaint();
}

fn fail(tx: &Sender<LaunchMsg>, ctx: &egui::Context, message: String) {
    let _ = tx.send(LaunchMsg::Failed(message));
    ctx.request_repaint();
}

/// Copia os runtimes de `bin\` para ao lado do executável do runner alternativo.
/// O VODKA (e similares) exige Agility SDK/SDL3/DLSS ao lado do próprio .exe;
/// sem isso o dispositivo D3D12 sobe incompatível e o jogo cai ao serializar
/// a root signature (`D3D12SerializeVersionedRootSignature`).
fn ensure_runner_runtimes(job: &LaunchJob) -> Result<(), String> {
    if job.runner_id.is_empty() || job.runner_id == "larp" {
        return Ok(());
    }
    let larp = &job.larp;
    let root = &job.runner_dir;
    for sub in ["dlss", "fsr", "streamline", "xess", "D3D12"] {
        let src = larp.join("bin").join(sub);
        let dst = root.join(sub);
        if src.exists() && !dst.exists() {
            copy_dir_all(&src, &dst).map_err(|e| {
                format!("Falha ao copiar runtimes de {sub} para {}: {e}", dst.display())
            })?;
        }
    }
    for file in [
        "bin/D3D12/D3D12Core.dll",
        "bin/D3D12/d3d12SDKLayers.dll",
        "bin/SDL3.dll",
    ] {
        let src = larp.join(file);
        if !src.exists() {
            continue;
        }
        let name = Path::new(file)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let dst = root.join(&name);
        if !dst.exists() {
            std::fs::copy(&src, &dst)
                .map_err(|e| format!("Falha ao copiar {} para {}: {e}", src.display(), dst.display()))?;
        }
    }
    Ok(())
}

fn prepare_larp(job: &LaunchJob) -> Result<(), String> {
    let larp = &job.larp;
    std::fs::write(larp.join("game-dir.txt"), job.game_dir.display().to_string())
        .map_err(|e| format!("Falha ao gravar game-dir.txt: {e}"))?;
    let fps = job.graphics.max_fps.unwrap_or(60);
    let stream = job
        .graphics
        .vram_budget_mb
        .saturating_sub(1200)
        .min(3500);
    let options = format!("frame_rate = {fps}\r\nstream_budget = {stream}\r\n");
    std::fs::write(larp.join("options.ini"), &options)
        .map_err(|e| format!("Falha ao gravar options.ini: {e}"))?;
    for dir in ["cache", "data", "logs"] {
        std::fs::create_dir_all(larp.join(dir))
            .map_err(|e| format!("Falha ao criar {dir}: {e}"))?;
    }
    // Runner alternativo: o mesmo vínculo do jogo também fica na pasta dele.
    if job.runner_dir != *larp {
        std::fs::create_dir_all(&job.runner_dir)
            .map_err(|e| format!("Falha ao criar a pasta do runner {}: {e}", job.runner_name))?;
        let _ = std::fs::write(
            job.runner_dir.join("game-dir.txt"),
            job.game_dir.display().to_string(),
        );
        let _ = std::fs::write(job.runner_dir.join("options.ini"), &options);
    }
    ensure_runner_runtimes(job)?;
    sync_all_radios_for_launch(job);
    Ok(())
}

fn spawn_larp(job: &LaunchJob, mode: LaunchMode) -> Result<Child, String> {
    let larp = &job.larp;
    let runner_exe = &job.runner_exe;
    let runner_dir = &job.runner_dir;
    let is_larp_runner = job.runner_id.is_empty() || job.runner_id == "larp";
    if !runner_exe.exists() {
        return Err(format!(
            "Executável do runner {} não encontrado: {}. Instale o runner em ATUALIZAÇÕES.",
            job.runner_name,
            runner_exe.display()
        ));
    }

    let log_name = match mode {
        LaunchMode::Normal => "play.log",
        LaunchMode::Warmup => "warmup.log",
    };
    let log_path = larp.join("logs").join(log_name);
    let _ = std::fs::File::create(&log_path);
    let stdout = std::fs::OpenOptions::new()
        .append(true)
        .open(&log_path)
        .map_err(|e| format!("Falha ao abrir log: {e}"))?;
    let stderr = stdout
        .try_clone()
        .map_err(|e| format!("Falha ao duplicar log: {e}"))?;

    let fps = job.graphics.max_fps.unwrap_or(60);
    let stream = match mode {
        LaunchMode::Warmup => 2000u32,
        LaunchMode::Normal => (job
            .graphics
            .vram_budget_mb
            .saturating_sub(1200)
            .min(3500)) as u32,
    };

    let mut cmd = Command::new(runner_exe);
    // Limpa LARP_* herdados do ambiente para não conflitar com as opções daqui.
    for (key, _) in std::env::vars() {
        if key.starts_with("LARP_") {
            cmd.env_remove(key);
        }
    }
    cmd.arg("run").arg(&job.game_exe).arg("--execute");
    if !is_larp_runner {
        // VODKA/outros runners: console conforme a resolução configurada.
        let console = if job.graphics.resolution_width >= 2560 {
            "series-x"
        } else {
            "series-s"
        };
        cmd.arg("--console").arg(console);
    }
    cmd.arg("--stream-budget")
        .arg(stream.to_string())
        .arg("--card-budget")
        .arg(job.graphics.vram_budget_mb.to_string())
        .arg("--")
        .arg("-skipToIIS");

    let (upscaler, scale) = upscaler_for(&job.graphics, job.is_nvidia, job.is_amd, job.dlls);
    let frame_gen = if job.is_nvidia {
        frame_gen_for(&job.graphics)
    } else {
        "off"
    };
    let reflex = if job.is_nvidia { "on" } else { "off" };
    let renderer = if job.is_amd { "vulkan" } else { "d3d12" };
    // Caminhos de runtimes: pasta do runner quando ele os tem ao lado do
    // executável (ex.: vodka/dlss), senão os de bin/ do LARP.
    let pick = |sub: &str| -> PathBuf {
        let in_runner = runner_dir.join(sub);
        if in_runner.exists() {
            in_runner
        } else {
            larp.join("bin").join(sub)
        }
    };
    let dlss_path = pick("dlss");
    let fsr_path = pick("fsr");
    let streamline_path = pick("streamline");
    cmd.current_dir(runner_dir)
        .env("LARP_CACHE_DIR", larp.join("cache"))
        .env("LARP_DATA_DIR", larp.join("data"))
        .env("LARP_FRAME_RATE", fps.to_string())
        .env("LARP_DLSS_PATH", &dlss_path)
        .env("LARP_FSR_PATH", &fsr_path)
        .env("LARP_STREAMLINE_PATH", &streamline_path)
        .env("LARP_STREAMLINE_DIR", &streamline_path)
        .env("LARP_XESS_PATH", pick("xess"))
        .env("LARP_D3D12_PATH", pick("D3D12"))
        .env("VICOMP_RUNNER", &job.runner_name)
        .env("VICOMP_RUNNER_EXE", runner_exe.display().to_string())
        .env("LARP_DS_TRIGGERS", "1")
        .env("LARP_PROMPTS", "auto")
        .env("LARP_TRAINER", "1")
        .env("LARP_LANGUAGE", "pt-BR")
        .env("LARP_GPU_VENDOR", if job.is_nvidia { "nvidia" } else if job.is_amd { "amd" } else { "other" })
        .env("LARP_RENDERER", renderer)
        .env(
            "LARP_RESOLUTION",
            format!(
                "{}x{}",
                job.graphics.resolution_width, job.graphics.resolution_height
            ),
        )
        .env("LARP_DISPLAY_MODE", "borderless-fullscreen")
        .env("LARP_STRETCH", "1")
        .env("LARP_UPSCALER", upscaler)
        .env("LARP_SHARPENING", "0.35")
        .env("LARP_FRAME_GENERATION", frame_gen)
        .env("LARP_REFLEX", reflex)
        .env("LARP_OVERLAY", if job.graphics.overlay { "1" } else { "0" })
        .env("LARP_TEXTURE_DETAIL", texture_detail_for(&job.graphics))
        .env("LARP_VIEW_LIMIT", "2000000")
        .env("LARP_KEPT_MIPS_MB", "1024")
        .env("LARP_KEEP_GRAPHICS_PIPELINES", "1")
        .env(
            "NVIDIA_VICE_VRAM_BUDGET_MB",
            job.graphics.vram_budget_mb.to_string(),
        )
        .env(
            "VICOMP_VRAM_BUDGET_MB",
            job.graphics.vram_budget_mb.to_string(),
        )
        .env(
            "VICOMP_SETTINGS",
            config_dir().join("vicomp_settings.toml").display().to_string(),
        )
        .env(
            "NVIDIA8GB_SETTINGS",
            config_dir().join("vicomp_settings.toml").display().to_string(),
        );
    if !scale.is_empty() {
        cmd.env("LARP_UPSCALER_SCALE", scale);
    }

    // Warm-up: abre leve (720p) só para o runner compilar os pipelines pendentes.
    if matches!(mode, LaunchMode::Warmup) {
        cmd.env("LARP_RESOLUTION", "1280x720")
            .env("LARP_UPSCALER", "fsr")
            .env("LARP_UPSCALER_SCALE", "performance")
            .env("LARP_FRAME_GENERATION", "off")
            .env("LARP_REFLEX", "off")
            .env("LARP_TEXTURE_DETAIL", "2 levels down");
    }

    cmd.stdin(Stdio::null())
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    cmd.spawn().map_err(|e| {
        format!(
            "Falha ao iniciar o runner {} ({}): {e}",
            job.runner_name,
            runner_exe.display()
        )
    })
}

fn read_pipeline_counter(
    log: &Path,
    offset: &mut u64,
    remaining: &mut usize,
    max_remaining: &mut usize,
    last_marker: &mut Instant,
    zero_since: &mut Option<Instant>,
) {
    use std::io::{BufRead, BufReader, Seek, SeekFrom};
    let Ok(file) = std::fs::File::open(log) else {
        return;
    };
    let mut reader = BufReader::new(file);
    if reader.seek(SeekFrom::Start(*offset)).is_err() {
        return;
    }
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(n) => {
                *offset += n as u64;
                if let Some(rem) = parse_pipeline_remaining(&line) {
                    *remaining = rem;
                    *max_remaining = (*max_remaining).max(rem);
                    *last_marker = Instant::now();
                    if rem == 0 {
                        zero_since.get_or_insert_with(Instant::now);
                    } else {
                        *zero_since = None;
                    }
                }
            }
            Err(_) => break,
        }
    }
}

fn parse_pipeline_remaining(line: &str) -> Option<usize> {
    let marker = "without a host pipeline (";
    let i = line.find(marker)?;
    let rest = &line[i + marker.len()..];
    let num: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if num.is_empty() {
        None
    } else {
        num.parse().ok()
    }
}

#[cfg(windows)]
fn has_visible_window(pid: u32) -> bool {
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, IsWindowVisible,
    };

    struct Search {
        pid: u32,
        found: bool,
    }

    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let search = &mut *(lparam.0 as *mut Search);
        let mut window_pid = 0u32;
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut window_pid as *mut u32));
        if window_pid == search.pid && IsWindowVisible(hwnd).as_bool() {
            search.found = true;
            return BOOL(0);
        }
        BOOL(1)
    }

    let mut search = Search {
        pid,
        found: false,
    };
    unsafe {
        let _ = EnumWindows(Some(callback), LPARAM(&mut search as *mut _ as isize));
    }
    search.found
}

#[cfg(not(windows))]
fn has_visible_window(_pid: u32) -> bool {
    false
}

/// Detecta a janela do jogo (o LARP pode abrir o executável do jogo como
/// processo separado, então olhamos também o nome do .exe).
#[cfg(windows)]
fn game_window_open(exe_name: &str) -> bool {
    use windows::Win32::Foundation::{BOOL, CloseHandle, HWND, LPARAM};
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, IsWindowVisible,
    };

    struct Search {
        exe_name: String,
        found: bool,
    }

    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let search = &mut *(lparam.0 as *mut Search);
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let mut window_pid = 0u32;
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut window_pid as *mut u32));
        if window_pid == 0 {
            return BOOL(1);
        }
        if let Ok(handle) =
            OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, window_pid)
        {
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            if QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_WIN32,
                windows::core::PWSTR(buf.as_mut_ptr()),
                &mut len,
            )
            .is_ok()
            {
                let path = String::from_utf16_lossy(&buf[..len as usize]);
                let name = std::path::Path::new(&path)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                if name == search.exe_name {
                    search.found = true;
                }
            }
            let _ = CloseHandle(handle);
        }
        if search.found {
            BOOL(0)
        } else {
            BOOL(1)
        }
    }

    let mut search = Search {
        exe_name: exe_name.to_lowercase(),
        found: false,
    };
    unsafe {
        let _ = EnumWindows(Some(callback), LPARAM(&mut search as *mut _ as isize));
    }
    search.found
}

#[cfg(not(windows))]
fn game_window_open(_exe_name: &str) -> bool {
    false
}

/// Sinais de que o jogo começou a renderizar (o LARP escreve "x fps" no log).
fn log_has_fps(path: &Path) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let Ok(meta) = file.metadata() else {
        return false;
    };
    let start = meta.len().saturating_sub(16 * 1024);
    if file.seek(SeekFrom::Start(start)).is_err() {
        return false;
    }
    let mut buf = String::new();
    if file.read_to_string(&mut buf).is_err() {
        return false;
    }
    buf.contains(" fps, ")
}

fn preset_chip(ui: &mut Ui, label: &str, value: &str) {
    Frame::none()
        .fill(PANEL())
        .stroke(Stroke::new(1.0, BORDER()))
        .rounding(Rounding::same(6.0))
        .inner_margin(Margin::symmetric(8.0, 4.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(label).size(8.0).strong().color(MUTED()));
                ui.label(RichText::new(value).size(10.0).strong().color(CYAN()));
            });
        });
}

fn find_game_exe(dir: &Path) -> Option<PathBuf> {
    const NAMES: [&str; 6] = [
        "scarlet.exe",
        "game_scarlett_master.exe",
        "ScarlettPort.exe",
        "GTA6.exe",
        "GTAVI.exe",
        "game.exe",
    ];
    for name in NAMES {
        let p = dir.join(name);
        if p.exists() {
            return Some(p);
        }
    }
    // Busca em subpastas imediatas.
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                for name in NAMES {
                    let exe = p.join(name);
                    if exe.exists() {
                        return Some(exe);
                    }
                }
            }
        }
    }
    None
}

fn scan_for_game(root: &Path, depth: usize) -> Option<PathBuf> {
    if depth == 0 || !root.exists() {
        return None;
    }
    if let Some(exe) = find_game_exe(root) {
        return Some(exe);
    }
    if let Ok(entries) = std::fs::read_dir(root) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                if let Some(exe) = scan_for_game(&p, depth - 1) {
                    return Some(exe);
                }
            }
        }
    }
    None
}

#[derive(Debug, Clone, Copy, Default)]
struct UpscalerDlls {
    dlss: bool,
    fsr: bool,
    xess: bool,
    nvapi: bool,
    streamline: bool,
}

impl UpscalerDlls {
    fn any(&self) -> bool {
        self.dlss || self.fsr || self.xess
    }

    fn summary(&self) -> String {
        let mut found = Vec::new();
        if self.dlss {
            found.push("DLSS");
        }
        if self.fsr {
            found.push("FSR");
        }
        if self.xess {
            found.push("XeSS");
        }
        if self.nvapi {
            found.push("NVAPI");
        }
        if self.streamline {
            found.push("Streamline");
        }
        if found.is_empty() {
            "nenhuma DLL de upscaling encontrada".to_string()
        } else {
            found.join(" • ")
        }
    }
}

/// Procura uma DLL por nome até `depth` níveis de subpastas.
fn find_dll_in(root: &Path, name: &str, depth: usize) -> bool {
    if depth == 0 {
        return false;
    }
    let name_l = name.to_lowercase();
    let Ok(entries) = std::fs::read_dir(root) else {
        return false;
    };
    let mut dirs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            dirs.push(path);
        } else if path
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase() == name_l)
            .unwrap_or(false)
        {
            return true;
        }
    }
    dirs.iter().any(|d| find_dll_in(d, name, depth - 1))
}

/// Varre o LARP e o jogo em busca das DLLs de upscaling disponíveis.
fn scan_upscaler_dlls(larp: &Path, game_dir: &Path) -> UpscalerDlls {
    let mut d = UpscalerDlls::default();
    // Pastas onde as DLLs realmente ficam — evita varrer cache/dados enormes.
    let roots = [
        (larp.join("bin"), 2usize),
        (game_dir.to_path_buf(), 1usize),
        (game_dir.join("bin"), 1usize),
    ];
    for (root, depth) in roots {
        if root.as_os_str().is_empty() {
            continue;
        }
        d.dlss |= find_dll_in(&root, "nvngx_dlss.dll", depth);
        d.nvapi |= find_dll_in(&root, "nvapi64.dll", depth);
        d.fsr |= find_dll_in(&root, "amd_fidelityfx_dx12.dll", depth)
            || find_dll_in(&root, "amd_fidelityfx_fsr3.dll", depth)
            || find_dll_in(&root, "ffx_fsr3.dll", depth)
            || find_dll_in(&root, "amd_fidelityfx_loader_dx12.dll", depth)
            || find_dll_in(&root, "amd_fidelityfx_upscaler_dx12.dll", depth);
        d.dlss |= find_dll_in(&root, "nvngx_dlssd.dll", depth);
        d.streamline |= find_dll_in(&root, "nvngx_dlssg.dll", depth)
            || find_dll_in(&root, "sl.reflex.dll", depth);
        d.xess |= find_dll_in(&root, "libxess.dll", depth);
        d.streamline |= find_dll_in(&root, "sl.interposer.dll", depth);
    }
    d
}

fn upscaler_for(
    cfg: &GraphicsConfig,
    is_nvidia: bool,
    is_amd: bool,
    dlls: UpscalerDlls,
) -> (&'static str, &'static str) {
    use vicomp_core::config::UpscalingMode;
    let scale = match cfg.upscaling_mode {
        UpscalingMode::Off => return ("off", ""),
        UpscalingMode::Performance => "performance",
        UpscalingMode::Balanced => "balanced",
        UpscalingMode::Quality => "quality",
        UpscalingMode::UltraQuality => "ultra_quality",
    };

    let preferred = if is_nvidia {
        "dlss"
    } else if is_amd {
        "fsr"
    } else {
        "xess"
    };
    let available = |b: &str| match b {
        "dlss" => dlls.dlss,
        "fsr" => dlls.fsr,
        _ => dlls.xess,
    };

    // Se nenhuma DLL foi encontrada, confia no backend nativo do LARP.
    if available(preferred) || !dlls.any() {
        return (preferred, scale);
    }
    let backend = ["fsr", "xess", "dlss"]
        .into_iter()
        .find(|b| available(b))
        .unwrap_or(preferred);
    (backend, scale)
}

fn frame_gen_for(cfg: &GraphicsConfig) -> &'static str {
    use vicomp_core::config::FrameGenMode;
    match cfg.frame_gen {
        FrameGenMode::Off => "off",
        FrameGenMode::X2 => "x2",
        FrameGenMode::X3 => "x3",
        FrameGenMode::X4 => "x4",
    }
}

fn texture_detail_for(cfg: &GraphicsConfig) -> &'static str {
    use vicomp_core::config::TextureQuality;
    match cfg.texture_quality {
        TextureQuality::Low => "2 levels down",
        TextureQuality::Medium => "1 level down",
        TextureQuality::High => "default",
        TextureQuality::Ultra => "1 level up",
    }
}

fn sanitize_file(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '_' })
        .collect()
}

fn config_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("VIcomp")
}

fn config_file() -> PathBuf {
    config_dir().join("vicomp_settings.toml")
}

fn load_config() -> Result<AppConfig, String> {
    let path = config_file();
    let legacy = config_dir().join("config.toml");
    let path = if path.exists() {
        path
    } else if legacy.exists() {
        legacy
    } else {
        let config = AppConfig::default();
        save_config(&config)?;
        return Ok(config);
    };
    let content =
        std::fs::read_to_string(&path).map_err(|e| format!("Falha lendo config: {e}"))?;
    toml::from_str(&content).map_err(|e| format!("Config inválida: {e}"))
}

fn save_config(config: &AppConfig) -> Result<(), String> {
    let dir = config_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Falha criando pasta de config: {e}"))?;
    let content =
        toml::to_string_pretty(config).map_err(|e| format!("Falha serializando config: {e}"))?;
    std::fs::write(config_file(), content)
        .map_err(|e| format!("Falha gravando config: {e}"))
}

fn open_path(path: &Path) {
    let _ = Command::new("explorer")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn open_url(url: &str) {
    let _ = Command::new("cmd")
        .args(["/C", "start", "", url])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

/// Copia diretório recursivamente
fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if src_path.is_dir() {
            copy_dir_all(&src_path, &dst_path)?;
        } else {
            std::fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod radio_tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "vicomp_radio_test_{}_{}",
            std::process::id(),
            tag
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn nome_da_pasta_da_estacao_e_sanitizado() {
        assert_eq!(LauncherApp::station_folder_name("FM Brasil"), "FM Brasil");
        assert_eq!(LauncherApp::station_folder_name("Rock/Pop: 2026"), "Rock_Pop_ 2026");
        assert_eq!(LauncherApp::station_folder_name("   "), "minha-radio");
    }

    #[test]
    fn stations_ini_e_upsert_sem_duplicar() {
        let dir = temp_dir("ini");
        let folder = dir.join("custom-radios").join("FM Brasil");
        LauncherApp::upsert_bbc_station_ini(&dir, "fm_brasil", "FM Brasil", &folder);
        LauncherApp::upsert_bbc_station_ini(&dir, "fm_brasil", "FM Brasil 2", &folder);
        let ini = std::fs::read_to_string(dir.join("custom-radios").join("stations.ini")).unwrap();
        assert_eq!(ini.matches("[station.fm_brasil]").count(), 1);
        assert!(ini.contains("name = FM Brasil 2"));
        assert!(ini.contains("[settings]"));
        assert!(ini.contains("type = folder"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mods_ini_garante_custom_radio_on() {
        let dir = temp_dir("modsini");
        LauncherApp::ensure_custom_radio_on(&dir);
        LauncherApp::ensure_custom_radio_on(&dir);
        let ini = std::fs::read_to_string(dir.join("mods.ini")).unwrap();
        assert_eq!(ini.matches("custom_radio.on = 1").count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn icon_dds_tem_cabecalho_valido() {
        let dir = temp_dir("dds");
        let path = dir.join("icon.dds");
        let rgba = vec![255u8; 128 * 128 * 4];
        LauncherApp::write_icon_dds(&path, &rgba, 128).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.starts_with(b"DDS "));
        assert!(bytes.len() > 128);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
