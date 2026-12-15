//! 桌面集成：系统托盘、关闭到托盘、可配置全局快捷键、迷你悬浮窗、窗口设置。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewUrl, WebviewWindowBuilder,
    Wry,
};

use crate::vault::WindowState;
use crate::Shared;

/// 托盘「退出」置为 true，窗口关闭事件据此区分「关闭到托盘」和真正退出。
pub static QUITTING: AtomicBool = AtomicBool::new(false);

const MENU_OPEN: &str = "tray-open";
const MENU_MINI: &str = "tray-mini";
const MENU_LOCK: &str = "tray-lock";
const MENU_QUIT: &str = "tray-quit";

/// 显示并聚焦主窗口（从托盘/全局快捷键恢复）。
pub fn show_main_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

pub fn clear_system_clipboard() {
    if let Ok(mut cb) = arboard::Clipboard::new() {
        let _ = cb.clear();
    }
}

/// 最近一次由本应用写入剪贴板的文本。锁定 / 退出时只清空它，避免误删用户后来复制的其他内容。
static LAST_COPIED: Mutex<Option<String>> = Mutex::new(None);

pub fn remember_copied_text(text: &str) {
    if let Ok(mut g) = LAST_COPIED.lock() {
        *g = Some(text.to_string());
    }
}

pub fn forget_copied_text() {
    if let Ok(mut g) = LAST_COPIED.lock() {
        *g = None;
    }
}

pub fn clipboard_should_clear(current: Option<&str>, last: Option<&str>) -> bool {
    matches!((current, last), (Some(c), Some(l)) if c == l)
}

/// 仅当剪贴板内容仍是本应用最近一次复制的内容时才清空。
pub fn clear_system_clipboard_if_ours() {
    let last = LAST_COPIED.lock().ok().and_then(|g| g.clone());
    let Some(expected) = last else { return };
    if let Ok(mut cb) = arboard::Clipboard::new() {
        if let Ok(current) = cb.get_text() {
            if clipboard_should_clear(Some(&current), Some(&expected)) {
                let _ = cb.clear();
                forget_copied_text();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::clipboard_should_clear;

    #[test]
    fn clipboard_clear_only_when_content_matches_last_copy() {
        assert!(clipboard_should_clear(Some("123456"), Some("123456")));
        assert!(!clipboard_should_clear(Some("user text"), Some("123456")));
        assert!(!clipboard_should_clear(None, Some("123456")));
        assert!(!clipboard_should_clear(Some("123456"), None));
    }
}

/// 立即锁定保险库并通知前端切回解锁界面。
pub fn lock_vault_now(app: &AppHandle) {
    let mut clear_clip = true;
    if let Some(shared) = app.try_state::<Shared>() {
        if let Ok(mut c) = shared.lock() {
            clear_clip = c.config.clear_clipboard_on_lock;
            c.lock();
            let _ = c.save_config();
        }
    }
    if clear_clip {
        clear_system_clipboard_if_ours();
    }
    update_tray_state(app, true);
    let _ = app.emit("vault-locked", ());
}

/// 关闭所有剪贴板相关选择并真正退出。
pub fn quit_app(app: &AppHandle) {
    QUITTING.store(true, Ordering::SeqCst);
    clear_system_clipboard_if_ours();
    if let Some(shared) = app.try_state::<Shared>() {
        if let Ok(mut c) = shared.lock() {
            c.lock();
            c.mark_clean_exit();
        }
    }
    app.exit(0);
}

pub fn update_tray_state(app: &AppHandle, locked: bool) {
    if let Some(tray) = app.tray_by_id("twofa-tray") {
        let tip = if locked {
            "TwoFA · 已锁定（Ctrl+Alt+T 呼出）"
        } else {
            "TwoFA · 已解锁"
        };
        let _ = tray.set_tooltip(Some(tip));
        if let Some(icon) = app.default_window_icon() {
            let rgba = icon.rgba();
            let w = icon.width();
            let h = icon.height();
            if rgba.len() == (w * h * 4) as usize && w > 0 && h > 0 {
                let mut out = rgba.to_vec();
                // 锁定时图标去饱和并压暗，右下角加一个灰色小圆点；解锁时保持原色
                if locked {
                    for px in out.chunks_exact_mut(4) {
                        let g = ((px[0] as u32 * 299 + px[1] as u32 * 587 + px[2] as u32 * 114) / 1000) as u8;
                        px[0] = g / 2 + 40;
                        px[1] = g / 2 + 40;
                        px[2] = g / 2 + 40;
                    }
                    let cx = (w as f32 * 0.76) as i32;
                    let cy = (h as f32 * 0.76) as i32;
                    let r = ((w.min(h) as f32) * 0.17).max(2.0) as i32;
                    for y in 0..h as i32 {
                        for x in 0..w as i32 {
                            let dx = x - cx;
                            let dy = y - cy;
                            if dx * dx + dy * dy <= r * r {
                                let idx = ((y as u32 * w + x as u32) * 4) as usize;
                                out[idx] = 120;
                                out[idx + 1] = 124;
                                out[idx + 2] = 132;
                                out[idx + 3] = 255;
                            }
                        }
                    }
                }
                let img = tauri::image::Image::new_owned(out, w, h);
                let _ = tray.set_icon(Some(img));
            }
        }
    }
}

pub fn setup_tray(app: &AppHandle<Wry>) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, MENU_OPEN, "打开 TwoFA", true, None::<&str>)?;
    let mini = MenuItem::with_id(app, MENU_MINI, "快速面板（迷你悬浮窗）", true, None::<&str>)?;
    let lock = MenuItem::with_id(app, MENU_LOCK, "锁定保险库", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, MENU_QUIT, "退出 TwoFA", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &mini, &sep, &lock, &sep2, &quit])?;

    let mut builder = TrayIconBuilder::with_id("twofa-tray")
        .tooltip("TwoFA · 本地 2FA 验证器")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            MENU_OPEN => show_main_window(app),
            MENU_MINI => show_mini_window(app),
            MENU_LOCK => lock_vault_now(app),
            MENU_QUIT => quit_app(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| match event {
            TrayIconEvent::DoubleClick { .. } => show_main_window(tray.app_handle()),
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } => show_main_window(tray.app_handle()),
            _ => {}
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }
    builder.build(app)?;
    Ok(())
}

