//! VIcomp Radio Overlay — companheiro in-game das rádios personalizadas (tecla F1).
//!
//! Processo separado iniciado pelo VIcomp ao abrir o jogo: janela Win32
//! camada sobre a janela do jogo, alternada com F1, que lista as estações de
//! `custom-radios\`, mostra ícone/nome/música atual e toca os arquivos de
//! áudio via MCI (winmm). Encerra sozinho quando a janela do jogo some.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{BOOL, COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, LoadLibraryW};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

// ---------------------------------------------------------------------------
// Estado global
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct Station {
    name: String,
    tracks: Vec<PathBuf>,
    icon_bitmap: isize, // HBITMAP como isize (0 = sem ícone)
}

struct OverlayState {
    stations: Vec<Station>,
    cur_station: usize,
    cur_track: usize,
    playing: bool,
    visible: bool,
    volume: u32, // 0..=1000 (MCI)
    mci: usize,  // endereço de mciSendStringW (0 = indisponível)
}

impl OverlayState {
    fn current_track(&self) -> Option<PathBuf> {
        self.stations
            .get(self.cur_station)
            .and_then(|s| s.tracks.get(self.cur_track))
            .cloned()
    }
    fn current_name(&self) -> String {
        self.cur_track
            .min(usize::MAX)
            .to_string();
        self.current_track()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
            .unwrap_or_default()
    }
}

static STATE: OnceLock<Mutex<OverlayState>> = OnceLock::new();

fn state() -> &'static Mutex<OverlayState> {
    STATE.get_or_init(|| {
        Mutex::new(OverlayState {
            stations: Vec::new(),
            cur_station: 0,
            cur_track: 0,
            playing: false,
            visible: true,
            volume: 700,
            mci: 0,
        })
    })
}

// ---------------------------------------------------------------------------
// Utilidades Win32
// ---------------------------------------------------------------------------

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn pcw(s: &str) -> PCWSTR {
    // O chamador mantém o Vec vivo durante a chamada.
    PCWSTR::from_raw(s.as_ptr() as *const u16)
}

type MciFn = unsafe extern "system" fn(PCWSTR, *mut u16, u32, usize) -> u32;

