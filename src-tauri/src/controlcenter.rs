//! The control center: one card for Wi-Fi, Bluetooth, virtual desktops, display brightness and sound, opened from the top bar.
//! The pieces that already had commands (volume, brightness, Bluetooth power, network info) are reused by the page; this
//! module adds what was missing: the Wi-Fi radio, the virtual desktops and the card itself.
use crate::popup::Popup;
use serde::Serialize;
use tauri::AppHandle;
use windows::Devices::Radios::{Radio, RadioKind, RadioState};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_LCONTROL, VK_LEFT, VK_LWIN, VK_RIGHT, VK_TAB,
};

static POPUP: Popup = Popup::new("cc", 372, "cc://open").glass().hover();

pub fn warm(app: &AppHandle) {
    POPUP.warm(app);
}

/// Pointer over / out of a control center trigger on the bar ("bar") or the card ("card").
#[tauri::command]
pub async fn cc_hover(app: AppHandle, who: String, on: bool, icon_cx: f64) {
    POPUP.hover_event(app, &who, on, icon_cx, 560.0, true).await;
}

#[tauri::command]
pub async fn cc_fit(app: AppHandle, height: f64) -> Result<(), String> {
    POPUP.fit(app, height).await
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Wifi {
    pub available: bool,
    pub on: bool,
}

fn wifi_radio() -> Option<Radio> {
    let list = Radio::GetRadiosAsync().ok()?.join().ok()?;
    list.into_iter().find(|r| r.Kind().ok() == Some(RadioKind::WiFi))
}

#[tauri::command]
pub async fn wifi_get() -> Wifi {
    tauri::async_runtime::spawn_blocking(|| {
        let r = wifi_radio();
        Wifi { available: r.is_some(), on: r.is_some_and(|r| r.State().ok() == Some(RadioState::On)) }
    })
    .await
    .unwrap_or_default()
}

#[tauri::command]
pub async fn wifi_set(on: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let r = wifi_radio().ok_or("Wi-Fi bulunamadı")?;
        let st = if on { RadioState::On } else { RadioState::Off };
        r.SetStateAsync(st).and_then(|a| a.join()).map_err(|e| e.to_string())?;
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Debug, Clone, Serialize, Default, PartialEq)]
pub struct Desktops {
    pub count: usize,
    /// 0-based.
    pub current: usize,
}

/// 16-byte ids packed in a registry value.
fn ids(bytes: &[u8]) -> Vec<[u8; 16]> {
    bytes.chunks_exact(16).map(|c| c.try_into().unwrap_or([0; 16])).collect()
}

/// Position of `current` among `all`; 0 when it is not there.
fn position(all: &[[u8; 16]], current: &[u8]) -> usize {
    all.iter().position(|d| d.as_slice() == current).unwrap_or(0)
}

fn reg_binary(path: &str, name: &str) -> Option<Vec<u8>> {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW};
    use windows::core::HSTRING;
    let (p, n) = (HSTRING::from(path), HSTRING::from(name));
    let mut size = 0u32;
    unsafe {
        if RegGetValueW(HKEY_CURRENT_USER, &p, &n, RRF_RT_REG_BINARY, None, None, Some(&mut size)).is_err() || size == 0 {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        RegGetValueW(HKEY_CURRENT_USER, &p, &n, RRF_RT_REG_BINARY, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut size)).ok().ok()?;
        buf.truncate(size as usize);
        Some(buf)
    }
}

fn read_desktops() -> Desktops {
    const ROOT: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer";
    let all = reg_binary(&format!(r"{ROOT}\VirtualDesktops"), "VirtualDesktopIDs").map(|b| ids(&b)).unwrap_or_default();
    if all.is_empty() {
        return Desktops { count: 1, current: 0 };
    }
    // The current desktop is stored per session; the console session is 1 on a normal machine.
    let cur = [1, 2, 3, 0, 4].iter().find_map(|s| reg_binary(&format!(r"{ROOT}\SessionInfo\{s}\VirtualDesktops"), "CurrentVirtualDesktop"));
    Desktops { count: all.len(), current: cur.map_or(0, |c| position(&all, &c)) }
}

#[tauri::command]
pub async fn desktops_get() -> Desktops {
    tauri::async_runtime::spawn_blocking(read_desktops).await.unwrap_or_default()
}

fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() }, ..Default::default() } } }
}

/// Win+Ctrl+Left / Right `n` times: Windows' own shortcut for switching virtual desktops.
fn step_desktop(right: bool, n: usize) {
    let arrow = if right { VK_RIGHT } else { VK_LEFT };
    for _ in 0..n {
        let seq = [key(VK_LWIN, false), key(VK_LCONTROL, false), key(arrow, false), key(arrow, true), key(VK_LCONTROL, true), key(VK_LWIN, true)];
        unsafe { SendInput(&seq, std::mem::size_of::<INPUT>() as i32) };
        std::thread::sleep(std::time::Duration::from_millis(90));
    }
}

/// Switch to desktop `to` (0-based) from where `from` says we are.
#[tauri::command]
pub async fn desktop_goto(from: usize, to: usize) {
    let _ = tauri::async_runtime::spawn_blocking(move || {
        if to > from {
            step_desktop(true, to - from);
        } else if from > to {
            step_desktop(false, from - to);
        }
    })
    .await;
}

/// Win+Tab: the task view, where desktops can be added and apps moved between them.
#[tauri::command]
pub async fn task_view() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| crate::system::send_win_combo(VK_TAB)).await.map_err(|e| e.to_string())?
}

/// Opens a Windows settings page (only the ones the card links to).
#[tauri::command]
pub fn open_settings_page(page: String) {
    use std::os::windows::process::CommandExt;
    let uri = match page.as_str() {
        "wifi" => "ms-settings:network-wifi",
        "bluetooth" => "ms-settings:bluetooth",
        "sound" => "ms-settings:sound",
        "display" => "ms-settings:display",
        _ => return,
    };
    let _ = std::process::Command::new("cmd").args(["/c", "start", "", uri]).creation_flags(0x0800_0000).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_ids_are_16_byte_chunks() {
        let mut b = vec![1u8; 16];
        b.extend([2u8; 16]);
        b.extend([9u8; 5]); // a torn tail is ignored
        let all = ids(&b);
        assert_eq!(all.len(), 2);
        assert_eq!(position(&all, &[2u8; 16]), 1);
        assert_eq!(position(&all, &[7u8; 16]), 0, "unknown current falls back to the first");
    }
}
