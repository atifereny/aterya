//! The panel the top bar's clock opens: date, system load and the busiest apps. Windows' own notification
//! flyout cannot be extended, so this one is ours; it opens under the bar like the other popups.
use crate::popup::Popup;
use tauri::AppHandle;

static POPUP: Popup = Popup::new("panel", 520, "panel://open").glass().hover();

/// Blur strength for a panel opacity setting: full from 30 upwards, fading out below it (0 = clear glass).
pub fn level(opacity: f64) -> f32 {
    (opacity / 0.3).clamp(0.0, 1.0) as f32
}

/// The setting changed: the open (or hidden) panel's blur follows at once.
pub fn set_level(app: &AppHandle, opacity: f64) {
    use tauri::Manager;
    let l = level(opacity);
    // Every popup with the glass shares the one setting.
    for label in ["panel", "cal", "bt", "langpop", "mixer", "mediacard", "prayer", "prayernote", "net", "cc"] {
        if let Some(Ok(h)) = app.get_webview_window(label).map(|w| w.hwnd()) {
            let hv = h.0 as isize;
            let _ = app.run_on_main_thread(move || crate::shell::glass::popup_set_level(windows::Win32::Foundation::HWND(hv as *mut _), l));
        }
    }
}

pub fn warm(app: &AppHandle) {
    POPUP.warm(app);
}

/// Pointer over / out of the bar's clock ("bar") or the panel ("card"): the panel opens on hover.
#[tauri::command]
pub async fn panel_hover(app: AppHandle, who: String, on: bool, icon_cx: f64) {
    POPUP.hover_event(app, &who, on, icon_cx, 520.0, true).await;
}

#[tauri::command]
pub async fn panel_fit(app: AppHandle, height: f64) -> Result<(), String> {
    POPUP.fit(app, height).await
}
