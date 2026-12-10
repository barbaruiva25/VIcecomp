//! Gerenciador de perfis de save (multi-runner).
//!
//! Cada perfil é uma pasta com uma cópia dos saves. O usuário pode criar,
//! salvar o estado atual, carregar um perfil, exportar/importar `.zip` e
//! alternar entre os runners (subpastas de `Larp/data`).

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, Clone)]
pub struct ProfileInfo {
    pub name: String,
    pub files: usize,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

pub struct SaveManager {
    pub profiles_dir: PathBuf,
    pub live_dir: PathBuf,
}

impl SaveManager {
    pub fn new(profiles_dir: PathBuf, live_dir: PathBuf) -> Self {
        Self {
            profiles_dir,
            live_dir,
        }
    }

    pub fn ensure_dirs(&self) -> Result<(), String> {
        fs::create_dir_all(&self.profiles_dir)
            .map_err(|e| format!("Não foi possível criar {}: {e}", self.profiles_dir.display()))
    }

    pub fn list_profiles(&self) -> Vec<ProfileInfo> {
        let mut out = Vec::new();
        let Ok(entries) = fs::read_dir(&self.profiles_dir) else {
            return out;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let (files, size) = dir_stats(&path);
            let modified = fs::metadata(&path).and_then(|m| m.modified()).ok();
            out.push(ProfileInfo {
                name,
                files,
                size,
                modified,
            });
        }
        out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        out
    }

    pub fn profile_path(&self, name: &str) -> PathBuf {
        self.profiles_dir.join(sanitize(name))
    }

    pub fn create_profile(&self, name: &str) -> Result<(), String> {
        let name = sanitize(name);
        if name.is_empty() {
            return Err("Informe um nome para o perfil.".to_string());
        }
        let dir = self.profiles_dir.join(&name);
        if dir.exists() {
            return Err(format!("Já existe um perfil chamado \"{name}\"."));
        }
        fs::create_dir_all(&dir)
            .map_err(|e| format!("Não foi possível criar o perfil: {e}"))?;
        Ok(())
    }

    pub fn delete_profile(&self, name: &str) -> Result<(), String> {
        let dir = self.profile_path(name);
        if !dir.exists() {
            return Err("Perfil não encontrado.".to_string());
        }
        fs::remove_dir_all(&dir).map_err(|e| format!("Não foi possível excluir: {e}"))
    }

    /// Copia os saves atuais para o perfil (substitui o conteúdo do perfil).
    pub fn backup_current(&self, name: &str) -> Result<usize, String> {
        let name = sanitize(name);
        if name.is_empty() {
            return Err("Informe um nome para o perfil.".to_string());
        }
        if !self.live_dir.exists() {
            return Err(format!(
                "A pasta de saves do jogo não foi encontrada: {}",
                self.live_dir.display()
            ));
        }
        let dir = self.profiles_dir.join(&name);
        if dir.exists() {
            fs::remove_dir_all(&dir).map_err(|e| format!("Falha ao limpar perfil: {e}"))?;
        }
        fs::create_dir_all(&dir).map_err(|e| format!("Falha ao criar perfil: {e}"))?;
        copy_dir_all(&self.live_dir, &dir)?;
        Ok(dir_stats(&dir).0)
    }

    /// Restaura um perfil para a pasta de saves do jogo.
    /// Antes de sobrescrever, salva o estado atual em `__auto_backup_<ts>`.
    pub fn restore_profile(&self, name: &str) -> Result<(usize, String), String> {
        let dir = self.profile_path(name);
        if !dir.exists() {
            return Err("Perfil não encontrado.".to_string());
        }
        let (files, _) = dir_stats(&dir);
        if files == 0 {
            return Err("Este perfil está vazio.".to_string());
        }
        let backup_name = format!(
            "__auto_backup_{}",
            chrono::Local::now().format("%Y%m%d_%H%M%S")
        );
        let mut auto_note = String::new();
        if self.live_dir.exists() {
            if let Err(e) = self.backup_current(&backup_name) {
                auto_note = format!(" (aviso: backup automático falhou: {e})");
            } else {
                auto_note = format!(" Backup automático criado: {backup_name}.");
            }
        }
        fs::create_dir_all(&self.live_dir)
            .map_err(|e| format!("Falha ao criar pasta de saves: {e}"))?;
        // Limpa os saves atuais e copia o perfil.
        clear_dir(&self.live_dir)?;
        copy_dir_all(&dir, &self.live_dir)?;
        Ok((files, auto_note))
    }