/// 启动时在状态注册完成后预创建隐藏的迷你窗，避免运行时创建 WebView 阻塞主线程。
pub fn create_mini_window(app: &AppHandle) {
    if app.get_webview_window("mini").is_some() {
        return;
    }
    let built = WebviewWindowBuilder::new(app, "mini", WebviewUrl::App("index.html".into()))
        .title("TwoFA 快速面板")
        .inner_size(336.0, 500.0)
        .min_inner_size(300.0, 300.0)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(true)
        .visible(false)
        .shadow(true)
        .build();
    match built {
        Ok(w) => {
            let _ = w.hide();
        }
        Err(e) => crate::diag::log("WARN", &format!("迷你窗口预创建失败: {e}")),
    }
}

/// 打开/聚焦迷你置顶悬浮窗（展示动态码，不显示明文密钥）。
pub fn show_mini_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("mini") {
        if let Ok(Some(m)) = app.primary_monitor() {
            let scale = m.scale_factor();
            let size = m.size();
            let x = (size.width as f64 / scale) as i32 - 336 - 24;
            let y = (size.height as f64 / scale) as i32 - 500 - 48;
            let _ = w.set_position(LogicalPosition::new(x.max(0) as f64, y.max(0) as f64));
        }
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
        return;
    }
    let built = WebviewWindowBuilder::new(app, "mini", WebviewUrl::App("index.html".into()))
        .title("TwoFA 快速面板")
        .inner_size(336.0, 500.0)
        .min_inner_size(300.0, 300.0)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(true)
        .shadow(true)
        .build();
    match built {
        Ok(w) => {
            if let Ok(Some(m)) = app.primary_monitor() {
                let scale = m.scale_factor();
                let size = m.size();
                let x = (size.width as f64 / scale) as i32 - 336 - 24;
                let y = (size.height as f64 / scale) as i32 - 500 - 48;
                let _ = w.set_position(LogicalPosition::new(x.max(0) as f64, y.max(0) as f64));
            }
            let _ = w.set_focus();
        }
        Err(e) => crate::diag::log("WARN", &format!("迷你窗口创建失败: {e}")),
    }
}

