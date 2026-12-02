//! The card that grows out of the top bar's now-playing section while the pointer is over it (or over the card):
//! big cover, progress, controls, volume.
use crate::popup::Popup;
use tauri::AppHandle;

static POPUP: Popup = Popup::new("mediacard", 340, "mediacard://open").glass().hover();

pub fn warm(app: &AppHandle) {
    POPUP.warm(app);
}

/// `who` is "bar" or "card". `icon_cx` (bar only): the section's centre along the bar, CSS px.
#[tauri::command]
pub async fn media_card_hover(app: AppHandle, who: String, on: bool, icon_cx: f64) {
    POPUP.hover_event(app, &who, on, icon_cx, 440.0, true).await;
}

#[tauri::command]
pub async fn media_card_fit(app: AppHandle, height: f64) -> Result<(), String> {
    POPUP.fit(app, height).await
}
