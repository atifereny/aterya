//! The top bar: a second, thin AppBar along the top of the dock's screen. Maximized windows start below it.
//! Off by default (`Config::topbar`); never built while the dock itself sits on the top edge.
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::{ABN_POSCHANGED, DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetWindowLongPtrW, HWND_TOPMOST, MA_NOACTIVATE, SW_HIDE, SW_SHOWNA, SWP_NOACTIVATE, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    WM_DISPLAYCHANGE, WM_DPICHANGED, WM_MOUSEACTIVATE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

/// Bar height in CSS px.
pub const BAR_CSS: f64 = 38.0;
const LABEL: &str = "topbar";

/// HWND while the bar's AppBar is registered; 0 otherwise.
static HWND_BAR: AtomicIsize = AtomicIsize::new(0);
static PLACED: Mutex<Option<(RECT, u32)>> = Mutex::new(None);
static PLACING: AtomicBool = AtomicBool::new(false);
/// The bar's size factor (f32 bits): the page is zoomed by it and the window is that much taller.
static SCALE: AtomicU32 = AtomicU32::new(0x3f80_0000); // 1.0

/// The bar page's zoom.
pub fn zoom() -> f64 {
    f32::from_bits(SCALE.load(Ordering::Relaxed)) as f64
}

/// The bar window, or null while there is none.
pub fn hwnd() -> HWND {
    HWND(HWND_BAR.load(Ordering::SeqCst) as *mut _)
}

/// Whether the bar should exist for this config: switched on, and the dock is not on the top edge.
pub fn wanted(cfg: &crate::config::Config) -> bool {
    cfg.topbar && crate::settings::edge_name(cfg) != "top"
}

fn place(hwnd: HWND) {
    if PLACING.swap(true, Ordering::SeqCst) {
        return; // SETPOS / SetWindowPos can re-enter through the subclass
    }
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    let height = (BAR_CSS * zoom() * dpi as f64 / 96.0).round() as i32;
    let want = super::appbar::query_top(hwnd, super::primary_monitor(), height);
    let mut last = PLACED.lock().unwrap_or_else(|e| e.into_inner());
    if super::needs_place(*last, want, dpi) {
        let rc = super::appbar::set_pos_top(hwnd, want);
        *last = Some((want, dpi));
        log::info!("[topbar] placed at {},{} {}x{}", rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top);
        unsafe {
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top, SWP_NOACTIVATE);
        }
    }
    drop(last);
    PLACING.store(false, Ordering::SeqCst);
}

unsafe extern "system" fn subclass(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize), // a bar never takes the focus
        m if m == super::appbar::CALLBACK && wp.0 as u32 == ABN_POSCHANGED => place(hwnd),
        WM_DPICHANGED | WM_DISPLAYCHANGE => place(hwnd),
        _ => {}
    }
    unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
}

fn build(app: &AppHandle) -> Result<(), String> {
    if app.get_webview_window(LABEL).is_some() {
        return Ok(());
    }
    let w = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html#topbar".into()))
        .title("Aterya top bar")
        .additional_browser_args(crate::BROWSER_ARGS)
        .transparent(true)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .shadow(false)
        .focusable(false)
        .visible(false)
        .inner_size(800.0, BAR_CSS)
        .build()
        .map_err(|e| e.to_string())?;
    let h = w.hwnd().map_err(|e| e.to_string())?.0 as isize;
    w.run_on_main_thread(move || {
        crate::nocaption::apply(h);
        let hwnd = HWND(h as *mut _);
        // Blurred glass behind the bar, like the macOS menu bar (square corners: it is a full-width strip).
        crate::shell::glass::apply_popup(hwnd, 0.8, 0.0);
        crate::popup::keep_glass_active(hwnd);
        if let Some(w) = APP_FOR_ZOOM.get().and_then(|a| a.get_webview_window(LABEL)) {
            let _ = w.set_zoom(zoom());
        }
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0) as isize);
            let _ = SetWindowSubclass(hwnd, Some(subclass), 78, 0);
        }
        *PLACED.lock().unwrap_or_else(|e| e.into_inner()) = None;
        place(hwnd);
        HWND_BAR.store(h, Ordering::SeqCst);
        if super::is_visible() {
            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOWNA);
            }
            crate::shell::glass::popup_fade(hwnd, true);
        }
    })
    .map_err(|e| e.to_string())
}

fn remove(app: &AppHandle) {
    teardown();
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.close();
    }
}

static APP_FOR_ZOOM: std::sync::OnceLock<AppHandle> = std::sync::OnceLock::new();

/// The size setting changed: zoom the page and make the window (and its reservation) that much taller.
pub fn apply_scale(app: &AppHandle) {
    let cfg = crate::config::Config::load(&crate::config::config_path());
    SCALE.store((crate::settings::topbar_scale(&cfg) as f32).to_bits(), Ordering::Relaxed);
    let a = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(w) = a.get_webview_window(LABEL) {
            let _ = w.set_zoom(zoom());
            if let Ok(h) = w.hwnd() {
                *PLACED.lock().unwrap_or_else(|e| e.into_inner()) = None;
                place(h);
            }
        }
    });
}

/// Builds or removes the bar to match the config. Not from the setup closure (building windows there deadlocks).
pub fn apply(app: &AppHandle) {
    let _ = APP_FOR_ZOOM.set(app.clone());
    let cfg = crate::config::Config::load(&crate::config::config_path());
    SCALE.store((crate::settings::topbar_scale(&cfg) as f32).to_bits(), Ordering::Relaxed);
    if wanted(&cfg) {
        if let Err(e) = build(app) {
            log::warn!("[topbar] could not build: {e}");
        }
    } else {
        remove(app);
    }
}

/// Gives the bar's work area back. Idempotent: safe from every exit path.
pub fn teardown() {
    let h = HWND_BAR.swap(0, Ordering::SeqCst);
    if h != 0 {
        super::appbar::unregister_top(HWND(h as *mut _));
    }
}

/// The bar follows the dock: hidden while a fullscreen app owns the screen.
pub fn set_visible(visible: bool) {
    let h = HWND_BAR.load(Ordering::SeqCst);
    if h != 0 {
        unsafe {
            let _ = ShowWindow(HWND(h as *mut _), if visible { SW_SHOWNA } else { SW_HIDE });
        }
        if visible {
            crate::shell::glass::popup_fade(HWND(h as *mut _), true);
        }
    }
}