    pub fn export_profile(&self, name: &str, zip_path: &Path) -> Result<usize, String> {
        let dir = self.profile_path(name);
        if !dir.exists() {
            return Err("Perfil não encontrado.".to_string());
        }
        let file = fs::File::create(zip_path)
            .map_err(|e| format!("Não foi possível criar {}: {e}", zip_path.display()))?;
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::FileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let mut count = 0usize;
        for entry in walk_files(&dir) {
            let rel = entry
                .strip_prefix(&dir)
                .map_err(|e| format!("Caminho inválido: {e}"))?;
            let name = rel.to_string_lossy().replace('\\', "/");
            zip.start_file(name, options)
                .map_err(|e| format!("Falha no zip: {e}"))?;
            let mut f = fs::File::open(&entry)
                .map_err(|e| format!("Falha ao abrir {}: {e}", entry.display()))?;
            std::io::copy(&mut f, &mut zip).map_err(|e| format!("Falha ao copiar: {e}"))?;
            count += 1;
        }
        zip.finish().map_err(|e| format!("Falha ao finalizar zip: {e}"))?;
        Ok(count)
    }

    pub fn import_profile(&self, zip_path: &Path) -> Result<String, String> {
        let file = fs::File::open(zip_path)
            .map_err(|e| format!("Não foi possível abrir o zip: {e}"))?;
        let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("Zip inválido: {e}"))?;

        let base = zip_path
            .file_stem()
            .map(|s| sanitize(&s.to_string_lossy()))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "importado".to_string());
        let target = self.unique_profile_dir(&base);
        fs::create_dir_all(&target).map_err(|e| format!("Falha ao criar perfil: {e}"))?;

        for i in 0..archive.len() {
            let mut entry = archive
                .by_index(i)
                .map_err(|e| format!("Falha lendo zip: {e}"))?;
            if entry.is_dir() {
                continue;
            }
            let Some(rel) = entry.enclosed_name() else {
                continue;
            };
            let out = target.join(rel);
            if let Some(parent) = out.parent() {
                fs::create_dir_all(parent).ok();
            }
            let mut f = fs::File::create(&out)
                .map_err(|e| format!("Falha ao extrair {}: {e}", out.display()))?;
            let mut buf = Vec::new();
            entry
                .read_to_end(&mut buf)
                .map_err(|e| format!("Falha lendo entrada: {e}"))?;
            f.write_all(&buf)
                .map_err(|e| format!("Falha gravando {}: {e}", out.display()))?;
        }
        Ok(target
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or(base))
    }

    fn unique_profile_dir(&self, base: &str) -> PathBuf {
        let mut candidate = self.profiles_dir.join(base);
        let mut n = 2;
        while candidate.exists() {
            candidate = self.profiles_dir.join(format!("{base}-{n}"));
            n += 1;
        }
        candidate
    }
}

fn sanitize(name: &str) -> String {
    let cleaned: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect();
    cleaned.trim_matches(['.', ' ']).to_string()
}

pub fn dir_stats(dir: &Path) -> (usize, u64) {
    let mut files = 0usize;
    let mut size = 0u64;
    for entry in walk_files(dir) {
        files += 1;
        if let Ok(m) = fs::metadata(&entry) {
            size += m.len();
        }
    }
    (files, size)
}

fn walk_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(walk_files(&path));
        } else if path.is_file() {
            out.push(path);
        }
    }
    out
}

fn copy_dir_all(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("Falha ao criar {}: {e}", dst.display()))?;
    for entry in fs::read_dir(src).map_err(|e| format!("Falha ao ler {}: {e}", src.display()))? {
        let entry = entry.map_err(|e| format!("Falha ao ler entrada: {e}"))?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_dir_all(&from, &to)?;
        } else if from.is_file() {
            fs::copy(&from, &to)
                .map_err(|e| format!("Falha ao copiar {}: {e}", from.display()))?;
        }
    }
    Ok(())
}

fn clear_dir(dir: &Path) -> Result<(), String> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(dir).map_err(|e| format!("Falha ao ler {}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| format!("Falha ao ler entrada: {e}"))?;
        let path = entry.path();
        if path.is_dir() {
            fs::remove_dir_all(&path)
                .map_err(|e| format!("Falha ao remover {}: {e}", path.display()))?;
        } else {
            fs::remove_file(&path)
                .map_err(|e| format!("Falha ao remover {}: {e}", path.display()))?;
        }
    }
    Ok(())
}
