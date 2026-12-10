//! Hardware detection and auto-calibration for VIcomp

use serde::{Deserialize, Serialize};
use sysinfo::System;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Foundation::*;
use windows::core::Interface;

/// GPU vendor identification
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum GpuVendor {
    #[default]
    Other,
    Nvidia,
    Amd,
    Intel,
}

impl GpuVendor {
    pub fn from_vendor_id(vendor_id: u32) -> Self {
        match vendor_id {
            0x10DE => GpuVendor::Nvidia,
            0x1002 => GpuVendor::Amd,
            0x8086 => GpuVendor::Intel,
            _ => GpuVendor::Other,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            GpuVendor::Nvidia => "NVIDIA",
            GpuVendor::Amd => "AMD",
            GpuVendor::Intel => "Intel",
            GpuVendor::Other => "Other",
        }
    }
}

/// GPU information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuInfo {
    pub name: String,
    pub vendor: GpuVendor,
    pub vendor_id: u32,
    pub device_id: u32,
    pub vram_mb: u64,
    pub driver_version: String,
}

/// CPU information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CpuInfo {
    pub brand: String,
    pub physical_cores: usize,
    pub logical_cores: usize,
    pub base_freq_ghz: f64,
    pub max_freq_ghz: f64,
}

/// RAM information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RamInfo {
    pub total_mb: u64,
    pub available_mb: u64,
}

/// Complete system status
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemStatus {
    pub gpu: Option<GpuInfo>,
    pub cpu: CpuInfo,
    pub ram: RamInfo,
}

/// Detect GPU via DXGI
fn detect_gpu() -> Option<GpuInfo> {
    unsafe {
        let factory: IDXGIFactory1 = match CreateDXGIFactory1() {
            Ok(f) => f,
            Err(_) => return None,
        };

        let mut adapter_index = 0;
        let mut best_gpu: Option<GpuInfo> = None;
        let mut best_vram = 0u64;

        loop {
            let adapter: IDXGIAdapter1 = match factory.EnumAdapters1(adapter_index) {
                Ok(a) => a,
                Err(_) => break,
            };

            let desc: DXGI_ADAPTER_DESC1 = match adapter.GetDesc1() {
                Ok(d) => d,
                Err(_) => {
                    adapter_index += 1;
                    continue;
                }
            };

            // Skip software adapter
            if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                adapter_index += 1;
                continue;
            }

            let vram = desc.DedicatedVideoMemory as u64;
            if vram > best_vram {
                best_vram = vram;
                let name = String::from_utf16_lossy(&desc.Description)
                    .trim_end_matches('\0')
                    .to_string();
                let vendor_id = desc.VendorId;
                let device_id = desc.DeviceId;
                let vendor = GpuVendor::from_vendor_id(vendor_id);

                // Try to get driver version via IDXGIAdapter3
                let driver_version = if let Ok(adapter3) = adapter.cast::<IDXGIAdapter3>() {
                    let mut driver_desc: DXGI_QUERY_VIDEO_MEMORY_INFO = std::mem::zeroed();
                    if adapter3.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut driver_desc).is_ok() {
                        format!("{}.{}.{}.{}",
                            (driver_desc.Budget >> 48) & 0xFFFF,
                            (driver_desc.Budget >> 32) & 0xFFFF,
                            (driver_desc.Budget >> 16) & 0xFFFF,
                            driver_desc.Budget & 0xFFFF)
                    } else {
                        "Unknown".to_string()
                    }
                } else {
                    "Unknown".to_string()
                };

                best_gpu = Some(GpuInfo {
                    name,
                    vendor,
                    vendor_id,
                    device_id,
                    vram_mb: vram / (1024 * 1024),
                    driver_version,
                });
            }
            adapter_index += 1;
        }

        best_gpu
    }
}

