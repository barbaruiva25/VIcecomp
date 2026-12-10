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
    config::{AppConfig, GraphicsConfig, HardwareInfo, Preset},
    controller::ControllerManager,
    device::D3D12Device,
    hardware::{detect_hardware, GpuVendor, SystemStatus},
    saves::{ProfileInfo, SaveManager},
    updater::{self, ReleaseInfo},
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
        }
    }
}

enum UpdMsg {
    Releases(Vec<ReleaseInfo>),
    CheckError(String),
    Progress(f32, String),
    Installed(String),
    InstallError(String),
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

struct LaunchJob {
    larp: PathBuf,
    game_exe: PathBuf,
    game_dir: PathBuf,
    graphics: GraphicsConfig,
}

struct LauncherApp {
    config: AppConfig,
    hardware: SystemStatus,
    device: Option<Arc<D3D12Device>>,
    vram: Option<Arc<VramManager>>,
    controllers: Option<ControllerManager>,

    current_tab: Tab,
    logs: Arc<Mutex<Vec<String>>>,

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

    // Updater
    releases: Vec<ReleaseInfo>,
    releases_loading: bool,
    update_rx: Option<Receiver<UpdMsg>>,
    update_busy: bool,
    update_progress: f32,
    update_status: String,
    restart_pending: bool,

    // Diversos
    installing_tag: Option<String>,
    last_check: Instant,

    // Inicialização do jogo
    launch_rx: Option<Receiver<LaunchMsg>>,
    launch_busy: bool,
    launch_progress: f32,
    launch_status: String,
    launch_cancel: Arc<AtomicBool>,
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
            larp_dir: None,
            game_dir: None,
            game_exe: None,
            runner_names: Vec::new(),
            live_saves_dir: None,
            profiles: Vec::new(),
            new_profile_name: String::new(),
            saves_notice: String::new(),
            releases: Vec::new(),
            releases_loading: false,
            update_rx: None,
            update_busy: false,
            update_progress: 0.0,
            update_status: String::new(),
            restart_pending: false,
            installing_tag: None,
            last_check: Instant::now() - Duration::from_secs(60),
            launch_rx: None,
            launch_busy: false,
            launch_progress: 0.0,
            launch_status: String::new(),
            launch_cancel: Arc::new(AtomicBool::new(false)),
        };
        app.log(format!("Launcher iniciado (versão {APP_VERSION})."));
        app.detect_all(false);
        app.refresh_saves();
        app.refresh_hardware();
        if app.config.auto_update {
            app.spawn_update_check(&ctx);
        }
        app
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
        if let Some(larp) = &self.larp_dir {
            if let Ok(text) = std::fs::read_to_string(larp.join("game-dir.txt")) {
                let dir = PathBuf::from(text.trim());
                if let Some(exe) = find_game_exe(&dir) {
                    return Some(exe);
                }
            }
        }