// ---------------------------------------------------------------------------
// 自定义全局快捷键
// ---------------------------------------------------------------------------

#[cfg(windows)]
fn parse_hotkey(input: &str) -> Result<(u32, u32), String> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN,
    };
    let mut mods = 0u32;
    let mut vk: Option<u32> = None;
    for raw in input.split('+') {
        let tok = raw.trim().to_ascii_lowercase();
        if tok.is_empty() {
            return Err(format!("快捷键格式无效：{input}"));
        }
        match tok.as_str() {
            "ctrl" | "control" => mods |= MOD_CONTROL,
            "alt" => mods |= MOD_ALT,
            "shift" => mods |= MOD_SHIFT,
            "win" | "meta" | "super" => mods |= MOD_WIN,
            other => {
                if vk.is_some() {
                    return Err(format!("快捷键只能包含一个主键：{input}"));
                }
                let code = match other {
                    k if k.len() == 1 && k.chars().all(|c| c.is_ascii_alphanumeric()) => {
                        k.to_ascii_uppercase().as_bytes()[0] as u32
                    }
                    k if k.starts_with('f') && k[1..].parse::<u32>().map(|n| (1..=24).contains(&n)).unwrap_or(false) => {
                        0x70 + k[1..].parse::<u32>().unwrap() - 1
                    }
                    "space" => 0x20,
                    "tab" => 0x09,
                    "esc" | "escape" => 0x1B,
                    "enter" | "return" => 0x0D,
                    "home" => 0x24,
                    "end" => 0x23,
                    "insert" => 0x2D,
                    "delete" => 0x2E,
                    "up" => 0x26,
                    "down" => 0x28,
                    "left" => 0x25,
                    "right" => 0x27,
                    "`" | "~" => 0xC0,
                    "-" => 0xBD,
                    "=" => 0xBB,
                    "[" => 0xDB,
                    "]" => 0xDD,
                    "/" => 0xBF,
                    _ => return Err(format!("不认识的按键：{raw}（示例：Ctrl+Alt+T）")),
                };
                vk = Some(code);
            }
        }
    }
    let vk = vk.ok_or_else(|| format!("快捷键缺少主键：{input}"))?;
    if mods == 0 {
        return Err("全局快捷键至少需要一个修饰键（Ctrl / Alt / Shift / Win）".into());
    }
    Ok((mods, vk))
}

