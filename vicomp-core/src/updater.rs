//! Auto-updater do LARP (larpcity/larp) focado em builds Windows NVIDIA.
//!
//! - Lista releases oficiais e pre-releases.
//! - Escolhe o asset Windows NVIDIA (ignora AMD / Intel Arc / Linux).
//! - Baixa com progresso.
//! - Aplica por cima da instalação atual preservando saves, cache e logs.

use serde::Deserialize;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const REPO_API: &str = "https://api.github.com/repos/larpcity/larp/releases?per_page=30";
const USER_AGENT: &str = "NvidiaVIce-Launcher";

#[derive(Debug, Clone, Deserialize)]
pub struct GithubRelease {
    pub tag_name: String,
    pub name: Option<String>,
    pub html_url: String,
    pub body: Option<String>,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub assets: Vec<GithubAsset>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GithubAsset {
    pub name: String,
    pub browser_download_url: String,
    #[serde(default)]
    pub size: u64,
}

/// Release já filtrada e pronta para a UI.
#[derive(Debug, Clone)]
pub struct ReleaseInfo {
    pub tag: String,
    pub name: String,
    pub url: String,
    pub notes: String,
    pub prerelease: bool,
    pub asset_name: String,
    pub download_url: String,
    pub size: u64,
}

impl ReleaseInfo {
    pub fn version(&self) -> String {
        self.tag
            .trim()
            .trim_start_matches('\u{feff}')
            .trim_start_matches('v')
            .trim_start_matches('V')
            .to_string()
    }

    pub fn badge(&self) -> &'static str {
        if self.prerelease {
            "PRÉ-RELEASE"
        } else {
            "OFICIAL"
        }
    }

    pub fn size_mb(&self) -> f64 {
        self.size as f64 / (1024.0 * 1024.0)
    }
}

fn http_client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(std::time::Duration::from_secs(300))
        .build()
        .map_err(|e| format!("Falha ao criar cliente HTTP: {e}"))
}

/// Retorna a release com o asset Windows NVIDIA preferido.
fn pick_windows_asset(release: &GithubRelease) -> Option<&GithubAsset> {
    let is_zip = |a: &&GithubAsset| {
        let n = a.name.to_lowercase();
        n.ends_with(".zip") && n.contains("windows")
    };
    let is_nvidia = |a: &&GithubAsset| {
        let n = a.name.to_lowercase();
        !n.contains("amd") && !n.contains("arc") && !n.contains("linux")
    };

    let candidates: Vec<&GithubAsset> = release
        .assets
        .iter()
        .filter(is_zip)
        .filter(is_nvidia)
        .collect();

    // FULL sobrescreve a instalação inteira; UPDATE só os arquivos alterados.
    candidates
        .iter()
        .find(|a| a.name.to_lowercase().contains("full"))
        .copied()
        .or_else(|| candidates.first().copied())
}

fn release_to_info(release: &GithubRelease) -> Option<ReleaseInfo> {
    let asset = pick_windows_asset(release)?;
    let notes = release
        .body
        .clone()
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .take(14)
        .collect::<Vec<_>>()
        .join("\n");
    Some(ReleaseInfo {
        tag: release.tag_name.clone(),
        name: release.name.clone().unwrap_or_else(|| release.tag_name.clone()),
        url: release.html_url.clone(),
        notes,
        prerelease: release.prerelease,
        asset_name: asset.name.clone(),
        download_url: asset.browser_download_url.clone(),
        size: asset.size,
    })
}