        let mut roots = vec![
            PathBuf::from(r"G:\GTA VI"),
            PathBuf::from(r"G:\GTA VI\GTA6.Xbox.v1.0.2.1-CYBERLEEK"),
        ];
        if let Ok(cwd) = std::env::current_dir() {
            roots.push(cwd);
        }
        for root in roots {
            if let Some(exe) = scan_for_game(&root, 3) {
                return Some(exe);
            }
        }
        None
    }

    fn larp_version(&self) -> Option<String> {
        self.larp_dir
            .as_ref()
            .and_then(|d| updater::installed_version(d))
    }

    fn best_update(&self) -> Option<ReleaseInfo> {
        let local = self.larp_version().unwrap_or_default();
        if local.is_empty() {
            return self.releases.iter().find(|r| !r.prerelease).cloned();
        }
        self.releases
            .iter()
            .filter(|r| self.config.include_prerelease || !r.prerelease)
            .find(|r| updater::is_newer(&r.tag, &local))
            .cloned()
    }

    // -----------------------------------------------------------------------
    // Saves
    // -----------------------------------------------------------------------
    fn refresh_runners(&mut self) {
        self.runner_names.clear();
        if let Some(larp) = &self.larp_dir {
            let data = larp.join("data");
            if let Ok(entries) = std::fs::read_dir(&data) {
                for entry in entries.flatten() {
                    if entry.path().is_dir() {
                        self.runner_names.push(entry.file_name().to_string_lossy().to_string());
                    }
                }
            }
        }
        self.runner_names.sort();
        if self.runner_names.is_empty() {
            self.runner_names.push("7952987A".to_string());
        }
        let chosen = self
            .config
            .selected_runner
            .clone()
            .filter(|r| self.runner_names.contains(r))
            .unwrap_or_else(|| self.runner_names[0].clone());
        self.config.selected_runner = Some(chosen);
        self.live_saves_dir = self.compute_live_saves_dir();
    }

    fn compute_live_saves_dir(&self) -> Option<PathBuf> {
        let larp = self.larp_dir.as_ref()?;
        let runner = self
            .config
            .selected_runner
            .clone()
            .unwrap_or_else(|| "7952987A".to_string());
        let data = larp.join("data");
        let runner_dir = data.join(&runner);
        if runner_dir.exists() {
            Some(runner_dir.join("saves"))
        } else {
            Some(data.join("7952987A").join("saves"))
        }
    }

    fn save_manager(&self) -> Option<SaveManager> {
        let live = self.live_saves_dir.clone()?;
        Some(SaveManager::new(self.config.saves_profiles_dir.clone(), live))
    }

    fn refresh_saves(&mut self) {
        if let Some(mgr) = self.save_manager() {
            let _ = mgr.ensure_dirs();
            self.profiles = mgr.list_profiles();
        } else {
            self.profiles.clear();
        }
    }

    // -----------------------------------------------------------------------
    // Updater
    // -----------------------------------------------------------------------
    fn spawn_update_check(&mut self, ctx: &egui::Context) {
        if self.releases_loading || self.update_busy {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.update_rx = Some(rx);
        self.releases_loading = true;
        self.update_status = "Consultando releases do LARP...".to_string();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            match updater::fetch_releases(true) {
                Ok(list) => {
                    let _ = tx.send(UpdMsg::Releases(list));
                }
                Err(e) => {
                    let _ = tx.send(UpdMsg::CheckError(e));
                }
            }
            ctx.request_repaint();
        });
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
                    "O jogo/LARP está aberto. Feche o jogo antes de atualizar.".to_string(),
                ));
                ctx2.request_repaint();
                return;
            }
            let tmp = std::env::temp_dir().join(format!(
                "nvidia_vice_update_{}.zip",
                sanitize_file(&release.tag)
            ));
            let tx_cb = tx.clone();
            let res = updater::download_with_progress(
                &release.download_url,
                &tmp,
                |done, total| {
                    let pct = if total > 0 {
                        done as f32 / total as f32
                    } else {
                        0.0
                    };
                    let msg = if total > 0 {
                        format!("Baixando {} — {:.0}%", release.tag, pct * 100.0)
                    } else {
                        format!("Baixando {} — {:.1} MB", release.tag, done as f64 / 1_048_576.0)
                    };
                    let _ = tx_cb.send(UpdMsg::Progress(pct * 0.85, msg));
                },
            );
            if let Err(e) = res {
                let _ = tx.send(UpdMsg::InstallError(e));
                ctx2.request_repaint();
                return;
            }
            let _ = tx.send(UpdMsg::Progress(
                0.9,
                "Aplicando atualização (saves e cache preservados)...".to_string(),
            ));
            ctx2.request_repaint();
            match updater::apply_update(&tmp, &larp) {
                Ok(files) => {
                    // Marcador de versão: UPDATEs não trazem BUILD.txt novo.
                    let _ = std::fs::write(larp.join("version.txt"), release.version());
                    let _ = std::fs::remove_file(&tmp);
                    let _ = tx.send(UpdMsg::Installed(format!(
                        "{} aplicada com sucesso ({files} arquivos). Reiniciando o launcher...",
                        release.tag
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

    fn handle_update_messages(&mut self, _ctx: &egui::Context) {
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
                    self.update_status.clear();
                    self.log(format!(
                        "{} builds do LARP carregados (oficiais + testes).",
                        self.releases.len()
                    ));
                }
                UpdMsg::CheckError(e) => {
                    self.releases_loading = false;
                    self.update_rx = None;
                    self.update_status = format!("Falha ao verificar: {e}");
                    self.log(self.update_status.clone());
                }
                UpdMsg::Progress(p, s) => {
                    self.update_progress = p;
                    self.update_status = s;
                }
                UpdMsg::Installed(msg) => {
                    self.update_busy = false;
                    self.update_progress = 1.0;
                    self.update_status = msg.clone();
                    self.log(msg.clone());
                    self.update_rx = None;
                    self.installing_tag = None;
                    // Recarrega a versão e reinicia o launcher.
                    if let Some(larp) = &self.larp_dir {
                        self.log(format!(
                            "Nova versão instalada: {}",
                            updater::installed_version(larp).unwrap_or_else(|| "?".into())
                        ));
                    }
                    if let Ok(exe) = std::env::current_exe() {
                        if let Err(e) = updater::schedule_restart(&exe) {
                            self.log(format!("Falha ao reiniciar automaticamente: {e}"));
                        } else {
                            self.restart_pending = true;
                        }
                    }
                }
                UpdMsg::InstallError(e) => {
                    self.update_busy = false;
                    self.installing_tag = None;
                    self.update_rx = None;
                    self.update_status = format!("Erro ao atualizar: {e}");
                    self.log(self.update_status.clone());
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // Jogo
    // -----------------------------------------------------------------------
    fn start_launch(&mut self, ctx: &egui::Context, warmup: bool) {
        if self.launch_busy {
            return;
        }
        let Some(larp) = self.larp_dir.clone() else {
            self.log("Não posso iniciar: pasta do LARP não configurada.");
            self.launch_status = "Pasta do LARP não configurada.".to_string();
            return;
        };
        let Some(game_exe) = self.game_exe.clone() else {
            self.log("Não posso iniciar: executável do jogo não encontrado.");
            self.launch_status = "Executável do jogo não encontrado.".to_string();
            return;
        };
        if !larp.join("bin").join("larp.exe").exists() {
            self.log(format!("bin/larp.exe não encontrado em {}", larp.display()));
            self.launch_status = "bin/larp.exe não encontrado.".to_string();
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
        let ctx2 = ctx.clone();
        self.log(if warmup {
            "Iniciando o jogo COM warm-up de pipelines de shaders."
        } else {
            "Iniciando o jogo SEM warm-up (direto)."
        });

        std::thread::spawn(move || {
            let job = LaunchJob {
                larp,
                game_exe,
                game_dir,
                graphics,
            };

            emit(&tx, &ctx2, 0.02, "Preparando arquivos do LARP...");
            if let Err(e) = prepare_larp(&job) {
                fail(&tx, &ctx2, e);
                return;
            }

            if warmup {
                emit(
                    &tx,
                    &ctx2,
                    0.05,
                    "Abrindo o LARP em 1280x720 para carregar os pipelines de shaders...",
                );
                match spawn_larp(&job, LaunchMode::Warmup) {
                    Ok(mut child) => {
                        let log = job.larp.join("logs").join("warmup.log");
                        let started = Instant::now();
                        let mut offset: u64 = 0;
                        let mut max_remaining: usize = 0;
                        let mut remaining: usize = 0;
                        let mut last_marker = Instant::now();
                        let mut zero_since: Option<Instant> = None;

                        loop {
                            if cancel.load(Ordering::Relaxed) {
                                let _ = child.kill();
                                let _ = child.wait();
                                let _ = tx.send(LaunchMsg::Cancelled);
                                ctx2.request_repaint();
                                return;
                            }

                            read_pipeline_counter(
                                &log,
                                &mut offset,
                                &mut remaining,
                                &mut max_remaining,
                                &mut last_marker,
                                &mut zero_since,
                            );

                            let ratio = if max_remaining > 0 {
                                (max_remaining.saturating_sub(remaining)) as f32
                                    / max_remaining as f32
                            } else {
                                0.0
                            };
                            let mut p = 0.05 + ratio.clamp(0.0, 1.0) * 0.68;
                            // Sem contador no log: avança devagar para não parecer travado.
                            if max_remaining == 0 {
                                p = 0.05
                                    + (started.elapsed().as_secs_f32() / (25.0 * 60.0))
                                        .min(1.0)
                                        * 0.60;
                            }
                            let msg = if max_remaining > 0 {
                                format!(
                                    "Carregando pipelines de shaders: {remaining} restantes..."
                                )
                            } else {
                                "Carregando pipelines de shaders...".to_string()
                            };
                            emit(&tx, &ctx2, p.min(0.74), msg);

                            if zero_since
                                .map(|t| t.elapsed() > Duration::from_secs(8))
                                .unwrap_or(false)
                            {
                                let _ = child.kill();
                                let _ = child.wait();
                                break;
                            }
                            if matches!(child.try_wait(), Ok(Some(_))) {
                                break;
                            }
                            if started.elapsed() > Duration::from_secs(30 * 60) {
                                let _ = child.kill();
                                let _ = child.wait();
                                break;
                            }
                            std::thread::sleep(Duration::from_millis(600));
                        }
                    }
                    Err(e) => {
                        fail(&tx, &ctx2, format!("Warm-up: {e}"));
                        return;
                    }
                }
                // Dá um instante para o LARP liberar os arquivos de cache antes de reabrir.
                std::thread::sleep(Duration::from_millis(1200));
                emit(&tx, &ctx2, 0.78, "Warm-up concluído. Abrindo o jogo...");
            } else {
                emit(&tx, &ctx2, 0.10, "Abrindo o jogo...");
            }

            match spawn_larp(&job, LaunchMode::Normal) {
                Ok(mut child) => {
                    let pid = child.id();
                    let play_log = job.larp.join("logs").join("play.log");
                    let game_name = job
                        .game_exe
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default();
                    emit(&tx, &ctx2, 0.90, "Iniciando o jogo...");
                    let started = Instant::now();
                    let mut opened = false;
                    loop {
                        if cancel.load(Ordering::Relaxed) {
                            let _ = child.kill();
                            let _ = child.wait();
                            let _ = tx.send(LaunchMsg::Cancelled);
                            ctx2.request_repaint();
                            return;
                        }
                        if has_visible_window(pid)
                            || game_window_open(&game_name)
                            || log_has_fps(&play_log)
                        {
                            opened = true;
                            break;
                        }
                        if let Ok(Some(status)) = child.try_wait() {
                            fail(
                                &tx,
                                &ctx2,
                                format!(
                                    "O jogo encerrou ao iniciar (código {}). Veja logs/play.log.",
                                    status.code().unwrap_or(-1)
                                ),
                            );
                            return;
                        }
                        if started.elapsed() > Duration::from_secs(120) {
                            break;
                        }
                        let p = 0.90
                            + (started.elapsed().as_secs_f32() / 60.0).min(1.0) * 0.09;
                        emit(&tx, &ctx2, p, "Aguardando a janela do jogo abrir...");
                        std::thread::sleep(Duration::from_millis(400));
                    }
                    emit(
                        &tx,
                        &ctx2,
                        1.0,
                        if opened {
                            "Jogo aberto!"
                        } else {
                            "Jogo iniciado (janela ainda não detectada)."
                        },
                    );
                    let _ = tx.send(LaunchMsg::Done(if opened {
                        "Jogo aberto com sucesso.".to_string()
                    } else {
                        "LARP iniciado; o jogo deve abrir em instantes.".to_string()
                    }));
                    ctx2.request_repaint();
                }
                Err(e) => fail(&tx, &ctx2, format!("Falha ao iniciar o jogo: {e}")),
            }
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
                    self.launch_progress = 1.0;
                    self.launch_status = msg.clone();
                    self.launch_rx = None;
                    self.log(msg);
                }
                LaunchMsg::Failed(e) => {
                    self.launch_busy = false;
                    self.launch_progress = 0.0;
                    self.launch_status = format!("Falha: {e}");
                    self.launch_rx = None;
                    self.log(format!("Falha ao iniciar: {e}"));
                }
                LaunchMsg::Cancelled => {
                    self.launch_busy = false;
                    self.launch_progress = 0.0;
                    self.launch_status = "Inicialização cancelada.".to_string();
                    self.launch_rx = None;
                    self.log("Inicialização do jogo cancelada pelo usuário.");
                }
            }
        }
    }

    fn refresh_hardware(&mut self) {
        self.hardware = detect_hardware();
        if let Some(gpu) = &self.hardware.gpu {
            self.log(format!(
                "Hardware atualizado: {} ({} MB VRAM, {})",
                gpu.name, gpu.vram_mb, gpu.vendor.as_str()
            ));
        } else {
            self.log("Hardware atualizado: GPU não detectada".to_string());
        }
    }
}

// ---------------------------------------------------------------------------
// UI
// ---------------------------------------------------------------------------
impl eframe::App for LauncherApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_update_messages(ctx);
        self.handle_launch_messages();

        if self.config.auto_update
            && !self.releases_loading
            && !self.update_busy
            && self.last_check.elapsed() > Duration::from_secs(600)
        {
            self.spawn_update_check(ctx);
        }

        if let Some(mgr) = &mut self.controllers {
            let _ = mgr.update();
        }

        if self.restart_pending {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        // Barra superior
        egui::TopBottomPanel::top("top_bar")
            .frame(Frame::none().fill(PANEL()).inner_margin(Margin::symmetric(14.0, 8.0)))
            .show(ctx, |ui| {
                egui::menu::bar(ui, |ui| {
                    ui.menu_button("ARQUIVO", |ui| {
                        if ui.button("Abrir pasta do LARP").clicked() {
                            if let Some(dir) = &self.larp_dir {
                                open_path(dir);
                            }
                            ui.close_menu();
                        }
                        if ui.button("Abrir pasta de saves").clicked() {
                            if let Some(dir) = &self.live_saves_dir {
                                open_path(dir);
                            }
                            ui.close_menu();
                        }
                        if ui.button("Abrir pasta de perfis").clicked() {
                            open_path(&self.config.saves_profiles_dir);
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Sair").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });
                    ui.menu_button("EXIBIR", |ui| {
                        for tab in [
                            Tab::Home,
                            Tab::Presets,
                            Tab::Saves,
                            Tab::Hardware,
                            Tab::Updates,
                            Tab::Settings,
                        ] {
                            if ui
                                .selectable_label(self.current_tab == tab, tab.label())
                                .clicked()
                            {
                                self.current_tab = tab;
                                ui.close_menu();
                            }
                        }
                    });
                    ui.menu_button("AJUDA", |ui| {
                        if ui.button("Verificar atualizações agora").clicked() {
                            self.spawn_update_check(ctx);
                            ui.close_menu();
                        }
                        if ui.button("Abrir log do LARP").clicked() {
                            if let Some(dir) = &self.larp_dir {
                                open_path(&dir.join("logs"));
                            }
                            ui.close_menu();
                        }
                        if ui.button("Sobre o VIcomp").clicked() {
                            self.log(format!(
                                "{APP_TITLE} v{APP_VERSION} — launcher LARP para GTA VI (AMD/NVIDIA)."
                            ));
                            ui.close_menu();
                        }
                    });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let larp = self.larp_version().unwrap_or_else(|| "LARP ?".into());
                        ui.label(
                            RichText::new(format!("Launcher {APP_VERSION}  •  LARP {larp}"))
                                .size(11.0)
                                .color(MUTED()),
                        );
                        Frame::none()
                            .fill(CARD())
                            .rounding(Rounding::same(20.0))
                            .inner_margin(Margin::symmetric(10.0, 4.0))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new("RTX 5060 8GB").size(10.0).strong().color(CYAN()),
                                );
                            });

                        let light = is_light_mode();
                        let (icon, tip) = if light {
                            ("☀", "Modo claro ativo — clique para o modo escuro")
                        } else {
                            ("🌙", "Modo escuro ativo — clique para o modo claro")
                        };
                        let theme_btn = egui::Button::new(
                            RichText::new(icon)
                                .size(16.0)
                                .color(if light { ORANGE() } else { CYAN() }),
                        )
                        .fill(CARD())
                        .stroke(Stroke::new(1.0, BORDER()))
                        .min_size(egui::vec2(34.0, 26.0));
                        if ui.add(theme_btn).on_hover_text(tip).clicked() {
                            self.config.light_mode = !light;
                            LIGHT_MODE.store(self.config.light_mode, Ordering::Relaxed);
                            apply_vice_theme(ctx);
                            LauncherApp::save(self);
                        }
                    });
                });
            });

        // Painel lateral
        egui::SidePanel::left("nav")
            .resizable(false)
            .exact_width(210.0)
            .frame(Frame::none().fill(PANEL()).inner_margin(Margin::same(12.0)))
            .show(ctx, |ui| {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    Frame::none()
                        .fill(PINK())
                        .rounding(Rounding::same(8.0))
                        .inner_margin(Margin::symmetric(8.0, 6.0))
                        .show(ui, |ui| {
                            ui.label(RichText::new("VI").size(18.0).strong().color(Color32::WHITE));
                        });
                    ui.vertical(|ui| {
                        ui.label(RichText::new("VIcomp").size(18.0).strong().color(PINK()));
                        ui.label(RichText::new("AMD / NVIDIA").size(9.0).color(CYAN()));
                    });
                });
                ui.add_space(18.0);

                for tab in [
                    Tab::Home,
                    Tab::Presets,
                    Tab::Saves,
                    Tab::Hardware,
                    Tab::Updates,
                    Tab::Settings,
                ] {
                    let selected = self.current_tab == tab;
                    let btn = egui::Button::new(
                        RichText::new(tab.label())
                            .size(13.0)
                            .strong()
                            .color(if selected { Color32::WHITE } else { MUTED() }),
                    )
                    .fill(if selected { PINK() } else { CARD() })
                    .stroke(Stroke::new(
                        1.0,
                        if selected { PINK() } else { BORDER() },
                    ))
                    .min_size(egui::vec2(ui.available_width(), 36.0));
                    if ui.add(btn).clicked() {
                        self.current_tab = tab;
                    }
                    ui.add_space(4.0);
                }

                ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(format!("versão {APP_VERSION}"))
                            .size(10.0)
                            .color(MUTED()),
                    );
                    ui.add_space(6.0);
                    let can_start = self.larp_dir.is_some()
                        && self.game_exe.is_some()
                        && !self.launch_busy;
                    let btn = egui::Button::new(
                        RichText::new("INICIAR JOGO")
                            .size(15.0)
                            .strong()
                            .color(if can_start { ON_ACCENT() } else { MUTED() }),
                    )
                    .fill(if can_start { CYAN() } else { CARD() })
                    .stroke(Stroke::new(1.0, if can_start { CYAN() } else { BORDER() }))
                    .min_size(egui::vec2(ui.available_width(), 44.0));
                    if ui.add_enabled(can_start, btn).clicked() {
                        self.start_launch(ctx, false);
                    }
                    ui.add_space(5.0);
                    let warm_btn = egui::Button::new(
                        RichText::new("CARREGAR SHADERS")
                            .size(11.0)
                            .strong()
                            .color(if can_start { ORANGE() } else { MUTED() }),
                    )
                    .fill(CARD())
                    .stroke(Stroke::new(1.0, if can_start { ORANGE() } else { BORDER() }))
                    .min_size(egui::vec2(ui.available_width(), 32.0));
                    if ui
                        .add_enabled(can_start, warm_btn)
                        .on_hover_text(
                            "Abre o LARP em 720p para compilar os pipelines de shaders e depois inicia o jogo.",
                        )
                        .clicked()
                    {
                        self.start_launch(ctx, true);
                    }
                    ui.add_space(6.0);

                    if self.update_busy {
                        ui.add(
                            egui::ProgressBar::new(self.update_progress)
                                .desired_height(5.0)
                                .fill(PINK()),
                        );
                        ui.add_space(6.0);
                    }

                    if self.launch_busy || !self.launch_status.is_empty() {
                        ui.allocate_ui_with_layout(
                            egui::vec2(ui.available_width(), 78.0),
                            Layout::top_down(Align::Center),
                            |ui| {
                                ui.label(
                                    RichText::new(&self.launch_status)
                                        .size(9.0)
                                        .color(CYAN()),
                                );
                                ui.add_space(2.0);
                                ui.add(
                                    egui::ProgressBar::new(self.launch_progress)
                                        .desired_height(9.0)
                                        .fill(if self.launch_busy { CYAN() } else { GREEN() }),
                                );
                                if self.launch_busy {
                                    ui.add_space(4.0);
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("Cancelar").size(9.0),
                                            )
                                            .fill(CARD())
                                            .stroke(Stroke::new(1.0, BORDER())),
                                        )
                                        .clicked()
                                    {
                                        self.launch_cancel.store(true, Ordering::Relaxed);
                                    }
                                }
                            },
                        );
                    }
                });
            });

        // Conteúdo
        egui::CentralPanel::default()
            .frame(Frame::none().fill(BG()).inner_margin(Margin::same(18.0)))
            .show(ctx, |ui| {
                match self.current_tab {
                    Tab::Home => self.show_home(ui, ctx),
                    Tab::Presets => self.show_presets(ui),
                    Tab::Saves => self.show_saves(ui),
                    Tab::Hardware => self.show_hardware(ui),
                    Tab::Updates => self.show_updates(ui, ctx),
                    Tab::Settings => self.show_settings(ui, ctx),
                }
            });

        ctx.request_repaint_after(Duration::from_millis(200));
    }
}