#[cfg(windows)]
pub fn register_hotkeys(app: AppHandle) {
    use std::ptr::null_mut;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, MOD_NOREPEAT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{PeekMessageW, MSG, PM_REMOVE, WM_HOTKEY};

    const ID_SHOW: i32 = 0x2F01;
    const ID_LOCK: i32 = 0x2F02;
    const ID_SEARCH: i32 = 0x2F03;

    std::thread::spawn(move || unsafe {
        let mut desired = [String::new(), String::new(), String::new()];
        let mut applied: [Option<(u32, u32)>; 3] = [None, None, None];
        let mut registered: [bool; 3] = [false, false, false];
        let ids = [ID_SHOW, ID_LOCK, ID_SEARCH];
        loop {
            let now_desired = if let Some(shared) = app.try_state::<Shared>() {
                if let Ok(c) = shared.lock() {
                    [
                        c.config.hotkey_show.clone(),
                        c.config.hotkey_lock.clone(),
                        c.config.hotkey_search.clone(),
                    ]
                } else {
                    desired.clone()
                }
            } else {
                desired.clone()
            };
            if now_desired != desired {
                desired = now_desired;
                let labels = ["呼出窗口", "锁定保险库", "快速搜索"];
                let mut errors = Vec::new();
                for i in 0..3 {
                    if registered[i] {
                        UnregisterHotKey(null_mut(), ids[i]);
                        registered[i] = false;
                    }
                    let raw = desired[i].trim();
                    if raw.is_empty() {
                        applied[i] = None;
                        continue;
                    }
                    match parse_hotkey(raw) {
                        Ok((mods, vk)) => {
                            let ok = RegisterHotKey(null_mut(), ids[i], mods | MOD_NOREPEAT, vk) != 0;
                            if ok {
                                registered[i] = true;
                                applied[i] = Some((mods, vk));
                            } else {
                                applied[i] = None;
                                errors.push(format!("{}快捷键 {raw} 注册失败（可能被其他程序占用）", labels[i]));
                            }
                        }
                        Err(e) => {
                            applied[i] = None;
                            errors.push(format!("{}快捷键：{e}", labels[i]));
                        }
                    }
                }
                let changed = if let Some(shared) = app.try_state::<Shared>() {
                    if let Ok(mut c) = shared.lock() {
                        c.hotkey_errors = errors.clone();
                        true
                    } else {
                        false
                    }
                } else {
                    false
                };
                if changed {
                    let _ = app.emit("hotkey-status", &errors);
                }
            }
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) > 0 {
                if msg.message == WM_HOTKEY {
                    match msg.wParam as i32 {
                        ID_SHOW => show_main_window(&app),
                        ID_LOCK => lock_vault_now(&app),
                        ID_SEARCH => {
                            show_main_window(&app);
                            let _ = app.emit("quick-search", ());
                        }
                        _ => {}
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(60));
        }
    });
}

#[cfg(not(windows))]
pub fn register_hotkeys(_app: AppHandle) {}

// ---------------------------------------------------------------------------
// 窗口设置：位置大小记忆 / 置顶 / 防截屏 / 开机自启
// ---------------------------------------------------------------------------

pub fn apply_window_settings(app: &AppHandle) {
    let Some(w) = app.get_webview_window("main") else { return };
    let Some(shared) = app.try_state::<Shared>() else { return };
    let (ws, always_on_top, capture, start_min) = {
        let Ok(c) = shared.lock() else { return };
        (
            c.config.window_state.clone(),
            c.config.always_on_top,
            c.config.prevent_screenshots,
            c.config.start_minimized,
        )
    };
    let _ = w.set_always_on_top(always_on_top);
    if let Some(ws) = ws {
        if ws.width >= 700 && ws.height >= 500 {
            let (mut x, mut y) = (ws.x, ws.y);
            // 启动时把窗口坐标夹到当前主显示器可见区域内，避免拔掉外接屏后窗口落在屏幕外
            if let Ok(Some(m)) = app.primary_monitor() {
                let scale = if m.scale_factor() > 0.0 { m.scale_factor() } else { 1.0 };
                let sw = (m.size().width as f64 / scale).round() as i32;
                let sh = (m.size().height as f64 / scale).round() as i32;
                let ww = ws.width as i32;
                let wh = ws.height as i32;
                let min_x = -(ww - 160);
                let max_x = (sw - 160).max(min_x);
                let min_y = 0;
                let max_y = (sh - 80).max(min_y);
                if x < min_x || x > max_x {
                    x = ((sw - ww) / 2).max(min_x);
                }
                if y < min_y || y > max_y {
                    y = ((sh - wh) / 2).max(min_y);
                }
            }
            let _ = w.set_size(LogicalSize::new(ws.width as f64, ws.height as f64));
            let _ = w.set_position(LogicalPosition::new(x as f64, y as f64));
        }
        if ws.maximized {
            let _ = w.maximize();
        }
    }
    set_capture_protection(&w, capture);
    let start_hidden = start_min || std::env::args().any(|a| a == "--start-minimized");
    if start_hidden && !std::env::args().any(|a| a == "--show") {
        let _ = w.hide();
    }
}

pub fn reset_main_window_position(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let (sw, sh) = app
            .primary_monitor()
            .ok()
            .flatten()
            .map(|m| {
                let scale = if m.scale_factor() > 0.0 { m.scale_factor() } else { 1.0 };
                ((m.size().width as f64 / scale) as i32, (m.size().height as f64 / scale) as i32)
            })
            .unwrap_or((1280, 800));
        let target_w = 1080.min(sw - 80).max(900);
        let target_h = 720.min(sh - 80).max(600);
        let _ = w.unmaximize();
        let _ = w.set_size(LogicalSize::new(target_w as f64, target_h as f64));
        let x = ((sw - target_w) / 2).max(0);
        let y = ((sh - target_h) / 2).max(0);
        let _ = w.set_position(LogicalPosition::new(x as f64, y as f64));
        let _ = w.center();
        if let Some(shared) = app.try_state::<Shared>() {
            if let Ok(mut c) = shared.lock() {
                c.config.window_state = Some(WindowState {
                    x,
                    y,
                    width: target_w as u32,
                    height: target_h as u32,
                    maximized: false,
                });
                let _ = c.save_config();
            }
        }
    }
}