fn mci_send(state_addr: usize, cmd: &str) -> String {
    if state_addr == 0 {
        return String::new();
    }
    let func: MciFn = unsafe { std::mem::transmute(state_addr) };
    let cmd_w = wide(cmd);
    let mut buf = vec![0u16; 512];
    let rc = unsafe {
        func(
            PCWSTR::from_raw(cmd_w.as_ptr()),
            buf.as_mut_ptr(),
            buf.len() as u32,
            0,
        )
    };
    if rc != 0 {
        return String::new();
    }
    let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

fn mci_load() -> usize {
    unsafe {
        let name = wide("winmm.dll");
        let Ok(module) = LoadLibraryW(PCWSTR::from_raw(name.as_ptr())) else {
            return 0;
        };
        let proc_name = b"mciSendStringW\0";
        let proc = windows::Win32::System::LibraryLoader::GetProcAddress(
            module,
            windows::core::PCSTR(proc_name.as_ptr()),
        );
        proc.map(|f| f as usize).unwrap_or(0)
    }
}

fn key_pressed(vk: i32) -> bool {
    unsafe { GetAsyncKeyState(vk) as u16 & 1 != 0 }
}

// ---------------------------------------------------------------------------
// Janela do jogo (alvo)
// ---------------------------------------------------------------------------

struct EnumCtx {
    wanted_exe: String,
    found: HWND,
}

extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    unsafe {
        let ctx = &mut *(lparam.0 as *mut EnumCtx);
        if !ctx.found.is_invalid() {
            return BOOL(0);
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return BOOL(1);
        }
        if IsWindowVisible(hwnd) == BOOL(0) {
            return BOOL(1);
        }
        let Ok(handle) = windows::Win32::System::Threading::OpenProcess(
            windows::Win32::System::Threading::PROCESS_QUERY_LIMITED_INFORMATION,
            BOOL(0),
            pid,
        ) else {
            return BOOL(1);
        };
        let mut buf = vec![0u16; 512];
        let mut len = buf.len() as u32;
        let ok = windows::Win32::System::Threading::QueryFullProcessImageNameW(
            handle,
            windows::Win32::System::Threading::PROCESS_NAME_FORMAT(0),
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = windows::Win32::Foundation::CloseHandle(handle);
        if ok.is_err() {
            return BOOL(1);
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        let file = Path::new(&path)
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if file == ctx.wanted_exe {
            ctx.found = hwnd;
            return BOOL(0);
        }
        BOOL(1)
    }
}

fn find_target_window(wanted_exe: &str) -> HWND {
    let mut ctx = EnumCtx {
        wanted_exe: wanted_exe.to_lowercase(),
        found: HWND::default(),
    };
    unsafe {
        let _ = EnumWindows(
            Some(enum_cb),
            LPARAM(&mut ctx as *mut EnumCtx as isize),
        );
    }
    ctx.found
}

// ---------------------------------------------------------------------------
// Ícones (DIB 96x96 composto sobre fundo escuro)
// ---------------------------------------------------------------------------

fn make_icon_bitmap(path: &Path) -> isize {
    let Ok(img) = image::open(path) else {
        return 0;
    };
    let small = img.resize_exact(96, 96, image::imageops::FilterType::Lanczos3);
    let rgba = small.to_rgba8();
    let (w, h) = (rgba.width() as i32, rgba.height() as i32);
    unsafe {
        let screen_dc = GetDC(HWND::default());
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = w;
        bmi.bmiHeader.biHeight = -h;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB.0;
        let mut bits: *mut c_void = std::ptr::null_mut();
        let bmp = CreateDIBSection(
            screen_dc,
            &bmi,
            DIB_RGB_COLORS,
            &mut bits,
            None,
            0,
        );
        ReleaseDC(HWND::default(), screen_dc);
        let Ok(bmp) = bmp else {
            return 0;
        };
        if bits.is_null() {
            return 0;
        }
        let dst = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
        let src = rgba.as_raw();
        for i in 0..(w * h) as usize {
            let a = src[i * 4 + 3] as u32;
            let inv = 255 - a;
            dst[i * 4] = ((src[i * 4 + 2] as u32 * a + 26 * inv) / 255) as u8; // B
            dst[i * 4 + 1] = ((src[i * 4 + 1] as u32 * a + 26 * inv) / 255) as u8; // G
            dst[i * 4 + 2] = ((src[i * 4] as u32 * a + 34 * inv) / 255) as u8; // R
            dst[i * 4 + 3] = 255;
        }
        bmp.0 as isize
    }
}

fn is_audio(path: &Path) -> bool {
    path.extension()
        .map(|e| {
            matches!(
                e.to_string_lossy().to_lowercase().as_str(),
                "mp3" | "wav" | "ogg" | "flac" | "m4a" | "aac" | "wma"
            )
        })
        .unwrap_or(false)
}

fn scan_stations(dirs: &[PathBuf]) -> Vec<Station> {
    let mut stations: Vec<Station> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        let mut subs: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        subs.sort();
        for sub in subs {
            let name = sub
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if name.is_empty() || seen.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
                continue;
            }
            let mut tracks: Vec<PathBuf> = Vec::new();
            if let Ok(es) = std::fs::read_dir(&sub) {
                for e in es.flatten() {
                    let p = e.path();
                    if p.is_file() && is_audio(&p) {
                        tracks.push(p);
                    }
                }
            }
            tracks.sort();
            if tracks.is_empty() {
                continue;
            }
            seen.push(name.clone());
            let mut icon_bitmap = 0isize;
            for cand in ["icon.png", "logo.png", "icon.jpg", "cover.png", "station.png"] {
                let p = sub.join(cand);
                if p.exists() {
                    icon_bitmap = make_icon_bitmap(&p);
                    break;
                }
            }
            stations.push(Station {
                name,
                tracks,
                icon_bitmap,
            });
        }
    }
    stations
}

// ---------------------------------------------------------------------------
// Áudio (MCI)
// ---------------------------------------------------------------------------

fn stop_audio(st: &OverlayState) {
    let _ = mci_send(st.mci, "stop vicradio");
    let _ = mci_send(st.mci, "close vicradio");
}