impl LauncherApp {
    // -----------------------------------------------------------------------
    // INÍCIO
    // -----------------------------------------------------------------------
    fn show_home(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                Frame::none()
                    .fill(BANNER())
                    .stroke(Stroke::new(1.0, PURPLE()))
                    .rounding(Rounding::same(14.0))
                    .inner_margin(Margin::same(20.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new("BEM-VINDO A VICE CITY")
                                        .size(26.0)
                                        .strong()
                                        .color(PINK()),
                                );
                                ui.label(
                                    RichText::new("GTA VI via LARP • RTX 5060 8 GB")
                                        .size(12.0)
                                        .color(CYAN()),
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
                                                    "LARP {}",
                                                    self.larp_version()
                                                        .unwrap_or_else(|| "não detectado".into())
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
                                        RichText::new(format!(
                                            "NOVA VERSÃO DISPONÍVEL: {}",
                                            best.tag
                                        ))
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
                            ui.label(
                                RichText::new(&self.update_status).size(11.0).color(TEXT()),
                            );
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
                                    ui.with_layout(
                                        Layout::right_to_left(Align::Center),
                                        |ui| {
                                            if ui.button("Cancelar").clicked() {
                                                self.launch_cancel
                                                    .store(true, Ordering::Relaxed);
                                            }
                                        },
                                    );
                                }
                            });
                            ui.label(
                                RichText::new(&self.launch_status).size(12.0).color(TEXT()),
                            );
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
                            self.status_row(ui, "PRESET", self.config.preset.display_name());
                            self.status_row(
                                ui,
                                "RUNNER",
                                self.config.selected_runner.as_deref().unwrap_or("—"),
                            );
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
                                "LARP",
                                self.larp_dir
                                    .as_ref()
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
                                        egui::Button::new(
                                            RichText::new("Abrir jogo")
                                                .strong()
                                                .color(ON_ACCENT()),
                                        )
                                        .fill(CYAN()),
                                    )
                                    .clicked()
                                {
                                    self.start_launch(ctx, false);
                                }
                                if ui
                                    .add_enabled(
                                        !self.launch_busy,
                                        egui::Button::new("Carregar shaders e jogar"),
                                    )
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
                            self.spawn_update_check(ctx);
                        }
                        if ui.button("Abrir pasta do LARP").clicked() {
                            if let Some(dir) = &self.larp_dir {
                                open_path(dir);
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
            RichText::new("Escolha um perfil otimizado para os 8 GB da RTX 5060.")
                .size(11.0)
                .color(MUTED()),
        );
        ui.add_space(12.0);

        let mut chosen: Option<Preset> = None;
        for (idx, preset) in Preset::all().iter().enumerate() {
            let selected = self.config.preset == *preset;
            let cfg = preset.to_graphics_config();
            let border = if selected { CYAN() } else { BORDER() };
            let bg = if selected { CARD_HOVER() } else { CARD() };

            let inner = Frame::none()
                .fill(bg)
                .stroke(Stroke::new(if selected { 2.0 } else { 1.0 }, border))
                .rounding(Rounding::same(12.0))
                .inner_margin(Margin::same(16.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(preset.display_name())
                                    .size(16.0)
                                    .strong()
                                    .color(if selected { CYAN() } else { TEXT() }),
                            );
                            if selected {
                                ui.label(RichText::new("ATIVO").size(10.0).strong().color(GREEN()));
                            }
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("APLICAR").clicked() {
                                chosen = Some(*preset);
                            }
                        });
                    });
                    ui.label(
                        RichText::new(preset.description())
                            .size(11.0)
                            .color(MUTED()),
                    );
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        preset_chip(ui, "VRAM", &format!("{} MB", cfg.vram_budget_mb));
                        preset_chip(ui, "UPSCALING", &format!("{:?}", cfg.upscaling_mode));
                        preset_chip(ui, "TEXTURAS", &format!("{:?}", cfg.texture_quality));
                        preset_chip(ui, "RAY TRACING", if cfg.ray_tracing { "ON" } else { "OFF" });
                        preset_chip(ui, "FRAME GEN", &format!("{:?}", cfg.frame_gen));
                        preset_chip(ui, "MIP RESIDENTE", &format!("{}", cfg.max_mip_resident));
                    });
                });

            let rect = inner.response.rect;
            let resp = ui.interact(
                rect,
                egui::Id::new(("preset_card", idx)),
                egui::Sense::click(),
            );
            if resp.clicked() {
                chosen = Some(*preset);
            }
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            ui.add_space(10.0);
        }

        if let Some(preset) = chosen {
            if self.config.preset != preset {
                self.config.preset = preset;
                self.config.graphics = preset.to_graphics_config();
                self.save();
                self.log(format!("Preset aplicado: {}", preset.display_name()));
            }
        }

        ui.add_space(6.0);
        card_frame().show(ui, |ui| {
            section_title(ui, "AJUSTES RÁPIDOS");
            ui.add_space(6.0);
            egui::Grid::new("quick_graphics")
                .num_columns(2)
                .spacing([18.0, 10.0])
                .show(ui, |ui| {
                    ui.label(RichText::new("Resolução").color(MUTED()));
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::DragValue::new(&mut self.config.graphics.resolution_width)
                                .range(640..=3840)
                                .suffix(" px"),
                        );
                        ui.label("x");
                        ui.add(
                            egui::DragValue::new(&mut self.config.graphics.resolution_height)
                                .range(360..=2160)
                                .suffix(" px"),
                        );
                    });
                    ui.end_row();
                    ui.label(RichText::new("VRAM budget").color(MUTED()));
                    ui.add(
                        egui::DragValue::new(&mut self.config.graphics.vram_budget_mb)
                            .range(2048..=8192)
                            .suffix(" MB"),
                    );
                    ui.end_row();
                    ui.label(RichText::new("Limite de FPS").color(MUTED()));
                    let mut capped = self.config.graphics.max_fps.is_some();
                    if ui.checkbox(&mut capped, "limitar").changed() {
                        self.config.graphics.max_fps = if capped { Some(60) } else { None };
                        self.save();
                    }
                    if let Some(fps) = self.config.graphics.max_fps.as_mut() {
                        ui.add(egui::DragValue::new(fps).range(30..=240).suffix(" fps"));
                    }
                    ui.end_row();
                });
            ui.add_space(6.0);
            if ui.button("Salvar ajustes").clicked() {
                self.save();
                self.log("Ajustes de gráficos salvos.");
            }
        });
    }

    // -----------------------------------------------------------------------
    // SAVES
    // -----------------------------------------------------------------------
    fn show_saves(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("SAVES E PERFIS").size(22.0).strong().color(PINK()));
        ui.label(
            RichText::new(
                "Cada perfil guarda uma cópia dos saves. Alterne entre runners e faça backup/restauração.",
            )
            .size(11.0)
            .color(MUTED()),
        );
        ui.add_space(12.0);

        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("RUNNER").size(11.0).strong().color(CYAN()));
                let names = self.runner_names.clone();
                let mut selected = self
                    .config
                    .selected_runner
                    .clone()
                    .unwrap_or_else(|| names.first().cloned().unwrap_or_default());
                egui::ComboBox::from_id_source("runner_combo")
                    .selected_text(selected.clone())
                    .show_ui(ui, |ui| {
                        for name in &names {
                            ui.selectable_value(&mut selected, name.clone(), name);
                        }
                    });
                if selected != self.config.selected_runner.clone().unwrap_or_default() {
                    self.config.selected_runner = Some(selected);
                    self.live_saves_dir = self.compute_live_saves_dir();
                    self.refresh_saves();
                    self.save();
                }
                if ui.button("Abrir pasta").clicked() {
                    if let Some(dir) = &self.live_saves_dir {
                        open_path(dir);
                    }
                }
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(format!(
                    "Saves ativos: {}",
                    self.live_saves_dir
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| "não encontrado".into())
                ))
                .size(10.0)
                .color(MUTED()),
            );
            ui.label(
                RichText::new(format!(
                    "Perfis em: {}",
                    self.config.saves_profiles_dir.display()
                ))
                .size(10.0)
                .color(MUTED()),
            );
        });

        ui.add_space(12.0);
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("NOVO PERFIL").size(11.0).strong().color(CYAN()));
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_profile_name)
                        .hint_text("nome do perfil")
                        .desired_width(240.0),
                );
                if ui.button("Criar vazio").clicked() {
                    if let Some(mgr) = self.save_manager() {
                        match mgr.create_profile(&self.new_profile_name) {
                            Ok(()) => {
                                self.saves_notice =
                                    format!("Perfil \"{}\" criado.", self.new_profile_name.trim());
                                self.new_profile_name.clear();
                                self.refresh_saves();
                            }
                            Err(e) => self.saves_notice = e,
                        }
                    }
                }
                if ui.button("Salvar estado atual").clicked() {
                    if let Some(mgr) = self.save_manager() {
                        match mgr.backup_current(&self.new_profile_name) {
                            Ok(n) => {
                                self.saves_notice = format!(
                                    "{} arquivo(s) salvos no perfil \"{}\".",
                                    n,
                                    self.new_profile_name.trim()
                                );
                                self.new_profile_name.clear();
                                self.refresh_saves();
                            }
                            Err(e) => self.saves_notice = e,
                        }
                    }
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Importar .zip").clicked() {
                    if let Some(file) = rfd::FileDialog::new()
                        .add_filter("Arquivo ZIP", &["zip"])
                        .pick_file()
                    {
                        if let Some(mgr) = self.save_manager() {
                            match mgr.import_profile(&file) {
                                Ok(name) => {
                                    self.saves_notice =
                                        format!("Perfil importado: \"{name}\".");
                                    self.refresh_saves();
                                }
                                Err(e) => self.saves_notice = e,
                            }
                        }
                    }
                }
                if !self.saves_notice.is_empty() {
                    ui.label(RichText::new(&self.saves_notice).size(11.0).color(CYAN()));
                }
            });
        });

        ui.add_space(12.0);
        ui.label(RichText::new("PERFIS").size(11.0).strong().color(CYAN()));
        ui.add_space(6.0);

        if self.profiles.is_empty() {
            ui.label(
                RichText::new("Nenhum perfil ainda. Salve o estado atual para criar o primeiro.")
                    .size(11.0)
                    .color(MUTED()),
            );
        }

        let profiles = self.profiles.clone();
        for profile in profiles {
            let mut load = false;
            let mut overwrite = false;
            let mut export = false;
            let mut delete = false;
            card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(&profile.name)
                                .size(14.0)
                                .strong()
                                .color(TEXT()),
                        );
                        ui.label(
                            RichText::new(format!(
                                "{} arquivo(s) • {:.1} KB",
                                profile.files,
                                profile.size as f64 / 1024.0
                            ))
                            .size(10.0)
                            .color(MUTED()),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Excluir").clicked() {
                            delete = true;
                        }
                        if ui.button("Exportar").clicked() {
                            export = true;
                        }
                        if ui.button("Sobrescrever").clicked() {
                            overwrite = true;
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("CARREGAR")
                                        .strong()
                                        .color(ON_ACCENT()),
                                )
                                .fill(CYAN()),
                            )
                            .clicked()
                        {
                            load = true;
                        }
                    });
                });
            });
            ui.add_space(6.0);

            if load {
                if let Some(mgr) = self.save_manager() {
                    match mgr.restore_profile(&profile.name) {
                        Ok((n, note)) => {
                            self.saves_notice =
                                format!("Perfil \"{}\" carregado ({n} arquivos).{note}", profile.name);
                            self.log(self.saves_notice.clone());
                        }
                        Err(e) => self.saves_notice = e,
                    }
                }
            }
            if overwrite {
                if let Some(mgr) = self.save_manager() {
                    match mgr.backup_current(&profile.name) {
                        Ok(n) => {
                            self.saves_notice = format!(
                                "Perfil \"{}\" atualizado com {n} arquivo(s).",
                                profile.name
                            );
                            self.refresh_saves();
                        }
                        Err(e) => self.saves_notice = e,
                    }
                }
            }
            if export {
                if let Some(path) = rfd::FileDialog::new()
                    .set_file_name(format!("{}.zip", profile.name))
                    .add_filter("Arquivo ZIP", &["zip"])
                    .save_file()
                {
                    if let Some(mgr) = self.save_manager() {
                        match mgr.export_profile(&profile.name, &path) {
                            Ok(n) => {
                                self.saves_notice =
                                    format!("{n} arquivo(s) exportados para {}.", path.display());
                            }
                            Err(e) => self.saves_notice = e,
                        }
                    }
                }
            }
            if delete {
                if let Some(mgr) = self.save_manager() {
                    match mgr.delete_profile(&profile.name) {
                        Ok(()) => {
                            self.saves_notice = format!("Perfil \"{}\" excluído.", profile.name);
                            self.refresh_saves();
                        }
                        Err(e) => self.saves_notice = e,
                    }
                }
            }
        }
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

        // GPU Section
        let mut refresh_hardware = false;
        if let Some(gpu) = &self.hardware.gpu {
            let gpu_name = gpu.name.clone();
            let gpu_vendor_str = gpu.vendor.as_str().to_string();
            let gpu_vendor_id = gpu.vendor_id;
            let gpu_device_id = gpu.device_id;
            let gpu_driver_version = gpu.driver_version.clone();
            let gpu_vram_mb = gpu.vram_mb;

            card_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    Frame::none()
                        .fill(PURPLE())
                        .rounding(Rounding::same(10.0))
                        .inner_margin(Margin::same(14.0))
                        .show(ui, |ui| {
                            ui.label(RichText::new("GPU").size(20.0).strong().color(Color32::WHITE));
                        });
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(&gpu_name)
                                .size(16.0)
                                .strong()
                                .color(TEXT()),
                        );
                        ui.label(
                            RichText::new(format!(
                                "{} • Vendor {:04X} • Device {:04X} • Driver {}",
                                gpu_vendor_str, gpu_vendor_id, gpu_device_id, gpu_driver_version
                            ))
                            .size(10.0)
                            .color(MUTED()),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Atualizar").clicked() {
                            refresh_hardware = true;
                        }
                    });
                });
                ui.add_space(10.0);
                let vram_mb = gpu_vram_mb;
                let ratio = 0.5f32; // Placeholder - would need D3D12 for actual usage
                ui.add(
                    egui::ProgressBar::new(ratio.clamp(0.0, 1.0))
                        .text(format!(
                            "VRAM: {} MB ({} GB) • {}",
                            vram_mb,
                            vram_mb / 1024,
                            gpu_vendor_str
                        ))
                        .fill(if ratio > 0.9 { PINK() } else { CYAN() }),
                );

                ui.add_space(12.0);
                card_frame().show(ui, |ui| {
                    section_title(ui, "GPU DETALHES");
                    ui.add_space(4.0);
                    egui::Grid::new("gpu_details")
                        .num_columns(2)
                        .spacing([40.0, 8.0])
                        .show(ui, |ui| {
                            self.detail_row(ui, "VRAM física", &format!("{} MB ({:.1} GB)", vram_mb, vram_mb as f64 / 1024.0));
                            self.detail_row(ui, "Fabricante", &gpu_vendor_str);
                            self.detail_row(ui, "Vendor ID", &format!("0x{:04X}", gpu_vendor_id));
                            self.detail_row(ui, "Device ID", &format!("0x{:04X}", gpu_device_id));
                            self.detail_row(ui, "Driver", &gpu_driver_version);
                        });
                });
            });
        } else {
            card_frame().show(ui, |ui| {
                ui.label(RichText::new("GPU não detectada").color(PINK()));
            });
        };
        
        if refresh_hardware {
            self.refresh_hardware();
        }

        // CPU Section
        ui.add_space(12.0);
        card_frame().show(ui, |ui| {
            section_title(ui, "CPU");
            ui.add_space(4.0);
            egui::Grid::new("cpu_details")
                .num_columns(2)
                .spacing([40.0, 8.0])
                .show(ui, |ui| {
                    self.detail_row(ui, "Modelo", &self.hardware.cpu.brand);
                    self.detail_row(ui, "Núcleos físicos", &self.hardware.cpu.physical_cores.to_string());
                    self.detail_row(ui, "Núcleos lógicos", &self.hardware.cpu.logical_cores.to_string());
                    self.detail_row(ui, "Frequência base", &format!("{:.1} GHz", self.hardware.cpu.base_freq_ghz));
                    self.detail_row(ui, "Frequência máxima", &format!("{:.1} GHz", self.hardware.cpu.max_freq_ghz));
                });
        });

        // RAM Section
        ui.add_space(12.0);
        card_frame().show(ui, |ui| {
            section_title(ui, "MEMÓRIA RAM");
            ui.add_space(4.0);
            egui::Grid::new("ram_details")
                .num_columns(2)
                .spacing([40.0, 8.0])
                .show(ui, |ui| {
                    self.detail_row(ui, "Total", &format!("{} MB ({:.1} GB)", self.hardware.ram.total_mb, self.hardware.ram.total_mb as f64 / 1024.0));
                    self.detail_row(ui, "Disponível", &format!("{} MB ({:.1} GB)", self.hardware.ram.available_mb, self.hardware.ram.available_mb as f64 / 1024.0));
                });
        });

        // VRAM Manager Section (if available)
        if let Some(vram) = &self.vram {
            let (used, budget, peak) = vram.get_usage();
            ui.add_space(12.0);
            card_frame().show(ui, |ui| {
                section_title(ui, "ALOCAÇÃO DE VRAM (D3D12)");
                ui.add_space(4.0);
                egui::Grid::new("vram_details")
                    .num_columns(2)
                    .spacing([40.0, 8.0])
                    .show(ui, |ui| {
                        self.detail_row(ui, "Uso atual", &format!("{used} MB"));
                        self.detail_row(ui, "Budget", &format!("{budget} MB"));
                        self.detail_row(ui, "Pico", &format!("{peak} MB"));
                    });
            });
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
        ui.horizontal(|ui| {
            ui.label(RichText::new("ATUALIZAÇÕES DO LARP").size(22.0).strong().color(PINK()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add_enabled(
                        !self.releases_loading && !self.update_busy,
                        egui::Button::new("VERIFICAR AGORA"),
                    )
                    .clicked()
                {
                    self.spawn_update_check(ctx);
                }
            });
        });
        ui.label(
            RichText::new(
                "Builds oficiais e pré-releases Windows NVIDIA de github.com/larpcity/larp.",
            )
            .size(11.0)
            .color(MUTED()),
        );
        ui.add_space(10.0);

        let mut include_pre = self.config.include_prerelease;
        if ui
            .checkbox(&mut include_pre, "Mostrar versões de teste (pré-releases)")
            .changed()
        {
            self.config.include_prerelease = include_pre;
            self.save();
        }

        let current = self.larp_version().unwrap_or_else(|| "desconhecida".into());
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
                    if let Some(larp) = &self.larp_dir {
                        ui.label(RichText::new(larp.display().to_string()).size(10.0).color(MUTED()));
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
            return;
        }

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

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    section_title(ui, "PASTA DO LARP");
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
                        RichText::new(
                            "SEM WARM-UP: abre direto, sem pré-carregar shaders. COM WARM-UP: abre o LARP em 720p para compilar os pipelines pendentes e só então inicia o jogo — a barra de progresso acompanha até a janela abrir.",
                        )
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
                                    RichText::new("Iniciar sem warm-up")
                                        .strong()
                                        .color(ON_ACCENT()),
                                )
                                .fill(CYAN()),
                            )
                            .clicked()
                        {
                            self.start_launch(ctx, false);
                        }
                        if ui
                            .add_enabled(
                                enabled,
                                egui::Button::new("Carregar shaders e iniciar"),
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
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(
                            "Filtro fixo: apenas builds Windows NVIDIA (AMD/Arc/Linux são ignorados).",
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
                            open_url("https://github.com/larpcity/larp/releases");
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
            });
    }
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
    std::fs::write(larp.join("options.ini"), options)
        .map_err(|e| format!("Falha ao gravar options.ini: {e}"))?;
    for dir in ["cache", "data", "logs"] {
        std::fs::create_dir_all(larp.join(dir))
            .map_err(|e| format!("Falha ao criar {dir}: {e}"))?;
    }
    Ok(())
}

