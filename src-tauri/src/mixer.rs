//! Volume mixer popup: per-app audio sessions (Core Audio) and the window that shows them.
use crate::apps::icons;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND, RECT},
        Media::Audio::{
            Endpoints::IAudioMeterInformation,
            AudioSessionStateActive, AudioSessionStateExpired, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
            ISimpleAudioVolume, MMDeviceEnumerator, eConsole, eRender,
        },
        System::{
            Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
            Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
        },
        UI::HiDpi::GetDpiForWindow,
        UI::WindowsAndMessaging::*,
    },
    core::{Interface, PWSTR},
};

const W_CSS: i32 = 340;


#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MixerApp {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub volume: u8,
    pub muted: bool,
}

fn exe_of(pid: u32) -> Option<String> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 520];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(p);
        ok.then(|| String::from_utf16_lossy(&buf[..n as usize]))
    }
}

fn display_name(id: &str) -> String {
    if id == "system" {
        return "Sistem sesleri".into();
    }
    let file = id.rsplit('\\').next().unwrap_or(id);
    let stem = file.strip_suffix(".exe").or_else(|| file.strip_suffix(".EXE")).unwrap_or(file);
    let mut c = stem.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// Every non-expired session of the default output device as (key, volume handle); `active_only`
/// keeps just the ones playing sound right now.
/// Key: the process exe path, or "system" for the Windows system sounds.
fn sessions(active_only: bool) -> windows::core::Result<Vec<(String, ISimpleAudioVolume)>> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let mgr: IAudioSessionManager2 = en.GetDefaultAudioEndpoint(eRender, eConsole)?.Activate(CLSCTX_ALL, None)?;
        let list = mgr.GetSessionEnumerator()?;
        let mut out = Vec::new();
        for i in 0..list.GetCount()? {
            let Ok(ctl) = list.GetSession(i) else { continue };
            if ctl.GetState().map_or(true, |s| s == AudioSessionStateExpired || (active_only && s != AudioSessionStateActive)) {
                continue;
            }
            let Ok(c2) = ctl.cast::<IAudioSessionControl2>() else { continue };
            let key = if c2.IsSystemSoundsSession().0 == 0 {
                "system".to_string()
            } else {
                match c2.GetProcessId().ok().and_then(exe_of) {
                    Some(p) => p,
                    None => continue,
                }
            };
            if let Ok(v) = ctl.cast::<ISimpleAudioVolume>() {
                out.push((key, v));
            }
        }
        Ok(out)
    }
}

/// How long an app stays listed after its last audible sample, so pauses between songs or sentences keep its row.
const HOLD: Duration = Duration::from_secs(60);

