//! Auto-updater do LARP (larpcity/larp) focado em builds Windows NVIDIA.
//!
//! - Lista releases oficiais e pre-releases.
//! - Escolhe o asset Windows NVIDIA (ignora AMD / Intel Arc / Linux).
//! - Baixa com progresso.
//! - Aplica por cima da instalação atual preservando saves, cache e logs.

use serde::Deserialize;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const DEFAULT_REPO: &str = "larpcity/larp";
const DEFAULT_GIT_API_URL: &str = "https://api.github.com";
const USER_AGENT: &str = "VIcomp-Launcher";

/// Normaliza qualquer entrada (URL completa, URL com fragmento/query,
/// prefixo duplicado `github.com/https://...` ou `owner/repo`) para `owner/repo`.
fn normalize_repo_param(repo: &str) -> String {
    parse_github_releases_url(repo).unwrap_or_else(|_| {
        repo.trim()
            .trim_start_matches('/')
            .trim_end_matches('/')
            .to_string()
    })
}

fn repo_api_url(base_url: &str, repo: &str) -> String {
    repo_api_url_page(base_url, repo, 1, 100)
}

fn repo_api_url_page(base_url: &str, repo: &str, page: u32, per_page: u32) -> String {
    // GitHub: /repos/{owner}/{repo}/releases — sempre com owner/repo já normalizado.
    let base = base_url.trim_end_matches('/');
    let repo = normalize_repo_param(repo);
    format!("{base}/repos/{repo}/releases?per_page={per_page}&page={page}")
}

fn tags_api_url(base_url: &str, repo: &str) -> String {
    tags_api_url_page(base_url, repo, 1, 100)
}

fn tags_api_url_page(base_url: &str, repo: &str, page: u32, per_page: u32) -> String {
    let base = base_url.trim_end_matches('/');
    let repo = normalize_repo_param(repo);
    format!("{base}/repos/{repo}/tags?per_page={per_page}&page={page}")
}

/// Mensagem PT-BR clara para erros HTTP da API do GitHub (404 real vs. rate-limit).
fn http_status_error(status: reqwest::StatusCode, repo_raw: &str) -> String {
    let repo = normalize_repo_param(repo_raw);
    match status.as_u16() {
        404 => format!(
            "Repositório não encontrado (HTTP 404): {repo}. Verifique o link das releases informado."
        ),
        403 | 429 => "Limite de requisições do GitHub atingido (rate-limit). Aguarde alguns minutos e tente novamente.".to_string(),
        _ => format!("Servidor Git respondeu HTTP {status} ao consultar {repo}."),
    }
}

/// Parser único e robusto de `owner/repo` a partir de qualquer entrada válida:
/// URL completa (`https://github.com/owner/repo/releases`), com `#fragment`,
/// `?query`, `/releases/tag/...`, `/releases/latest`, URL raiz do repositório,
/// prefixo duplicado (`github.com/https://github.com/...`) ou apenas `owner/repo`.
pub fn parse_github_releases_url(url: &str) -> Result<String, String> {
    let mut u = url.trim().to_string();
    if u.is_empty() {
        return Err("Informe o link completo das releases no GitHub (ex.: https://github.com/skuza-oss/vodka/releases).".to_string());
    }
    // Remove fragmento (#release-v0.5.4) e query string (?...) antes de analisar.
    if let Some(i) = u.find('#') {
        u.truncate(i);
    }
    if let Some(i) = u.find('?') {
        u.truncate(i);
    }
    let mut rest = u.trim().trim_end_matches('/').to_string();
    if rest.is_empty() {
        return Err("Informe o link completo das releases no GitHub (ex.: https://github.com/skuza-oss/vodka/releases).".to_string());
    }

    // Remove esquema/host repetidamente (cobre URLs duplicadas como
    // "github.com/https://github.com/owner/repo/releases", usando a ÚLTIMA
    // ocorrência de "github.com/").
    for _ in 0..3 {
        let lower = rest.to_lowercase();
        if let Some(pos) = lower.rfind("github.com/") {
            rest = rest[pos + "github.com/".len()..].to_string();
            break;
        }
        if let Some(pos) = lower.find("raw.githubusercontent.com/") {
            rest = rest[pos + "raw.githubusercontent.com/".len()..].to_string();
            break;
        }
        if let Some(pos) = lower.find("://") {
            let after = &rest[pos + 3..];
            match after.find('/') {
                Some(i) => {
                    rest = after[i + 1..].to_string();
                    continue;
                }
                None => break,
            }
        }
        break;
    }
    let rest = rest.trim_start_matches('/').to_string();

    let parts: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
    if parts.len() < 2 {
        return Err("Link inválido. Faltou owner/repo. Ex.: https://github.com/owner/repo/releases".to_string());
    }
    let owner = parts[0];
    let repo = parts[1].trim_end_matches(".git");
    let valid = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
    };
    if !valid(owner) || !valid(repo) {
        return Err("Link inválido. Não foi possível identificar owner/repo. Ex.: https://github.com/owner/repo/releases".to_string());
    }
    Ok(format!("{owner}/{repo}"))
}