fn spawn_larp(job: &LaunchJob, mode: LaunchMode) -> Result<Child, String> {
    let larp = &job.larp;
    let larp_exe = larp.join("bin").join("larp.exe");
    if !larp_exe.exists() {
        return Err(format!("bin/larp.exe não encontrado em {}", larp.display()));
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

    let mut cmd = Command::new(&larp_exe);
    // Limpa LARP_* herdados do ambiente para não conflitar com as opções daqui.
    for (key, _) in std::env::vars() {
        if key.starts_with("LARP_") {
            cmd.env_remove(key);
        }
    }
    cmd.arg("run")
        .arg(&job.game_exe)
        .arg("--execute")
        .arg("--stream-budget")
        .arg(stream.to_string())
        .arg("--card-budget")
        .arg(job.graphics.vram_budget_mb.to_string())
        .arg("--")
        .arg("-skipToIIS");

    let (upscaler, scale) = upscaler_for(&job.graphics);
    cmd.current_dir(larp)
        .env("LARP_CACHE_DIR", larp.join("cache"))
        .env("LARP_DATA_DIR", larp.join("data"))
        .env("LARP_FRAME_RATE", fps.to_string())
        .env("LARP_DLSS_PATH", larp.join("bin").join("dlss"))
        .env("LARP_FSR_PATH", larp.join("bin").join("fsr"))
        .env("LARP_DS_TRIGGERS", "1")
        .env("LARP_PROMPTS", "auto")
        .env("LARP_TRAINER", "1")
        .env("LARP_LANGUAGE", "pt-BR")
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
        .env("LARP_FRAME_GENERATION", frame_gen_for(&job.graphics))
        .env("LARP_REFLEX", "on")
        .env("LARP_TEXTURE_DETAIL", texture_detail_for(&job.graphics))
        .env("LARP_VIEW_LIMIT", "2000000")
        .env("LARP_KEPT_MIPS_MB", "1024")
        .env("LARP_KEEP_GRAPHICS_PIPELINES", "1")
        .env(
            "NVIDIA_VICE_VRAM_BUDGET_MB",
            job.graphics.vram_budget_mb.to_string(),
        )
        .env(
            "NVIDIA8GB_SETTINGS",
            config_dir().join("config.toml").display().to_string(),
        );
    if !scale.is_empty() {
        cmd.env("LARP_UPSCALER_SCALE", scale);
    }

    // Warm-up: abre leve (720p) só para o LARP compilar os pipelines pendentes.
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

    cmd.spawn()
        .map_err(|e| format!("Falha ao iniciar bin/larp.exe: {e}"))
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

fn upscaler_for(cfg: &GraphicsConfig) -> (&'static str, &'static str) {
    use vicomp_core::config::UpscalingMode;
    match cfg.upscaling_mode {
        UpscalingMode::Off => ("off", ""),
        UpscalingMode::Performance => ("dlss", "performance"),
        UpscalingMode::Balanced => ("dlss", "balanced"),
        UpscalingMode::Quality => ("dlss", "quality"),
        UpscalingMode::UltraQuality => ("dlss", "ultra_quality"),
    }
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
        .join("NvidiVIce")
}

fn load_config() -> Result<AppConfig, String> {
    let path = config_dir().join("config.toml");
    if path.exists() {
        let content =
            std::fs::read_to_string(&path).map_err(|e| format!("Falha lendo config: {e}"))?;
        toml::from_str(&content).map_err(|e| format!("Config inválida: {e}"))
    } else {
        let config = AppConfig::default();
        save_config(&config)?;
        Ok(config)
    }
}

fn save_config(config: &AppConfig) -> Result<(), String> {
    let dir = config_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Falha criando pasta de config: {e}"))?;
    let content =
        toml::to_string_pretty(config).map_err(|e| format!("Falha serializando config: {e}"))?;
    std::fs::write(dir.join("config.toml"), content)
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
