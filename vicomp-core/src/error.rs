//! Error types for Nvidi VIce Core

use std::fmt;
use thiserror::Error;
use windows::core::Error as WindowsError;

#[derive(Error, Debug)]
pub enum CoreError {
    #[error("D3D12 device creation failed: {0}")]
    DeviceCreation(String),

    #[error("DXGI factory creation failed: {0}")]
    DxgiFactory(String),

    #[error("Adapter enumeration failed: {0}")]
    AdapterEnumeration(String),

    #[error("No suitable NVIDIA RTX adapter found")]
    NoSuitableAdapter,

    #[error("VRAM budget exceeded: requested {requested_mb} MB, available {available_mb} MB")]
    VramBudgetExceeded { requested_mb: u64, available_mb: u64 },

    #[error("Texture creation failed: {0}")]
    TextureCreation(String),

    #[error("Texture upload failed: {0}")]
    TextureUpload(String),

    #[error("Shader compilation failed: {0}")]
    ShaderCompilation(String),

    #[error("Pipeline state object creation failed: {0}")]
    PsoCreation(String),

    #[error("Descriptor heap allocation failed: {0}")]
    DescriptorHeapAllocation(String),

    #[error("Command queue creation failed: {0}")]
    CommandQueueCreation(String),

    #[error("Fence creation failed: {0}")]
    FenceCreation(String),

    #[error("Resource barrier transition failed: {0}")]
    ResourceBarrier(String),

    #[error("Copy texture region failed: {0}")]
    CopyTextureRegion(String),

    #[error("Shader cache warm-up failed: {0}")]
    ShaderWarmup(String),

    #[error("Controller initialization failed: {0}")]
    ControllerInit(String),

    #[error("Controller not found: {0}")]
    ControllerNotFound(String),

    #[error("Game directory not found: {0}")]
    GameNotFound(String),

    #[error("LARP runtime not found at: {0}")]
    LarpNotFound(String),

    #[error("LARP runtime version mismatch: expected {expected}, found {found}")]
    LarpVersionMismatch { expected: String, found: String },

    #[error("GitHub API request failed: {0}")]
    GitHubApi(String),

    #[error("Download failed: {0}")]
    Download(String),

    #[error("Zip extraction failed: {0}")]
    ZipExtraction(String),

    #[error("Configuration error: {0}")]
    Config(String),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("TOML parse error: {0}")]
    Toml(#[from] toml::de::Error),

    #[error("Windows API error: {0}")]
    Windows(#[from] WindowsError),

    #[error("Semver parse error: {0}")]
    Semver(#[from] semver::Error),

    #[error("Image decode error: {0}")]
    Image(#[from] image::ImageError),

    #[error("DDS parse error: {0}")]
    Dds(#[from] ddsfile::Error),

    #[error("Join error: {0}")]
    Join(#[from] tokio::task::JoinError),

    #[error("Channel send error: {0}")]
    ChannelSend(String),

    #[error("Channel receive error: {0}")]
    ChannelRecv(String),

    #[error("Invalid format: {0}")]
    InvalidFormat(String),

    #[error("Not implemented: {0}")]
    NotImplemented(String),
}

pub type CoreResult<T> = Result<T, CoreError>;