/// Detect CPU via sysinfo
fn detect_cpu() -> CpuInfo {
    let mut sys = System::new();
    sys.refresh_cpu_all();

    let cpus = sys.cpus();
    let brand = cpus.first().map(|c| c.brand().to_string()).unwrap_or_else(|| "Unknown CPU".into());
    let physical_cores = sys.physical_core_count().unwrap_or(cpus.len());
    let logical_cores = cpus.len();

    let base_freq = cpus.first().map(|c| c.frequency() as f64 / 1000.0).unwrap_or(0.0);
    let max_freq = cpus.iter().map(|c| c.frequency() as f64 / 1000.0).fold(0.0, f64::max);

    CpuInfo {
        brand,
        physical_cores,
        logical_cores,
        base_freq_ghz: base_freq,
        max_freq_ghz: max_freq,
    }
}

/// Detect RAM via sysinfo
fn detect_ram() -> RamInfo {
    let mut sys = System::new();
    sys.refresh_memory();
    RamInfo {
        total_mb: sys.total_memory() / (1024 * 1024),
        available_mb: sys.available_memory() / (1024 * 1024),
    }
}

/// Detect complete hardware
pub fn detect_hardware() -> SystemStatus {
    let gpu = detect_gpu();
    let cpu = detect_cpu();
    let ram = detect_ram();

    SystemStatus { gpu, cpu, ram }
}

/// Query current system status (alias for detect_hardware)
pub fn query_system_status() -> SystemStatus {
    detect_hardware()
}

/// Auto-calibrate preset based on VRAM tier and GPU vendor
pub fn calibrate_recommendations(status: &SystemStatus) -> (u32, u32, String, String, String, String, String, String, String) {
    let gpu = match &status.gpu {
        Some(g) => g,
        None => return (6000, 3000, "Entrada (Fallback)".into(), "FSR1_QUALITY".into(), "2X".into(), "1920x1080".into(), "full".into(), "quality".into(), "Baixo (Fallback)".into()),
    };

    let vram_gb = gpu.vram_mb as f64 / 1024.0;
    let is_nvidia = gpu.vendor == GpuVendor::Nvidia;

    if vram_gb <= 6.0 {
        // Entry tier (≤6GB VRAM)
        let budget = if is_nvidia { 5.5 } else { 5.0 };
        let stream = if is_nvidia { 2800 } else { 2500 };
        (budget as u32 * 1024, stream,
         "Entrada (≤6GB VRAM)".into(),
         if is_nvidia { "DLSS" } else { "FSR1_QUALITY" }.into(),
         "4X".into(), "1600x900".into(), "half".into(),
         "performance".into(), "Baixo (Desempenho 6GB-)".into())
    } else if vram_gb >= 12.0 {
        // Enthusiast tier (≥12GB VRAM)
        let budget = if is_nvidia { 11.0 } else { 10.5 };
        let stream = if is_nvidia { 5000 } else { 4500 };
        (budget as u32 * 1024, stream,
         "Entusiasta (≥12GB VRAM)".into(),
         if is_nvidia { "DLSS" } else { "FSR1_QUALITY" }.into(),
         "2X".into(), "2560x1440".into(), "full".into(),
         "quality".into(), "Alto (Dinâmico 12GB+)".into())
    } else {
        // Intermediate tier (8GB VRAM typical)
        let budget = if is_nvidia { 7.0 } else { 6.8 };
        let stream = if is_nvidia { 3500 } else { 3200 };
        (budget as u32 * 1024, stream,
         "Intermediário (8GB VRAM)".into(),
         if is_nvidia { "DLSS" } else { "FSR1_QUALITY" }.into(),
         "2X".into(), "1920x1080".into(), "full".into(),
         "quality".into(), "Médio (Otimizado 8GB)".into())
    }
}

/// Format bytes to human readable
pub fn fmt_bytes(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
    let mut size = bytes as f64;
    let mut unit_idx = 0;
    while size >= 1024.0 && unit_idx < UNITS.len() - 1 {
        size /= 1024.0;
        unit_idx += 1;
    }
    format!("{:.1} {}", size, UNITS[unit_idx])
}