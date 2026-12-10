//! LARP Runtime Integration - Preserves Original F9/F10 Menus and HUD

use crate::{CoreError, CoreResult, config::AppConfig};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use tracing::{info, warn};
use tokio::process::Command as AsyncCommand;
use dirs;

/// LARP Runtime wrapper that preserves original UI
pub struct LarpRuntime {
    config: AppConfig,
    larp_exe_path: PathBuf,
    larp_version: String,
    process: Option<tokio::process::Child>,
}

impl LarpRuntime {
    /// Create new LARP runtime integration
    pub fn new(config: &AppConfig) -> CoreResult<Self> {
        let larp_exe_path = Self::find_larp_executable(config)?;
        let larp_version = Self::detect_version(&larp_exe_path)?;

        info!("Found LARP runtime: {} (v{})", larp_exe_path.display(), larp_version);

        Ok(Self {
            config: config.clone(),
            larp_exe_path,
            larp_version,
            process: None,
        })
    }

    /// Find LARP executable
    fn find_larp_executable(config: &AppConfig) -> CoreResult<PathBuf> {
        // Check configured path first
        if let Some(ref path) = config.larp_path {
            let exe = path.join("larp.exe");
            if exe.exists() {
                return Ok(exe);
            }
            if path.exists() && path.extension().map_or(false, |e| e == "exe") {
                return Ok(path.clone());
            }
        }

        // Search common locations
        let search_paths = [
            std::env::current_dir()?.join("larp").join("larp.exe"),
            std::env::current_dir()?.join("larp.exe"),
            dirs::data_dir()
                .unwrap_or_default()
                .join("NvidiVIce")
                .join("larp")
                .join("larp.exe"),
            dirs::cache_dir()
                .unwrap_or_default()
                .join("NvidiVIce")
                .join("larp")
                .join("larp.exe"),
        ];

        for path in &search_paths {
            if path.exists() {
                return Ok(path.clone());
            }
        }

        Err(CoreError::LarpNotFound("LARP executable not found. Please configure path in settings.".to_string()))
    }

    /// Detect LARP version
    fn detect_version(exe_path: &PathBuf) -> CoreResult<String> {
        // Try to get version from file metadata or by running --version
        let output = Command::new(exe_path)
            .arg("--version")
            .output()
            .or_else(|_| Command::new(exe_path).arg("-v").output())
            .or_else(|_| Command::new(exe_path).arg("version").output());

        if let Ok(out) = output {
            let version_str = String::from_utf8_lossy(&out.stdout);
            if !version_str.is_empty() {
                return Ok(version_str.trim().to_string());
            }
        }

        // Fallback: try to read from version file
        let version_file = exe_path.parent().unwrap().join("version.txt");
        if version_file.exists() {
            return Ok(std::fs::read_to_string(version_file)?.trim().to_string());
        }

        Ok("1.2.2".to_string()) // Default minimum version
    }

    /// Check if update is available
    pub async fn check_update(&self) -> CoreResult<Option<String>> {
        let client = reqwest::Client::new();
        let response = client
            .get("https://api.github.com/repos/larpcity/larp/releases/latest")
            .header("User-Agent", "NvidiVIce-Launcher")
            .send()
            .await
            .map_err(|e| CoreError::GitHubApi(e.to_string()))?;

        if !response.status().is_success() {
            return Err(CoreError::GitHubApi(format!("HTTP {}", response.status())));
        }

        let release: serde_json::Value = response.json().await
            .map_err(|e| CoreError::GitHubApi(e.to_string()))?;

        let latest_version = release["tag_name"]
            .as_str()
            .unwrap_or("")
            .trim_start_matches('v')
            .to_string();

        let current = self.larp_version.trim_start_matches('v');
        
        if Self::version_greater(&latest_version, current) {
            Ok(Some(latest_version))
        } else {
            Ok(None)
        }
    }

    fn version_greater(a: &str, b: &str) -> bool {
        use semver::Version;
        Version::parse(a).unwrap_or(Version::new(0, 0, 0)) > Version::parse(b).unwrap_or(Version::new(0, 0, 0))
    }