/// Lista de releases (mais nova primeiro) filtrada para Windows NVIDIA.
pub fn fetch_releases(include_prerelease: bool) -> Result<Vec<ReleaseInfo>, String> {
    let client = http_client()?;
    let resp = client
        .get(REPO_API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(|e| format!("Falha ao consultar o GitHub: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("GitHub respondeu HTTP {}", resp.status()));
    }

    let releases = resp
        .json::<Vec<GithubRelease>>()
        .map_err(|e| format!("Resposta inválida do GitHub: {e}"))?;

    let mut out: Vec<ReleaseInfo> = releases
        .iter()
        .filter(|r| !r.draft)
        .filter(|_| true)
        .filter_map(release_to_info)
        .filter(|r| include_prerelease || !r.prerelease)
        .collect();

    // Garante ordenação por versão mesmo que a API mude a ordem.
    out.sort_by(|a, b| {
        let av = parse_version(&a.tag);
        let bv = parse_version(&b.tag);
        bv.cmp(&av)
    });
    Ok(out)
}

fn parse_version(tag: &str) -> Option<semver::Version> {
    let cleaned = tag
        .trim()
        .trim_start_matches('\u{feff}')
        .trim()
        .trim_start_matches('v')
        .trim_start_matches('V');
    if let Ok(v) = semver::Version::parse(cleaned) {
        return Some(v);
    }
    // Fallback: extrai até 3 números (aceita sufixos estranhos).
    let mut nums = Vec::new();
    let mut cur = String::new();
    for ch in cleaned.chars() {
        if ch.is_ascii_digit() {
            cur.push(ch);
        } else if !cur.is_empty() {
            if let Ok(n) = cur.parse::<u64>() {
                nums.push(n);
            }
            cur.clear();
            if nums.len() == 3 {
                break;
            }
        }
    }
    if !cur.is_empty() && nums.len() < 3 {
        if let Ok(n) = cur.parse::<u64>() {
            nums.push(n);
        }
    }
    if nums.len() >= 3 {
        Some(semver::Version::new(nums[0], nums[1], nums[2]))
    } else {
        None
    }
}

/// Compara versões com precedência semver (pre-release < release).
pub fn is_newer(remote: &str, local: &str) -> bool {
    match (parse_version(remote), parse_version(local)) {
        (Some(r), Some(l)) => r > l,
        _ => {
            let r = remote.trim().trim_start_matches('v');
            let l = local.trim().trim_start_matches('v');
            !r.is_empty() && r != l
        }
    }
}

/// Escolhe a melhor atualização respeitando o canal (estável/pré-release)
/// e sem sugerir downgrade quando a versão local é uma pre-release mais nova.
pub fn check_best(local: &str, include_prerelease: bool) -> Result<Option<ReleaseInfo>, String> {
    let all = fetch_releases(true)?;
    let local_ver = parse_version(local);
    let local_is_pre = all
        .iter()
        .any(|r| r.prerelease && versions_equal(&r.tag, local));

    let stable_best = all
        .iter()
        .filter(|r| !r.prerelease)
        .max_by(|a, b| parse_version(&a.tag).cmp(&parse_version(&b.tag)));

    // Local é pre-release mais nova que a última estável: não rebaixar.
    if let (Some(local_v), Some(stable)) = (&local_ver, stable_best) {
        if local_is_pre {
            if let Some(stable_v) = parse_version(&stable.tag) {
                if *local_v > stable_v {
                    if include_prerelease {
                        return Ok(all
                            .iter()
                            .filter(|r| r.prerelease && is_newer(&r.tag, local))
                            .max_by(|a, b| parse_version(&a.tag).cmp(&parse_version(&b.tag)))
                            .cloned());
                    }
                    return Ok(None);
                }
            }
        }
    }

    let candidate = all
        .into_iter()
        .filter(|r| include_prerelease || !r.prerelease)
        .filter(|r| is_newer(&r.tag, local))
        .max_by(|a, b| parse_version(&a.tag).cmp(&parse_version(&b.tag)));

    Ok(candidate)
}

fn versions_equal(a: &str, b: &str) -> bool {
    match (parse_version(a), parse_version(b)) {
        (Some(x), Some(y)) => x == y,
        _ => a.trim().trim_start_matches('v') == b.trim().trim_start_matches('v'),
    }
}

/// Baixa um arquivo mostrando progresso (bytes baixados, total).
pub fn download_with_progress<F>(
    url: &str,
    dest: &Path,
    mut on_progress: F,
) -> Result<(), String>
where
    F: FnMut(u64, u64),
{
    let client = http_client()?;
    let mut resp = client
        .get(url)
        .send()
        .map_err(|e| format!("Download falhou: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Download respondeu HTTP {}", resp.status()));
    }
    let total = resp.content_length().unwrap_or(0);
    let mut file = std::fs::File::create(dest)
        .map_err(|e| format!("Não foi possível criar {}: {e}", dest.display()))?;
    let mut buf = [0u8; 128 * 1024];
    let mut done = 0u64;
    loop {
        let n = resp
            .read(&mut buf)
            .map_err(|e| format!("Erro lendo download: {e}"))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])
            .map_err(|e| format!("Erro gravando arquivo: {e}"))?;
        done += n as u64;
        on_progress(done, total);
    }
    Ok(())
}

