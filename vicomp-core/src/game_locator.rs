//! Game Directory Locator and LARP Binary Preparation

use crate::{CoreError, CoreResult, config::AppConfig};
use std::path::{Path, PathBuf};
use std::fs;
use tracing::{info, warn, debug};

/// Game directory locator for Scarlett/XVC/unpacked formats
pub struct GameLocator {
    config: AppConfig,
}

impl GameLocator {
    pub fn new(config: &AppConfig) -> Self {
        Self {
            config: config.clone(),
        }
    }

    /// Auto-detect game directory
    pub fn auto_detect(&self) -> CoreResult<Option<PathBuf>> {
        // Common installation paths
        let search_paths = self.get_search_paths();
        
        for path in search_paths {
            if self.is_valid_game_directory(&path) {
                info!("Auto-detected game directory: {}", path.display());
                return Ok(Some(path));
            }
        }

        // Check configured path
        if let Some(ref configured) = self.config.game_path {
            if self.is_valid_game_directory(configured) {
                return Ok(Some(configured.clone()));
            }
        }

        Ok(None)
    }

    /// Get platform-specific search paths
    fn get_search_paths(&self) -> Vec<PathBuf> {
        let mut paths = Vec::new();

        // Windows standard locations
        if let Ok(program_files) = std::env::var("ProgramFiles") {
            paths.push(PathBuf::from(&program_files).join("GameTitle"));
            paths.push(PathBuf::from(program_files).join("ScarlettGame"));
        }

        if let Ok(program_files_x86) = std::env::var("ProgramFiles(x86)") {
            paths.push(PathBuf::from(&program_files_x86).join("GameTitle"));
            paths.push(PathBuf::from(program_files_x86).join("ScarlettGame"));
        }

        // Steam library
        if let Ok(steam_path) = Self::find_steam_library() {
            paths.push(steam_path.join("steamapps").join("common").join("GameTitle"));
        }

        // Epic Games
        if let Ok(epic_path) = std::env::var("EPIC_GAMES_PATH") {
            paths.push(PathBuf::from(epic_path).join("GameTitle"));
        }

        // Xbox Game Pass / Microsoft Store
        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            paths.push(PathBuf::from(local_app_data).join("Packages").join("GameTitle"));
        }

        // Current directory
        paths.push(std::env::current_dir().unwrap_or_default().join("game"));

        paths
    }

    fn find_steam_library() -> CoreResult<PathBuf> {
        // Check default Steam location
        let default = PathBuf::from("C:\\Program Files (x86)\\Steam");
        if default.exists() {
            return Ok(default);
        }

        // Check registry for Steam path (simplified - use winreg if needed)
        #[cfg(windows)]
        {
            // Try common Steam install paths
            let common_paths = [
                "C:\\Program Files\\Steam",
                "C:\\Steam",
                "D:\\Steam",
                "E:\\Steam",
            ];
            for path in &common_paths {
                let p = PathBuf::from(path);
                if p.exists() {
                    return Ok(p);
                }
            }
        }

        Err(CoreError::GameNotFound("Steam not found".to_string()))
    }

    /// Validate game directory structure
    pub fn is_valid_game_directory(&self, path: &Path) -> bool {
        if !path.exists() || !path.is_dir() {
            return false;
        }

        // Check for common game directory markers
        let markers = [
            "game.exe",
            "Game.exe",
            "launcher.exe",
            "Launcher.exe",
            "data.pak",
            "Data.pak",
            "assets",
            "Assets",
            "content",
            "Content",
            "xvc",
            "XVC",
            "scarlett",
            "Scarlett",
        ];

        for marker in &markers {
            if path.join(marker).exists() {
                return true;
            }
        }

        // Check subdirectories
        if let Ok(entries) = fs::read_dir(path) {
            for entry in entries.flatten() {
                if entry.path().is_dir() {
                    let name = entry.file_name().to_string_lossy().to_lowercase();
                    if name.contains("data") || name.contains("content") || name.contains("asset") {
                        return true;
                    }
                }
            }
        }

        false
    }

    /// Set game path manually
    pub fn set_game_path(&mut self, path: PathBuf) -> CoreResult<()> {
        if self.is_valid_game_directory(&path) {
            self.config.game_path = Some(path.clone());
            info!("Game path set to: {}", path.display());
            Ok(())
        } else {
            Err(CoreError::GameNotFound(format!("Invalid game directory: {}", path.display())))
        }
    }

    /// Get game path
    pub fn get_game_path(&self) -> Option<&PathBuf> {
        self.config.game_path.as_ref()
    }

    /// Prepare game for LARP runtime (extract, convert, etc.)
    pub fn prepare_for_larp(&self, game_path: &Path, output_path: &Path) -> CoreResult<()> {
        info!("Preparing game for LARP runtime: {} -> {}", game_path.display(), output_path.display());
        
        fs::create_dir_all(output_path)?;

        // Copy necessary files
        self.copy_game_assets(game_path, output_path)?;

        // Generate LARP config
        self.generate_larp_config(output_path)?;

        info!("Game preparation complete");
        Ok(())
    }

    /// Copy game assets to LARP directory
    fn copy_game_assets(&self, src: &Path, dst: &Path) -> CoreResult<()> {
        // Copy data files
        let data_dirs = ["data", "Data", "assets", "Assets", "content", "Content"];
        
        for dir_name in &data_dirs {
            let src_dir = src.join(dir_name);
            if src_dir.exists() {
                let dst_dir = dst.join(dir_name);
                Self::copy_dir_recursive(&src_dir, &dst_dir)?;
            }
        }

        // Copy executables if needed
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_file() {
                let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
                if matches!(ext, "exe" | "dll" | "pak" | "idx" | "dat") {
                    fs::copy(&path, dst.join(path.file_name().unwrap()))?;
                }
            }
        }

        Ok(())
    }

    fn copy_dir_recursive(src: &Path, dst: &Path) -> CoreResult<()> {
        fs::create_dir_all(dst)?;
        
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            let src_path = entry.path();
            let dst_path = dst.join(entry.file_name());
            
            if src_path.is_dir() {
                Self::copy_dir_recursive(&src_path, &dst_path)?;
            } else {
                fs::copy(&src_path, &dst_path)?;
            }
        }
        
        Ok(())
    }

    /// Generate LARP configuration file
    fn generate_larp_config(&self, output_path: &Path) -> CoreResult<()> {
        let config = serde_json::json!({
            "game_path": output_path.to_string_lossy(),
            "graphics": self.config.graphics,
            "controller": self.config.controller,
        });

        let config_path = output_path.join("larp_config.json");
        fs::write(config_path, serde_json::to_string_pretty(&config)?)?;
        
        Ok(())
    }
}