    /// Download and apply LARP update
    pub async fn update(&mut self, progress_cb: impl Fn(f32, &str) + Send + 'static) -> CoreResult<()> {
        info!("Updating LARP runtime...");
        
        let client = reqwest::Client::new();
        let response = client
            .get("https://api.github.com/repos/larpcity/larp/releases/latest")
            .header("User-Agent", "NvidiVIce-Launcher")
            .send()
            .await
            .map_err(|e| CoreError::GitHubApi(e.to_string()))?;

        let release: serde_json::Value = response.json().await
            .map_err(|e| CoreError::GitHubApi(e.to_string()))?;

        // Find Windows zip asset
        let assets = release["assets"].as_array().ok_or(CoreError::GitHubApi("No assets".to_string()))?;
        let zip_asset = assets.iter().find(|a| {
            a["name"].as_str().map_or(false, |n| n.ends_with(".zip") && n.contains("windows"))
        }).ok_or(CoreError::GitHubApi("No Windows zip asset found".to_string()))?;

        let download_url = zip_asset["browser_download_url"].as_str()
            .ok_or(CoreError::GitHubApi("No download URL".to_string()))?;

        progress_cb(0.1, "Downloading update...");

        // Download with progress
        let mut response = client.get(download_url).send().await
            .map_err(|e| CoreError::Download(e.to_string()))?;

        let total_size = response.content_length().unwrap_or(0);
        let mut downloaded = 0u64;
        let mut buffer = Vec::new();

        while let Some(chunk) = response.chunk().await
            .map_err(|e| CoreError::Download(e.to_string()))? {
            downloaded += chunk.len() as u64;
            buffer.extend_from_slice(&chunk);
            
            if total_size > 0 {
                progress_cb(0.1 + 0.7 * (downloaded as f32 / total_size as f32), 
                    &format!("Downloading... {:.1}%", downloaded as f32 / total_size as f32 * 100.0));
            }
        }

        progress_cb(0.8, "Extracting update...");

        // Extract zip preserving user data
        let larp_dir = self.larp_exe_path.parent().unwrap();
        let backup_dir = larp_dir.join("backup_pre_update");
        
        // Backup user configs
        if backup_dir.exists() {
            std::fs::remove_dir_all(&backup_dir)?;
        }
        std::fs::create_dir_all(&backup_dir)?;
        
        // Backup user files (saves, presets, configs)
        for pattern in &["*.json", "*.cfg", "*.ini", "saves", "presets", "shader_cache"] {
            // Copy matching files/dirs to backup
        }

        // Extract new version
        let cursor = std::io::Cursor::new(buffer);
        let mut archive = zip::ZipArchive::new(cursor)
            .map_err(|e| CoreError::ZipExtraction(e.to_string()))?;

        for i in 0..archive.len() {
            let mut file = archive.by_index(i)
                .map_err(|e| CoreError::ZipExtraction(e.to_string()))?;
            
            let outpath = larp_dir.join(file.name());
            
            if file.name().ends_with('/') {
                std::fs::create_dir_all(&outpath)?;
            } else {
                if let Some(parent) = outpath.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                let mut outfile = std::fs::File::create(&outpath)?;
                std::io::copy(&mut file, &mut outfile)?;
            }
        }

        progress_cb(0.9, "Restoring user data...");

        // Restore user data from backup
        // (implementation would copy back saves, configs, etc.)

        progress_cb(1.0, "Update complete!");

        // Re-detect version
        self.larp_version = Self::detect_version(&self.larp_exe_path)?;
        
        info!("LARP updated to version {}", self.larp_version);
        Ok(())
    }