pub fn hide_main_to_tray(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
    if let Some(shared) = app.try_state::<Shared>() {
        if let Ok(mut c) = shared.lock() {
            let lock_hide = c.config.lock_on_hide;
            c.last_hidden_at = crate::vault::now_ts();
            if lock_hide {
                c.lock();
                let clear = c.config.clear_clipboard_on_lock;
                drop(c);
                if clear {
                    clear_system_clipboard_if_ours();
                }
                update_tray_state(app, true);
                let _ = app.emit("vault-locked", ());
            }
        }
    }
}

pub fn save_window_state(window: &tauri::WebviewWindow) {
    if window.label() != "main" {
        return;
    }
    let shared_opt: Option<Shared> = window
        .app_handle()
        .try_state::<Shared>()
        .map(|s| std::sync::Arc::clone(s.inner()));
    let Some(shared) = shared_opt else {
        return;
    };
    let maximized = window.is_maximized().unwrap_or(false);
    let Ok(pos) = window.outer_position() else { return };
    let Ok(size) = window.outer_size() else { return };
    let scale = window.scale_factor().unwrap_or(1.0);
    let ws = WindowState {
        x: (pos.x as f64 / scale).round() as i32,
        y: (pos.y as f64 / scale).round() as i32,
        width: (size.width as f64 / scale).round() as u32,
        height: (size.height as f64 / scale).round() as u32,
        maximized,
    };
    if let Ok(mut c) = shared.lock() {
        c.config.window_state = Some(ws);
        let _ = c.save_config();
    };
}

pub fn set_capture_protection(window: &tauri::WebviewWindow, enabled: bool) {
    #[cfg(windows)]
    {
        if let Ok(hwnd) = window.hwnd() {
            use windows_sys::Win32::UI::WindowsAndMessaging::SetWindowDisplayAffinity;
            const WDA_EXCLUDEFROMCAPTURE: u32 = 0x00000011;
            const WDA_NONE: u32 = 0;
            let affinity = if enabled { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
            unsafe {
                let _ = SetWindowDisplayAffinity(hwnd.0 as _, affinity);
            }
        }
    }
    #[cfg(not(windows))]
    let _ = (window, enabled);
}

#[cfg(windows)]
pub fn autostart_enabled() -> bool {
    use winreg::enums::HKEY_CURRENT_USER;
    let hkcu = winreg::RegKey::predef(HKEY_CURRENT_USER);
    let Ok(key) = hkcu.open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run") else {
        return false;
    };
    key.get_value::<String, _>("TwoFA").is_ok()
}

#[cfg(not(windows))]
pub fn autostart_enabled() -> bool {
    false
}