/// Pastas/arquivos do usuário que nunca devem ser sobrescritos pela atualização.
const PRESERVE_TOP_DIRS: [&str; 3] = ["data", "cache", "logs"];
const PRESERVE_FILES: [&str; 6] = [
    "controls.ini",
    "options.ini",
    "game-dir.txt",
    "version.txt",
    "nvidia_vice_settings.toml",
    "nvidia8gb_settings.toml",
];

fn is_preserved(rel: &Path) -> bool {
    if let Some(first) = rel.components().next().and_then(|c| c.as_os_str().to_str()) {
        if PRESERVE_TOP_DIRS.iter().any(|d| d.eq_ignore_ascii_case(first)) {
            return true;
        }
    }
    if let Some(name) = rel.file_name().and_then(|n| n.to_str()) {
        if PRESERVE_FILES.iter().any(|f| f.eq_ignore_ascii_case(name)) {
            return true;
        }
    }
    false
}

fn top_level_prefix(archive: &mut zip::ZipArchive<std::fs::File>) -> Option<String> {
    let mut first: Option<String> = None;
    for i in 0..archive.len() {
        let name = match archive.by_index(i) {
            Ok(e) => e.name().replace('\\', "/"),
            Err(_) => continue,
        };
        let comp = name.split('/').next().unwrap_or("");
        if comp.is_empty() {
            continue;
        }
        match &first {
            None => first = Some(comp.to_string()),
            Some(f) if f != comp => return None,
            _ => {}
        }
    }
    // Só remove o prefixo quando ele é a pasta "Larp" do pacote oficial.
    // Um UPDATE pode conter apenas arquivos de uma subpasta (ex.: bin/),
    // e nesse caso o prefixo NÃO deve ser removido.
    first.filter(|f| f.eq_ignore_ascii_case("larp"))
}