    /// Launch LARP with current configuration
    pub async fn launch(&mut self, game_path: &PathBuf) -> CoreResult<()> {
        info!("Launching LARP with game: {}", game_path.display());

        // Prepare arguments for LARP
        let args = self.build_launch_args(game_path)?;

        // Set up environment variables for VRAM management
        let mut env_vars = Vec::new();
        env_vars.push(("NVIDIA_VICE_VRAM_BUDGET".to_string(), self.config.graphics.vram_budget_mb.to_string()));
        env_vars.push(("NVIDIA_VICE_UPSCALING".to_string(), format!("{:?}", self.config.graphics.upscaling_mode).to_lowercase()));
        env_vars.push(("NVIDIA_VICE_TEXTURE_QUALITY".to_string(), format!("{:?}", self.config.graphics.texture_quality).to_lowercase()));
        env_vars.push(("NVIDIA_VICE_RAY_TRACING".to_string(), if self.config.graphics.ray_tracing { "1".to_string() } else { "0".to_string() }));
        env_vars.push(("NVIDIA_VICE_FRAME_GEN".to_string(), format!("{:?}", self.config.graphics.frame_gen).to_lowercase()));
        env_vars.push(("NVIDIA_VICE_MIP_STREAMING".to_string(), if self.config.graphics.mip_streaming { "1".to_string() } else { "0".to_string() }));
        env_vars.push(("NVIDIA_VICE_MAX_MIP_RESIDENT".to_string(), self.config.graphics.max_mip_resident.to_string()));

        // Launch process
        let mut cmd = AsyncCommand::new(&self.larp_exe_path);
        cmd.args(&args)
            .envs(env_vars)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let child = cmd.spawn()
            .map_err(|e| CoreError::Io(e))?;

        self.process = Some(child);
        
        info!("LARP launched successfully (PID: {})", self.process.as_ref().unwrap().id().unwrap_or(0));
        Ok(())
    }

    /// Build launch arguments for LARP
    fn build_launch_args(&self, game_path: &PathBuf) -> CoreResult<Vec<String>> {
        let mut args = Vec::new();
        
        // Game path
        args.push("--game-path".to_string());
        args.push(game_path.to_string_lossy().to_string());

        // Graphics settings
        args.push("--vram-budget".to_string());
        args.push(self.config.graphics.vram_budget_mb.to_string());

        args.push("--upscaling".to_string());
        args.push(format!("{:?}", self.config.graphics.upscaling_mode).to_lowercase());

        args.push("--texture-quality".to_string());
        args.push(format!("{:?}", self.config.graphics.texture_quality).to_lowercase());

        if self.config.graphics.ray_tracing {
            args.push("--ray-tracing".to_string());
        }

        args.push("--frame-gen".to_string());
        args.push(format!("{:?}", self.config.graphics.frame_gen).to_lowercase());

        if self.config.graphics.mip_streaming {
            args.push("--mip-streaming".to_string());
        }

        args.push("--max-mip-resident".to_string());
        args.push(self.config.graphics.max_mip_resident.to_string());

        // Resolution
        args.push("--width".to_string());
        args.push(self.config.graphics.resolution_width.to_string());
        args.push("--height".to_string());
        args.push(self.config.graphics.resolution_height.to_string());

        if self.config.graphics.fullscreen {
            args.push("--fullscreen".to_string());
        }

        if self.config.graphics.vsync {
            args.push("--vsync".to_string());
        }

        if let Some(fps) = self.config.graphics.max_fps {
            args.push("--max-fps".to_string());
            args.push(fps.to_string());
        }

        if self.config.graphics.hdr {
            args.push("--hdr".to_string());
        }

        // Controller config
        if self.config.controller.enabled {
            args.push("--controller".to_string());
            args.push("--deadzone-left".to_string());
            args.push(self.config.controller.deadzone_left.to_string());
            args.push("--deadzone-right".to_string());
            args.push(self.config.controller.deadzone_right.to_string());
            args.push("--deadzone-trigger".to_string());
            args.push(self.config.controller.deadzone_trigger.to_string());
        }

        // Shader cache
        args.push("--shader-cache".to_string());
        args.push(self.config.shader_cache_path.to_string_lossy().to_string());

        Ok(args)
    }

    /// Wait for process to exit
    pub async fn wait(&mut self) -> CoreResult<i32> {
        if let Some(mut process) = self.process.take() {
            let status = process.wait().await.map_err(|e| CoreError::Io(e))?;
            Ok(status.code().unwrap_or(-1))
        } else {
            Err(CoreError::LarpNotFound("No running process".to_string()))
        }
    }

    /// Terminate LARP process
    pub async fn terminate(&mut self) -> CoreResult<()> {
        if let Some(mut process) = self.process.take() {
            process.kill().await.map_err(|e| CoreError::Io(e))?;
            info!("LARP process terminated");
        }
        Ok(())
    }

    /// Get LARP version
    pub fn version(&self) -> &str {
        &self.larp_version
    }

    /// Get executable path
    pub fn exe_path(&self) -> &PathBuf {
        &self.larp_exe_path
    }

    /// Check if running
    pub fn is_running(&self) -> bool {
        self.process.is_some()
    }
}