#[cfg(windows)]
pub fn set_autostart(enabled: bool) -> Result<(), String> {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE};
    let hkcu = winreg::RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu
        .open_subkey_with_flags(r"Software\Microsoft\Windows\CurrentVersion\Run", KEY_SET_VALUE)
        .map_err(|e| format!("无法打开开机自启注册表项: {e}"))?;
    if enabled {
        let exe = std::env::current_exe().map_err(|e| format!("无法获取程序路径: {e}"))?;
        let cmd = format!("\"{}\" --start-minimized", exe.display());
        key.set_value("TwoFA", &cmd)
            .map_err(|e| format!("写入开机自启失败: {e}"))?;
    } else {
        let _ = key.delete_value("TwoFA");
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn set_autostart(_enabled: bool) -> Result<(), String> {
    Err("当前平台暂不支持自动设置开机自启".into())
}

// ---------------------------------------------------------------------------
// 系统锁屏 / 睡眠检测（轮询，避免依赖窗口回调）
// ---------------------------------------------------------------------------

#[cfg(windows)]
fn session_locked() -> bool {
    use windows_sys::Win32::System::StationsAndDesktops::{CloseDesktop, OpenInputDesktop};
    const DESKTOP_SWITCHDESKTOP: u32 = 0x0100;
    unsafe {
        let h = OpenInputDesktop(0, 0, DESKTOP_SWITCHDESKTOP);
        if h.is_null() {
            return true;
        }
        let _ = CloseDesktop(h);
        false
    }
}

#[cfg(not(windows))]
fn session_locked() -> bool {
    false
}

pub fn spawn_auto_lock_watcher(app: AppHandle) {
    std::thread::spawn(move || {
        let mut last_tick = crate::vault::now_ts();
        let mut hidden_lock_emitted = false;
        let mut minimize_locked = false;
        loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
            let now = crate::vault::now_ts();
            let slept = now - last_tick > 6;
            last_tick = now;
            let Some(shared) = app.try_state::<Shared>() else { continue };
            let mut should_lock = false;
            let mut clear_clip = true;
            let mut reason = "";
            // 窗口状态检测
            let hidden = app
                .get_webview_window("main")
                .and_then(|w| w.is_visible().ok())
                .map(|v| !v)
                .unwrap_or(false);
            let minimized = app
                .get_webview_window("main")
                .and_then(|w| w.is_minimized().ok())
                .unwrap_or(false);
            let locked_os = session_locked();
            if let Ok(mut c) = shared.lock() {
                if c.session.is_some() {
                    let cfg = &c.config;
                    if hidden && !minimized && cfg.lock_on_hide && !hidden_lock_emitted {
                        hidden_lock_emitted = true;
                        should_lock = true;
                        reason = "hide";
                    }
                    if !hidden {
                        hidden_lock_emitted = false;
                    }
                    if minimized && cfg.lock_on_minimize && !minimize_locked {
                        minimize_locked = true;
                        should_lock = true;
                        reason = "minimize";
                    }
                    if !minimized {
                        minimize_locked = false;
                    }
                    if locked_os && cfg.lock_on_system_lock {
                        should_lock = true;
                        reason = "system-lock";
                    }
                    if slept && cfg.lock_on_sleep {
                        should_lock = true;
                        reason = "sleep";
                    }
                    let secs = c.config.auto_lock_secs;
                    if secs > 0 && now - c.last_activity >= secs as i64 {
                        should_lock = true;
                        reason = "idle";
                    }
                    if should_lock {
                        clear_clip = c.config.clear_clipboard_on_lock;
                        c.lock();
                        c.audit("lock", reason);
                    }
                    if c.session.is_some() && !c.config.pending_backup_dirs.is_empty() {
                        let _ = c.retry_pending_backups();
                    }
                    if c.session.is_some()
                        && crate::vault::auto_snapshot_due(
                            now,
                            c.config.last_auto_snapshot_at,
                            c.config.last_backup_at,
                            c.config.auto_snapshot_hours,
                        )
                    {
                        match c.persist(false) {
                            Ok(report) => {
                                c.config.last_auto_snapshot_at = now;
                                let _ = c.save_config();
                                let snap = if report.warnings.is_empty() { "ok" } else { "ok-with-warnings" };
                                c.audit("auto-snapshot", snap);
                            }
                            Err(e) => {
                                c.audit("auto-snapshot", &format!("failed: {e}"));
                            }
                        }
                    }
                }
            }
            if should_lock {
                if clear_clip {
                    clear_system_clipboard_if_ours();
                }
                update_tray_state(&app, true);
                let _ = app.emit("vault-locked", ());
                crate::diag::log("INFO", &format!("保险库自动锁定（{reason}）"));
            }
        }
    });
}