fn play_current(st: &mut OverlayState) {
    stop_audio(st);
    let Some(track) = st.current_track() else {
        st.playing = false;
        return;
    };
    let cmd = format!("open \"{}\" alias vicradio", track.display());
    let resp = mci_send(st.mci, &cmd);
    let _ = resp;
    let _ = mci_send(
        st.mci,
        &format!("setaudio vicradio volume to {}", st.volume),
    );
    let _ = mci_send(st.mci, "play vicradio");
    st.playing = true;
}

fn next_track(st: &mut OverlayState, forward: bool) {
    let Some(station) = st.stations.get(st.cur_station) else {
        return;
    };
    if station.tracks.is_empty() {
        return;
    }
    let n = station.tracks.len();
    st.cur_track = if forward {
        (st.cur_track + 1) % n
    } else if st.cur_track == 0 {
        n - 1
    } else {
        st.cur_track - 1
    };
    play_current(st);
}

fn switch_station(st: &mut OverlayState, forward: bool) {
    if st.stations.is_empty() {
        return;
    }
    let n = st.stations.len();
    st.cur_station = if forward {
        (st.cur_station + 1) % n
    } else if st.cur_station == 0 {
        n - 1
    } else {
        st.cur_station - 1
    };
    st.cur_track = 0;
    play_current(st);
}

// ---------------------------------------------------------------------------
// Janela do overlay
// ---------------------------------------------------------------------------

const OVERLAY_W: i32 = 640;
const OVERLAY_H: i32 = 176;

extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                if !hdc.is_invalid() {
                    paint(hdc);
                    EndPaint(hwnd, &ps);
                }
            }
            WM_DESTROY => {
                PostQuitMessage(0);
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

fn paint(hdc: HDC) {
    unsafe {
        let bg = CreateSolidBrush(COLORREF(0x000E0A08));
        let full = RECT {
            left: 0,
            top: 0,
            right: OVERLAY_W,
            bottom: OVERLAY_H,
        };
        FillRect(hdc, &full, bg);
        let _ = DeleteObject(HGDIOBJ(bg.0));

        let st = state().lock().unwrap();
        let station_name = st
            .stations
            .get(st.cur_station)
            .map(|s| s.name.clone())
            .unwrap_or_else(|| "Nenhuma rádio sincronizada".to_string());
        let track_name = st.current_name();
        let icon_bitmap = st
            .stations
            .get(st.cur_station)
            .map(|s| s.icon_bitmap)
            .unwrap_or(0);
        let playing = st.playing;
        let volume_pct = st.volume / 10;

        // Ícone (ou bloco com iniciais).
        if icon_bitmap != 0 {
            let mem = CreateCompatibleDC(hdc);
            if !mem.is_invalid() {
                let bmp = HGDIOBJ(icon_bitmap as *mut c_void);
                let old = SelectObject(mem, bmp);
                let _ = BitBlt(hdc, 16, 16, 96, 96, mem, 0, 0, SRCCOPY);
                let _ = SelectObject(mem, old);
                let _ = DeleteDC(mem);
            }
        } else {
            let tile = CreateSolidBrush(COLORREF(0x00852AFF));
            let r = RECT {
                left: 16,
                top: 16,
                right: 112,
                bottom: 112,
            };
            FillRect(hdc, &r, tile);
            let _ = DeleteObject(HGDIOBJ(tile.0));
            let mut font = CreateFontW(
                36,
                0,
                0,
                0,
                700,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                pcw("Segoe UI\0"),
            );
            if font.is_invalid() {
                font = CreateFontW(
                    36,
                    0,
                    0,
                    0,
                    700,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    pcw("Arial\0"),
                );
            }
            let old = SelectObject(hdc, HGDIOBJ(font.0));
            SetBkMode(hdc, TRANSPARENT);
            SetTextColor(hdc, COLORREF(0x00FFFFFF));
            let initials: String = station_name
                .split_whitespace()
                .take(2)
                .filter_map(|w| w.chars().next())
                .collect::<String>()
                .to_uppercase();
            let text = wide(&initials);
            let _ = TextOutW(hdc, 52, 48, &text[..text.len() - 1]);
            let _ = SelectObject(hdc, old);
            let _ = DeleteObject(HGDIOBJ(font.0));
        }

        SetBkMode(hdc, TRANSPARENT);
        // Nome da estação.
        let mut font_title = CreateFontW(
            30,
            0,
            0,
            0,
            700,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            pcw("Segoe UI\0"),
        );
        if font_title.is_invalid() {
            font_title = CreateFontW(
                30,
                0,
                0,
                0,
                700,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                pcw("Arial\0"),
            );
        }
        let old = SelectObject(hdc, HGDIOBJ(font_title.0));
        SetTextColor(hdc, COLORREF(0x00F0F0FF));
        let t = wide(&station_name);
        let _ = TextOutW(hdc, 128, 20, &t[..t.len() - 1]);
        let _ = SelectObject(hdc, old);
        let _ = DeleteObject(HGDIOBJ(font_title.0));

        // Música atual + estado.
        let mut font = CreateFontW(
            19,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            pcw("Segoe UI\0"),
        );
        if font.is_invalid() {
            font = CreateFontW(
                19,
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                pcw("Arial\0"),
            );
        }
        let old = SelectObject(hdc, HGDIOBJ(font.0));
        SetTextColor(hdc, COLORREF(0x00D8D8E8));
        let track_disp = if track_name.is_empty() {
            "—".to_string()
        } else if track_name.len() > 46 {
            format!("{}…", &track_name[..46])
        } else {
            track_name.clone()
        };
        let t = wide(&format!("♪ {track_disp}"));
        let _ = TextOutW(hdc, 128, 64, &t[..t.len() - 1]);
        SetTextColor(
            hdc,
            if playing {
                COLORREF(0x00C8FF00) // verde (BGR)
            } else {
                COLORREF(0x00909090)
            },
        );
        let state_line = format!(
            "{}  •  Vol {}%",
            if playing { "● LIGADA" } else { "○ DESLIGADA" },
            volume_pct
        );
        let t = wide(&state_line);
        let _ = TextOutW(hdc, 128, 96, &t[..t.len() - 1]);
        SetTextColor(hdc, COLORREF(0x00A8A8B8));
        let hint = wide("F1 fechar • [ ] estação • PgUp/PgDn faixa • F6 pausar • +/- volume");
        let _ = TextOutW(hdc, 16, 142, &hint[..hint.len() - 1]);
        let _ = SelectObject(hdc, old);
        let _ = DeleteObject(HGDIOBJ(font.0));
    }
}

// ---------------------------------------------------------------------------
// Main
// ---------------------------------------------------------------------------

fn arg_value(args: &[String], key: &str) -> Option<String> {
    args.windows(2)
        .find(|w| w[0] == key)
        .map(|w| w[1].clone())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let process_name = arg_value(&args, "--process").unwrap_or_else(|| "game_scarlett_master.exe".to_string());
    let mut station_dirs: Vec<PathBuf> = Vec::new();
    if let Some(d) = arg_value(&args, "--stations") {
        station_dirs.push(PathBuf::from(d));
    }
    if let Some(d) = arg_value(&args, "--alt-stations") {
        station_dirs.push(PathBuf::from(d));
    }
    if station_dirs.is_empty() {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                station_dirs.push(dir.join("custom-radios"));
            }
        }
    }

    let stations = scan_stations(&station_dirs);
    {
        let mut st = state().lock().unwrap();
        st.mci = mci_load();
        st.stations = stations;
        st.visible = true;
    }
    // Começa tocando a primeira estação (se houver músicas).
    {
        let mut st = state().lock().unwrap();
        if !st.stations.is_empty() {
            play_current(&mut st);
        }
    }

    unsafe {
        let class_name = wide("VIcompRadioOverlay\0");
        let title = wide("VIcomp Rádios (F1)\0");
        let h_instance = GetModuleHandleW(PCWSTR::null()).unwrap_or_default();
        let wc = WNDCLASSW {
            style: WNDCLASS_STYLES(CS_HREDRAW.0 | CS_VREDRAW.0),
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: HINSTANCE(h_instance.0),
            hIcon: HICON::default(),
            hCursor: HCURSOR::default(),
            hbrBackground: HBRUSH::default(),
            lpszMenuName: PCWSTR::null(),
            lpszClassName: PCWSTR::from_raw(class_name.as_ptr()),
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
            PCWSTR::from_raw(class_name.as_ptr()),
            PCWSTR::from_raw(title.as_ptr()),
            WS_POPUP,
            100,
            32,
            OVERLAY_W,
            OVERLAY_H,
            HWND::default(),
            None,
            HINSTANCE(h_instance.0),
            None,
        );
        let Ok(hwnd) = hwnd else {
            return;
        };
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 218, LWA_ALPHA);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);

        let started = Instant::now();
        let mut ever_found = false;
        let mut missing_since: Option<Instant> = None;
        let mut last_rect = RECT::default();
        let mut play_started_at = Instant::now();

        loop {
            // Mensagens da janela.
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, HWND::default(), 0, 0, PM_REMOVE) == BOOL(1) {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
                if msg.message == WM_QUIT {
                    break;
                }
            }

            // Localiza a janela do jogo e posiciona o overlay.
            let target = find_target_window(&process_name);
            if !target.is_invalid() {
                ever_found = true;
                missing_since = None;
                let mut rect = RECT::default();
                let _ = GetWindowRect(target, &mut rect);
                let x = rect.left + ((rect.right - rect.left - OVERLAY_W) / 2).max(0);
                let y = rect.top + 24;
                if rect != last_rect {
                    last_rect = rect;
                    let _ = SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        x,
                        y,
                        OVERLAY_W,
                        OVERLAY_H,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                }
            } else {
                let _ = ShowWindow(hwnd, SW_HIDE);
                let since = *missing_since.get_or_insert_with(Instant::now);
                if ever_found && since.elapsed() > Duration::from_secs(5) {
                    break;
                }
                if !ever_found && started.elapsed() > Duration::from_secs(60) {
                    break;
                }
            }

            // Teclas (borda de subida via GetAsyncKeyState & 1).
            let mut changed = false;
            {
                let mut st = state().lock().unwrap();
                if key_pressed(VK_F1.0 as i32) {
                    st.visible = !st.visible;
                    changed = true;
                }
                if key_pressed(VK_OEM_6.0 as i32) || key_pressed(0xDD) {
                    switch_station(&mut st, true);
                    st.visible = true;
                    changed = true;
                }
                if key_pressed(VK_OEM_4.0 as i32) || key_pressed(0xDB) {
                    switch_station(&mut st, false);
                    st.visible = true;
                    changed = true;
                }
                if key_pressed(VK_NEXT.0 as i32) {
                    next_track(&mut st, true);
                    changed = true;
                }
                if key_pressed(VK_PRIOR.0 as i32) {
                    next_track(&mut st, false);
                    changed = true;
                }
                if key_pressed(VK_F6.0 as i32) {
                    if st.playing {
                        let _ = mci_send(st.mci, "pause vicradio");
                        st.playing = false;
                    } else {
                        let _ = mci_send(st.mci, "play vicradio");
                        st.playing = true;
                        play_started_at = Instant::now();
                    }
                    changed = true;
                }
                if key_pressed(VK_ADD.0 as i32) || key_pressed(VK_OEM_PLUS.0 as i32) {
                    st.volume = (st.volume + 100).min(1000);
                    let _ = mci_send(
                        st.mci,
                        &format!("setaudio vicradio volume to {}", st.volume),
                    );
                    changed = true;
                }
                if key_pressed(VK_SUBTRACT.0 as i32) || key_pressed(VK_OEM_MINUS.0 as i32) {
                    st.volume = st.volume.saturating_sub(100);
                    let _ = mci_send(
                        st.mci,
                        &format!("setaudio vicradio volume to {}", st.volume),
                    );
                    changed = true;
                }
                // Fim da faixa: modo parado após tocar por um tempo.
                if st.playing && play_started_at.elapsed() > Duration::from_secs(2) {
                    let mode = mci_send(st.mci, "status vicradio mode");
                    if mode.trim().eq_ignore_ascii_case("stopped") {
                        next_track(&mut st, true);
                        play_started_at = Instant::now();
                        changed = true;
                    }
                }
                if changed && st.playing {
                    // play_current já tocou; apenas redesenha abaixo.
                    play_started_at = Instant::now();
                }
            }

            // Visibilidade conforme F1.
            let visible = {
                let st = state().lock().unwrap();
                st.visible
            };
            if visible && !target.is_invalid() {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            } else {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
            if changed {
                let _ = InvalidateRect(hwnd, None, BOOL(1));
            }

            std::thread::sleep(Duration::from_millis(60));
        }

        // Encerra o áudio limpo.
        {
            let st = state().lock().unwrap();
            stop_audio(&st);
        }
        let _ = DestroyWindow(hwnd);
    }
}