/// Extrai e aplica o zip por cima de `larp_dir`, preservando dados do usuário.
/// `launcher_exe` é reiniciado ao final pelo chamador.
pub fn apply_update(zip_path: &Path, larp_dir: &Path) -> Result<usize, String> {
    if !larp_dir.exists() {
        return Err(format!("Pasta do LARP não encontrada: {}", larp_dir.display()));
    }
    let file = std::fs::File::open(zip_path)
        .map_err(|e| format!("Não foi possível abrir o zip: {e}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("Zip inválido: {e}"))?;
    let strip = top_level_prefix(&mut archive);

    let mut applied = 0usize;
    for i in 0..archive.len() {
        let mut entry = match archive.by_index(i) {
            Ok(e) => e,
            Err(_) => continue,
        };
        let raw = entry.name().replace('\\', "/");
        let mut rel = raw.clone();
        if let Some(prefix) = &strip {
            let p = format!("{prefix}/");
            if let Some(stripped) = rel.strip_prefix(&p) {
                rel = stripped.to_string();
            } else if rel == *prefix {
                continue;
            }
        }
        if rel.is_empty() || rel.ends_with('/') {
            continue;
        }
        let rel_path = PathBuf::from(&rel);
        if is_preserved(&rel_path) {
            continue;
        }
        // Não permite path traversal.
        if rel_path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            continue;
        }
        let out = larp_dir.join(&rel_path);
        if let Some(parent) = out.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        match std::fs::File::create(&out) {
            Ok(mut f) => {
                if std::io::copy(&mut entry, &mut f).is_ok() {
                    applied += 1;
                }
            }
            Err(_) => {
                // Arquivo em uso (provavelmente o jogo está aberto).
                return Err(format!(
                    "Não foi possível gravar {} (o jogo/LARP está aberto?). Feche o jogo e tente novamente.",
                    rel
                ));
            }
        }
    }
    Ok(applied)
}

/// Lê a versão instalada a partir de version.txt / BUILD.txt.
pub fn installed_version(larp_dir: &Path) -> Option<String> {
    // Marcador gravado pelo launcher após uma atualização bem-sucedida.
    let vt = larp_dir.join("version.txt");
    if let Ok(text) = std::fs::read_to_string(&vt) {
        let v = text.trim().trim_start_matches('v');
        if !v.is_empty() {
            return Some(v.to_string());
        }
    }
    let build = larp_dir.join("BUILD.txt");
    if let Ok(text) = std::fs::read_to_string(&build) {
        for line in text.lines() {
            let t = line.trim();
            let lower = t.to_lowercase();
            if let Some(pos) = lower.find("larpcity v") {
                let rest = &t[pos + "larpcity v".len()..];
                if let Some(token) = rest.split_whitespace().next() {
                    let token = token.trim_matches(|c: char| c == '-' || c == '—');
                    if !token.is_empty() {
                        return Some(token.to_string());
                    }
                }
            }
            if t.to_lowercase().starts_with("version:") {
                let v = t[8..].trim().trim_start_matches('v');
                if !v.is_empty() {
                    return Some(v.to_string());
                }
            }
        }
    }
    None
}

/// Cria um script PowerShell escondido que espera o launcher fechar,
/// reinicia o launcher e se apaga. Usado após aplicar a atualização.
pub fn schedule_restart(launcher_exe: &Path) -> Result<(), String> {
    let script = std::env::temp_dir().join("nvidia_vice_restart.ps1");
    let exe = launcher_exe.display().to_string().replace('\'', "''");
    let pid = std::process::id();
    let body = format!(
        "Wait-Process -Id {pid} -Timeout 60 -ErrorAction SilentlyContinue\r\nStart-Sleep -Milliseconds 500\r\nStart-Process -FilePath '{exe}'\r\nRemove-Item -Force $PSCommandPath -ErrorAction SilentlyContinue\r\n"
    );
    std::fs::write(&script, body).map_err(|e| format!("Falha ao gravar reinício: {e}"))?;

    let mut cmd = std::process::Command::new("powershell");
    cmd.args([
        "-NoProfile",
        "-WindowStyle",
        "Hidden",
        "-ExecutionPolicy",
        "Bypass",
        "-File",
    ])
    .arg(&script)
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::null())
    .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.spawn()
        .map_err(|e| format!("Falha ao agendar reinício: {e}"))?;
    Ok(())
}

/// Retorna true se `bin/larp.exe` está em execução.
pub fn larp_running(larp_dir: &Path) -> bool {
    let exe = larp_dir.join("bin").join("larp.exe");
    let name = exe.file_name().and_then(|n| n.to_str()).unwrap_or("larp.exe");
    let mut cmd = std::process::Command::new("tasklist");
    cmd.args(["/FI", &format!("IMAGENAME eq {name}"), "/NH"])
        .stdin(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    if let Ok(out) = cmd.output() {
        let text = String::from_utf8_lossy(&out.stdout).to_lowercase();
        return text.contains(&name.to_lowercase());
    }
    false
}