/// Some apps (FluentFlyout, Wallpaper Engine) keep a session "active" while playing pure silence, so the state alone
/// says nothing: the session's peak meter is sampled for a moment and the apps that really made sound are remembered.
fn heard(list: &[(String, ISimpleAudioVolume)]) -> HashSet<String> {
    static LAST: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);
    let meters: Vec<(&String, IAudioMeterInformation)> = list.iter().filter_map(|(k, v)| Some((k, v.cast().ok()?))).collect();
    let mut now_heard = HashSet::new();
    for _ in 0..6 {
        for (k, m) in &meters {
            if unsafe { m.GetPeakValue() }.is_ok_and(|p| p > 0.0001) {
                now_heard.insert((*k).clone());
            }
        }
        if meters.iter().all(|(k, _)| now_heard.contains(*k)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut guard = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let last = guard.get_or_insert_default();
    let now = Instant::now();
    last.extend(now_heard.into_iter().map(|k| (k, now)));
    last.retain(|_, t| now.duration_since(*t) < HOLD);
    last.keys().cloned().collect()
}

fn list_blocking() -> Vec<MixerApp> {
    let mut apps: Vec<MixerApp> = Vec::new();
    let list = sessions(true).unwrap_or_default();
    let audible = heard(&list);
    for (id, v) in list {
        if apps.iter().any(|a| a.id.eq_ignore_ascii_case(&id)) {
            continue; // several sessions of one app share a row; the first one reports
        }
        let (vol, muted) =
            unsafe { (v.GetMasterVolume().unwrap_or(0.0), v.GetMute().map(|m| m.as_bool()).unwrap_or(false)) };
        if !muted && !audible.contains(&id) {
            continue; // a muted app stays, or it could not be unmuted
        }
        let icon = if id == "system" { String::new() } else { icons::icon_for(&id, None) };
        apps.push(MixerApp { name: display_name(&id), icon, id, volume: (vol * 100.0).round() as u8, muted });
    }
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps
}

/// Whether the audio session of the exe at `key` belongs to the media session `source` (its SourceAppUserModelId:
/// "Spotify.exe", or a Store app's "Publisher.App_hash!App").
fn key_matches(key: &str, source: &str) -> bool {
    let file = key.rsplit('\\').next().unwrap_or(key).to_lowercase();
    let stem = file.strip_suffix(".exe").unwrap_or(&file);
    let src = source.to_lowercase();
    if let Some(s) = src.strip_suffix(".exe") {
        return s == stem;
    }
    stem.len() >= 4 && src.contains(stem)
}

/// Exe path of the audio session that plays for the media session `source`, if there is one.
pub fn source_path(source: &str) -> Option<String> {
    sessions(false).ok()?.into_iter().map(|(k, _)| k).find(|k| key_matches(k, source))
}

/// (volume %, muted) of the app behind `source`.
pub fn source_volume(source: &str) -> Option<(u8, bool)> {
    let (_, v) = sessions(false).ok()?.into_iter().find(|(k, _)| key_matches(k, source))?;
    unsafe { Some(((v.GetMasterVolume().ok()? * 100.0).round() as u8, v.GetMute().ok()?.as_bool())) }
}

/// Sets the volume (`Ok(value)`) or the mute (`Err(muted)`) of every audio session of the app behind `source`.
pub fn source_set(source: &str, change: Result<u8, bool>) -> bool {
    let mut any = false;
    for (k, v) in sessions(false).unwrap_or_default() {
        if !key_matches(&k, source) {
            continue;
        }
        any = true;
        unsafe {
            let _ = match change {
                Ok(value) => v.SetMasterVolume(f32::from(value.min(100)) / 100.0, std::ptr::null()),
                Err(muted) => v.SetMute(muted, std::ptr::null()),
            };
        }
    }
    any
}

#[tauri::command]
pub async fn mixer_list() -> Vec<MixerApp> {
    tauri::async_runtime::spawn_blocking(list_blocking).await.unwrap_or_default()
}

#[tauri::command]
pub async fn mixer_set_volume(id: String, value: u8) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        for (k, v) in sessions(false).map_err(|e| e.to_string())? {
            if k.eq_ignore_ascii_case(&id) {
                unsafe { v.SetMasterVolume(f32::from(value.min(100)) / 100.0, std::ptr::null()) }.map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn mixer_set_mute(id: String, muted: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        for (k, v) in sessions(false).map_err(|e| e.to_string())? {
            if k.eq_ignore_ascii_case(&id) {
                unsafe { v.SetMute(muted, std::ptr::null()) }.map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

static POPUP: crate::popup::Popup = crate::popup::Popup::new("mixer", W_CSS, "mixer://open").glass().hover();

/// Builds the (hidden) popup ahead of its first use, so opening it does not show an unpainted window.
pub fn warm(app: &AppHandle) {
    POPUP.warm(app);
}

/// Pointer over / out of the volume button ("bar": on the dock or the top bar, `top`) or the popup ("card").
#[tauri::command]
pub async fn mixer_hover(app: AppHandle, who: String, on: bool, icon_cx: f64, top: bool) {
    POPUP.hover_event(app, &who, on, icon_cx, 300.0, top).await;
}

/// The page's content changed height.
#[tauri::command]
pub async fn mixer_fit(app: AppHandle, height: f64) -> Result<(), String> {
    POPUP.fit(app, height).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn media_sessions_find_their_audio_session() {
        assert!(key_matches(r"C:\Program Files\Google\Chrome\chrome.exe", "chrome.exe"));
        assert!(key_matches(r"C:\Users\a\Spotify.exe", "Spotify.exe"));
        assert!(key_matches(r"C:\Users\a\Spotify.exe", "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"));
        assert!(!key_matches(r"C:\Users\a\chrome.exe", "msedge.exe"));
        assert!(!key_matches("system", "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), "short names never match by containment");
    }
    #[test]
    fn names() {
        assert_eq!(display_name(r"C:\Apps\spotify.exe"), "Spotify");
        assert_eq!(display_name("system"), "Sistem sesleri");
    }
    #[test]
    #[ignore]
    fn live_list() {
        println!("{:#?}", list_blocking().iter().map(|a| (&a.name, a.volume, a.muted, a.icon.len())).collect::<Vec<_>>());
    }
}
