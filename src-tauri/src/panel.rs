//! The panel the top bar's clock opens: date, system load and the busiest apps. Windows' own notification
//! flyout cannot be extended, so this one is ours; it opens under the bar like the other popups.
use crate::popup::Popup;
use tauri::AppHandle;

static POPUP: Popup = Popup::new("panel", 360, "panel://open").glass();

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