/// Normaliza para o link completo de releases do GitHub.
pub fn normalize_releases_url(input: &str) -> Result<(String, String), String> {
    let repo = parse_github_releases_url(input)?;
    Ok((format!("https://github.com/{repo}/releases"), repo))
}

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

/// Retorna o melhor asset Windows da release.
/// Pontuação: FULL (instalação completa) e NVIDIA têm prioridade para o LARP;
/// nomes como `vodka-win64.zip` (sem a palavra "windows") também são aceitos,
/// sem descartar releases válidas de runners como o VODKA.
fn pick_windows_asset(release: &GithubRelease) -> Option<&GithubAsset> {
    fn score(asset: &GithubAsset) -> i32 {
        let n = asset.name.to_lowercase();
        if !n.ends_with(".zip") {
            return -1;
        }
        if n.contains("linux") || n.contains("macos") || n.contains("darwin") {
            return -1;
        }
        let mut s = 0;
        if n.contains("windows") {
            s += 8;
        }
        if n.contains("win64") || n.contains("win-x64") || n.contains("win32-x64") || n.contains("win32-x86") {
            s += 6;
        }
        if n.contains("full") {
            s += 4;
        }
        if n.contains("nvidia") {
            s += 2;
        }
        if n.contains("amd") || n.contains("arc") {
            s -= 4;
        }
        s
    }

    release
        .assets
        .iter()
        .filter(|a| score(a) >= 0)
        .max_by_key(|a| score(a))
}

