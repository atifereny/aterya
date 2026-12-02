//! The panel the top bar's clock opens: date, system load and the busiest apps. Windows' own notification
//! flyout cannot be extended, so this one is ours; it opens under the bar like the other popups.
use crate::popup::Popup;
use tauri::AppHandle;

static POPUP: Popup = Popup::new("panel", 360, "panel://open").glass();

/// Blur strength for a panel opacity setting: full from half way up, fading out below it (0 = clear glass).
pub fn level(opacity: f64) -> f32 {
    (opacity / 0.5).clamp(0.0, 1.0) as f32
}

/// The setting changed: the open (or hidden) panel's blur follows at once.
pub fn set_level(app: &AppHandle, opacity: f64) {
    use tauri::Manager;
    let l = level(opacity);
    // Every popup with the glass shares the one setting.
    for label in ["panel", "cal", "bt", "langpop", "mixer", "mediacard"] {
        if let Some(Ok(h)) = app.get_webview_window(label).map(|w| w.hwnd()) {
            let hv = h.0 as isize;
            let _ = app.run_on_main_thread(move || crate::shell::glass::popup_set_level(windows::Win32::Foundation::HWND(hv as *mut _), l));
        }
    }
}

pub fn warm(app: &AppHandle) {
    POPUP.warm(app);
}

#[tauri::command]
pub async fn panel_toggle(app: AppHandle, icon_cx: f64) -> Result<(), String> {
    POPUP.toggle(app, icon_cx, 520.0).await
}

#[tauri::command]
pub async fn panel_fit(app: AppHandle, height: f64) -> Result<(), String> {
    POPUP.fit(app, height).await
}
