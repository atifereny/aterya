//! The card that grows out of the top bar's now-playing section while the pointer is over it (or over the card):
//! big cover, progress, controls, volume. It opens on hover and closes a moment after the pointer left both.
use crate::popup::Popup;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tauri::AppHandle;

static POPUP: Popup = Popup::new("mediacard", 340, "mediacard://open").glass().hover();
/// The pointer is over the bar's section / over the card.
static BAR: AtomicBool = AtomicBool::new(false);
static CARD: AtomicBool = AtomicBool::new(false);

/// Wait before opening, so passing over the section does not flash the card.
const INTENT: Duration = Duration::from_millis(140);
/// Wait before closing, so the pointer can cross the gap between the bar and the card.
const GRACE: Duration = Duration::from_millis(320);

pub fn warm(app: &AppHandle) {
    POPUP.warm(app);
}

/// `who` is "bar" or "card". `icon_cx` (bar only): the section's centre along the bar, CSS px.
#[tauri::command]
pub async fn media_card_hover(app: AppHandle, who: String, on: bool, icon_cx: f64) {
    let flag = if who == "card" { &CARD } else { &BAR };
    flag.store(on, Ordering::SeqCst);
    if on && who == "bar" {
        tokio_sleep(INTENT).await;
        if BAR.load(Ordering::SeqCst) && !POPUP.is_open() {
            crate::shell::set_anchor(true);
            let _ = POPUP.open_hover(app, icon_cx, 440.0).await;
        }
    } else if !on {
        tokio_sleep(GRACE).await;
        if !BAR.load(Ordering::SeqCst) && !CARD.load(Ordering::SeqCst) && POPUP.is_open() {
            let a = app.clone();
            let _ = app.run_on_main_thread(move || POPUP.hide(&a));
        }
    }
}

async fn tokio_sleep(d: Duration) {
    let _ = tauri::async_runtime::spawn_blocking(move || std::thread::sleep(d)).await;
}

#[tauri::command]
pub async fn media_card_fit(app: AppHandle, height: f64) -> Result<(), String> {
    POPUP.fit(app, height).await
}