/// Escolhe o asset de um runner multi-plataforma: prioriza .zip para Windows.
fn pick_runner_asset(release: &GithubRelease) -> Option<&GithubAsset> {
    let zips: Vec<&GithubAsset> = release
        .assets
        .iter()
        .filter(|a| a.name.to_lowercase().ends_with(".zip"))
        .collect();
    zips.iter()
        .find(|a| {
            let n = a.name.to_lowercase();
            n.contains("win64")
                || n.contains("windows")
                || n.contains("win-x64")
                || n.contains("win32-x64")
                || n.contains("win32-x86")
        })
        .copied()
        .or_else(|| {
            zips.iter()
                .find(|a| {
                    let n = a.name.to_lowercase();
                    !n.contains("linux") && !n.contains("macos") && !n.contains("darwin")
                })
                .copied()
        })
        .or_else(|| zips.first().copied())
        .or_else(|| release.assets.first())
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
pub fn fetch_releases(include_prerelease: bool, repo: Option<&str>, base_url: Option<&str>) -> Result<Vec<ReleaseInfo>, String> {
    let repo = repo.unwrap_or(DEFAULT_REPO);
    let base_url = base_url.unwrap_or(DEFAULT_GIT_API_URL);
    let client = http_client()?;
    let resp = client
        .get(repo_api_url(base_url, repo))
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(|e| format!("Falha ao consultar o servidor Git: {e}"))?;

    if !resp.status().is_success() {
        return Err(http_status_error(resp.status(), repo));
    }

    let releases = resp
        .json::<Vec<GithubRelease>>()
        .map_err(|e| format!("Resposta inválida do servidor Git: {e}"))?;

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

/// Lista tags do repositório (útil quando não há releases).
pub fn fetch_tags(repo: Option<&str>, base_url: Option<&str>) -> Result<Vec<String>, String> {
    let repo = repo.unwrap_or(DEFAULT_REPO);
    let base_url = base_url.unwrap_or(DEFAULT_GIT_API_URL);
    let client = http_client()?;
    let resp = client
        .get(tags_api_url(base_url, repo))
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(|e| format!("Falha ao consultar tags do servidor Git: {e}"))?;

    if !resp.status().is_success() {
        return Err(http_status_error(resp.status(), repo));
    }

    #[derive(Deserialize)]
    struct Tag {
        name: String,
    }

    let tags = resp
        .json::<Vec<Tag>>()
        .map_err(|e| format!("Resposta inválida do servidor Git: {e}"))?;

    let mut out: Vec<String> = tags.iter().map(|t| t.name.clone()).collect();
    out.sort_by(|a, b| {
        let av = parse_version(a);
        let bv = parse_version(b);
        bv.cmp(&av)
    });
    Ok(out)
}

/// Escolhe a melhor atualização respeitando o canal (estável/pré-release)
/// e sem sugerir downgrade quando a versão local é uma pre-release mais nova.
pub fn check_best(local: &str, include_prerelease: bool, repo: Option<&str>, base_url: Option<&str>) -> Result<Option<ReleaseInfo>, String> {
    let all = fetch_releases(true, repo, base_url)?;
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

/// Informação de release/tag do runner para UI (inclui tags sem assets).
#[derive(Debug, Clone)]
pub struct RunnerRelease {
    pub tag: String,
    pub name: String,
    pub url: String,
    pub notes: String,
    pub prerelease: bool,
    pub is_tag_only: bool, // true se é apenas uma tag (sem release formal)
    pub asset_name: Option<String>,
    pub download_url: Option<String>,
    pub size: u64,
    pub published_at: Option<String>,
}

impl RunnerRelease {
    pub fn version(&self) -> String {
        self.tag
            .trim()
            .trim_start_matches('\u{feff}')
            .trim_start_matches('v')
            .trim_start_matches('V')
            .to_string()
    }

    pub fn badge(&self) -> &'static str {
        if self.is_tag_only {
            "TAG"
        } else if self.prerelease {
            "PRÉ-RELEASE"
        } else {
            "OFICIAL"
        }
    }

    pub fn size_mb(&self) -> f64 {
        self.size as f64 / (1024.0 * 1024.0)
    }

    pub fn has_asset(&self) -> bool {
        self.download_url.is_some()
    }
}

/// Busca todas as releases, pre-releases e tags de um repositório de runner.
/// Não filtra por plataforma - retorna tudo para o usuário escolher.
pub fn fetch_runner_releases(
    repo: &str,
    base_url: Option<&str>,
) -> Result<Vec<RunnerRelease>, String> {
    let base_url = base_url.unwrap_or(DEFAULT_GIT_API_URL);
    let client = http_client()?;

    let repo_norm = normalize_repo_param(repo);
    let mut all_releases: Vec<RunnerRelease> = Vec::new();

    // Buscar todas as páginas de releases (incluindo pre-releases).
    let mut page = 1u32;
    loop {
        let releases_url = repo_api_url_page(base_url, &repo_norm, page, 100);
        let releases_resp = client
            .get(&releases_url)
            .header("Accept", "application/vnd.github+json")
            .send()
            .map_err(|e| format!("Falha ao consultar releases: {e}"))?;

        if !releases_resp.status().is_success() {
            if page == 1 {
                return Err(http_status_error(releases_resp.status(), &repo_norm));
            }
            break;
        }

        let releases = releases_resp
            .json::<Vec<GithubRelease>>()
            .map_err(|e| format!("Resposta inválida de releases: {e}"))?;
        let count = releases.len();

        for release in releases {
            if release.draft {
                continue;
            }

            let notes = release
                .body
                .clone()
                .unwrap_or_default()
                .lines()
                .filter(|l| !l.trim().is_empty())
                .take(14)
                .collect::<Vec<_>>()
                .join("\n");

            // Pegar o primeiro asset (qualquer plataforma) para download
            let (asset_name, download_url, size) = pick_runner_asset(&release).map_or(
                (None, None, 0),
                |a| (Some(a.name.clone()), Some(a.browser_download_url.clone()), a.size),
            );

            all_releases.push(RunnerRelease {
                tag: release.tag_name.clone(),
                name: release.name.clone().unwrap_or_else(|| release.tag_name.clone()),
                url: release.html_url.clone(),
                notes,
                prerelease: release.prerelease,
                is_tag_only: false,
                asset_name,
                download_url,
                size,
                published_at: None, // GitHub release não tem published_at fácil aqui
            });
        }

        if count < 100 || page >= 10 {
            break;
        }
        page += 1;
    }

    // Buscar tags (para versões sem release formal) — todas as páginas.
    #[derive(Deserialize)]
    struct Tag {
        name: String,
    }
    let mut tag_page = 1u32;
    loop {
        let tags_url = tags_api_url_page(base_url, &repo_norm, tag_page, 100);
        let tags_resp = client
            .get(&tags_url)
            .header("Accept", "application/vnd.github+json")
            .send()
            .map_err(|e| format!("Falha ao consultar tags: {e}"))?;

        if !tags_resp.status().is_success() {
            break;
        }

        let tags = tags_resp
            .json::<Vec<Tag>>()
            .map_err(|e| format!("Resposta inválida de tags: {e}"))?;
        let tag_count = tags.len();

        for tag in tags {
            // Só adicionar tag se não houver release com a mesma tag
            if !all_releases.iter().any(|r| r.tag == tag.name) {
                all_releases.push(RunnerRelease {
                    tag: tag.name.clone(),
                    name: tag.name.clone(),
                    url: format!("https://github.com/{}/releases/tag/{}", repo_norm, tag.name),
                    notes: String::new(),
                    prerelease: false,
                    is_tag_only: true,
                    asset_name: None,
                    download_url: None,
                    size: 0,
                    published_at: None,
                });
            }
        }

        if tag_count < 100 || tag_page >= 5 {
            break;
        }
        tag_page += 1;
    }

    // Ordenar por versão (mais nova primeiro)
    all_releases.sort_by(|a, b| {
        let av = parse_version(&a.tag);
        let bv = parse_version(&b.tag);
        bv.cmp(&av)
    });

    Ok(all_releases)
}

/// Busca uma release específica do runner pela tag.
pub fn fetch_runner_release_by_tag(
    repo: &str,
    tag: &str,
    base_url: Option<&str>,
) -> Result<Option<RunnerRelease>, String> {
    let base_url = base_url.unwrap_or(DEFAULT_GIT_API_URL);
    let client = http_client()?;

    let repo_norm = normalize_repo_param(repo);

    // Tentar buscar como release primeiro
    let release_url = format!("{}/repos/{}/releases/tags/{}", base_url.trim_end_matches('/'), repo_norm, tag);
    let resp = client
        .get(&release_url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(|e| format!("Falha ao consultar release: {e}"))?;

    if resp.status().is_success() {
        let release = resp
            .json::<GithubRelease>()
            .map_err(|e| format!("Resposta inválida de release: {e}"))?;

        let notes = release
            .body
            .clone()
            .unwrap_or_default()
            .lines()
            .filter(|l| !l.trim().is_empty())
            .take(14)
            .collect::<Vec<_>>()
            .join("\n");

        let (asset_name, download_url, size) = pick_runner_asset(&release).map_or(
            (None, None, 0),
            |a| (Some(a.name.clone()), Some(a.browser_download_url.clone()), a.size),
        );

        return Ok(Some(RunnerRelease {
            tag: release.tag_name.clone(),
            name: release.name.clone().unwrap_or_else(|| release.tag_name.clone()),
            url: release.html_url.clone(),
            notes,
            prerelease: release.prerelease,
            is_tag_only: false,
            asset_name,
            download_url,
            size,
            published_at: None,
        }));
    }

    // Se não encontrou como release, verificar se é uma tag
    if resp.status().as_u16() == 404 {
        let tags_url = tags_api_url(base_url, repo);
        let tags_resp = client
            .get(&tags_url)
            .header("Accept", "application/vnd.github+json")
            .send()
            .map_err(|e| format!("Falha ao consultar tags: {e}"))?;

        if tags_resp.status().is_success() {
            #[derive(Deserialize)]
            struct Tag {
                name: String,
            }
            let tags = tags_resp
                .json::<Vec<Tag>>()
                .map_err(|e| format!("Resposta inválida de tags: {e}"))?;

            if tags.iter().any(|t| t.name == tag) {
                return Ok(Some(RunnerRelease {
                    tag: tag.to_string(),
                    name: tag.to_string(),
                    url: format!("https://github.com/{}/releases/tag/{}", repo_norm, tag),
                    notes: String::new(),
                    prerelease: false,
                    is_tag_only: true,
                    asset_name: None,
                    download_url: None,
                    size: 0,
                    published_at: None,
                }));
            }
        }
    }

    Ok(None)
}

/// Baixa e instala uma release específica do runner.
/// Retorna o número de arquivos aplicados.
pub fn install_runner_release(
    release: &RunnerRelease,
    larp_dir: &Path,
    mut on_progress: impl FnMut(f32, String),
) -> Result<usize, String> {
    let download_url = release.download_url.as_ref()
        .ok_or("Esta versão não possui asset para download (apenas tag).")?;

    let tmp = std::env::temp_dir().join(format!(
        "runner_update_{}.zip",
        sanitize_file(&release.tag)
    ));

    // Download com progresso
    on_progress(0.05, format!("Baixando {}...", release.tag));
    download_with_progress(download_url, &tmp, |done, total| {
        let pct = if total > 0 {
            done as f32 / total as f32
        } else {
            0.0
        };
        on_progress(0.05 + pct * 0.8, format!("Baixando {} — {:.0}%", release.tag, pct * 100.0));
    })?;

    // Aplicar atualização
    on_progress(0.9, "Aplicando runner (preservando saves e configurações)...".to_string());
    let applied = apply_update(&tmp, larp_dir)?;

    // Marcar versão instalada
    let _ = std::fs::write(larp_dir.join("version.txt"), release.version());
    let _ = std::fs::remove_file(&tmp);

    on_progress(1.0, format!("Runner {} instalado com sucesso!", release.tag));
    Ok(applied)
}

/// Sanitiza nome de arquivo para uso seguro.
fn sanitize_file(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_aceita_formatos_validos() {
        let casos = [
            ("https://github.com/skuza-oss/vodka/releases", "skuza-oss/vodka"),
            (
                "https://github.com/skuza-oss/vodka/releases#release-v0.5.4",
                "skuza-oss/vodka",
            ),
            (
                "https://github.com/skuza-oss/vodka/releases/tag/v0.5.4",
                "skuza-oss/vodka",
            ),
            (
                "https://github.com/skuza-oss/vodka/releases/latest",
                "skuza-oss/vodka",
            ),
            ("https://github.com/skuza-oss/vodka", "skuza-oss/vodka"),
            ("skuza-oss/vodka", "skuza-oss/vodka"),
            (
                "https://github.com/skuza-oss/vodka/releases?per_page=30",
                "skuza-oss/vodka",
            ),
            // Prefixo duplicado (bug original do 404):
            (
                "github.com/https://github.com/skuza-oss/vodka/releases",
                "skuza-oss/vodka",
            ),
            (
                "https://github.com/https://github.com/skuza-oss/vodka/releases",
                "skuza-oss/vodka",
            ),
        ];
        for (entrada, esperado) in casos {
            assert_eq!(
                parse_github_releases_url(entrada).unwrap(),
                esperado,
                "entrada: {entrada}"
            );
        }
    }

    #[test]
    fn parse_rejeita_entradas_invalidas() {
        for entrada in ["", "   ", "vodka", "https://github.com/", "https://github.com/skuza"] {
            assert!(
                parse_github_releases_url(entrada).is_err(),
                "deveria rejeitar: {entrada:?}"
            );
        }
    }

    #[test]
    fn api_url_usa_owner_repo_normalizado() {
        let url = repo_api_url(
            "https://api.github.com",
            "https://github.com/skuza-oss/vodka/releases#release-v0.5.4",
        );
        assert_eq!(
            url,
            "https://api.github.com/repos/skuza-oss/vodka/releases?per_page=100&page=1"
        );
        let tags = tags_api_url("https://api.github.com", "skuza-oss/vodka");
        assert_eq!(
            tags,
            "https://api.github.com/repos/skuza-oss/vodka/tags?per_page=100&page=1"
        );
    }
}
