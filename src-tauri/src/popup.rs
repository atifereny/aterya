//! A small popup window next to the dock (calendar, ...): built hidden, shown at an icon on a click, closed when
//! it loses focus. One `Popup` per window; the page tells its content height so the window fits it.
use serde::Serialize;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use windows::Win32::Foundation::RECT;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::*;

const ABOVE_DOCK_CSS: f64 = 8.0;
const SET_FLAGS_NONE: SET_WINDOW_POS_FLAGS = SET_WINDOW_POS_FLAGS(0);

/// Gives a popup window that manages itself (outside `Popup`) the glass. Main thread, once, after the window exists.
pub fn glass_init(hwnd: isize) {
    let level = crate::panel::level(crate::settings::current().map_or(0.5, |c| crate::settings::panel_opacity(&c)));
    crate::shell::glass::apply_popup(windows::Win32::Foundation::HWND(hwnd as *mut _), level, 18.0);
}

/// Fades a self-managed popup's glass out when it closes.
pub fn glass_fade_out(app: &AppHandle, label: &'static str) {
    if let Some(Ok(h)) = app.get_webview_window(label).map(|w| w.hwnd()) {
        let hv = h.0 as isize;
        let _ = app.run_on_main_thread(move || crate::shell::glass::popup_fade(windows::Win32::Foundation::HWND(hv as *mut _), false));
    }
}

/// Every hover popup that was built (they register in `warm`): a right click anywhere closes the open ones.
static HOVER_CARDS: Mutex<Vec<&'static Popup>> = Mutex::new(Vec::new());

/// Closes every hover popup that is open. Main thread.
pub fn hide_hover_cards(app: &AppHandle) {
    let list = HOVER_CARDS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    for p in list {
        if p.is_open() {
            p.hide(app);
        }
    }
}

#[tauri::command]
pub fn hover_close(app: AppHandle) {
    let a = app.clone();
    let _ = app.run_on_main_thread(move || hide_hover_cards(&a));
}

/// Hover popups never take the focus, and Windows draws the backdrop of an inactive window flat. Telling the window
/// it is active (without making it the foreground window) keeps the glass blurred.
unsafe extern "system" fn keep_active(hwnd: windows::Win32::Foundation::HWND, msg: u32, wp: windows::Win32::Foundation::WPARAM, lp: windows::Win32::Foundation::LPARAM, _: usize, _: usize) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::UI::Shell::DefSubclassProc;
    if msg == WM_NCACTIVATE {
        return unsafe { DefSubclassProc(hwnd, msg, windows::Win32::Foundation::WPARAM(1), windows::Win32::Foundation::LPARAM(-1)) };
    }
    unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
}

/// Main thread only.
pub fn keep_glass_active(hwnd: windows::Win32::Foundation::HWND) {
    unsafe {
        let _ = windows::Win32::UI::Shell::SetWindowSubclass(hwnd, Some(keep_active), 91, 0);
        let _ = SendMessageW(hwnd, WM_NCACTIVATE, Some(windows::Win32::Foundation::WPARAM(1)), Some(windows::Win32::Foundation::LPARAM(-1)));
    }
}

/// Brings `hwnd` to the foreground even when the process has not been given input (a keyboard shortcut opened it):
/// the window that has the focus is asked to share its input queue for a moment.
pub fn take_focus(hwnd: windows::Win32::Foundation::HWND) {
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let fg = GetForegroundWindow();
        if fg == hwnd {
            return;
        }
        let (me, other) = (GetCurrentThreadId(), GetWindowThreadProcessId(fg, None));
        let linked = other != 0 && other != me && AttachThreadInput(me, other, true).as_bool();
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
        if linked {
            let _ = AttachThreadInput(me, other, false);
        }
    }
}

pub struct Popup {
    /// Window label and the page hash (`index.html#<label>`).
    pub label: &'static str,
    width_css: i32,
    /// Event telling the page it opened (true) or closed (false).
    open_event: &'static str,
    open: AtomicBool,
    /// Content height (CSS px) the page last asked for; the popup opens at that size.
    last_h: AtomicI32,
    /// The widget's position along the dock, physical px.
    icon: AtomicI32,
    /// A blur closes the popup before the click that caused it arrives: a close just now makes that click the closing one.
    closed_at: Mutex<Option<Instant>>,
    /// Blurred glass behind the page, like the dock.
    glass: bool,
    /// Opened by hovering (not by a click): shown without taking the focus, so it does not close on a blur.
    hover: bool,
    /// The pointer is over the bar's trigger / over the popup (hover popups).
    bar_over: AtomicBool,
    card_over: AtomicBool,
}

#[derive(Serialize, Clone)]
struct Open(bool);

impl Popup {
    pub const fn new(label: &'static str, width_css: i32, open_event: &'static str) -> Self {
        Self { label, width_css, open_event, open: AtomicBool::new(false), last_h: AtomicI32::new(0), icon: AtomicI32::new(0), closed_at: Mutex::new(None), glass: false, hover: false, bar_over: AtomicBool::new(false), card_over: AtomicBool::new(false) }
    }

    /// This popup opens on hover and never takes the focus.
    pub const fn hover(mut self) -> Self {
        self.hover = true;
        self
    }

    /// This popup gets the dock's glass behind its page.
    pub const fn glass(mut self) -> Self {
        self.glass = true;
        self
    }

    pub fn ensure(&'static self, app: &AppHandle) -> Result<WebviewWindow, String> {
        if let Some(w) = app.get_webview_window(self.label) {
            return Ok(w);
        }
        let w = WebviewWindowBuilder::new(app, self.label, WebviewUrl::App(format!("index.html#{}", self.label).into()))
            .title("")
            .additional_browser_args(crate::BROWSER_ARGS)
            .transparent(true)
            .decorations(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .shadow(false)
            .focusable(!self.hover)
            .visible(false)
            .inner_size(self.width_css as f64, 300.0)
            .build()
            .map_err(|e| e.to_string())?;
        let h = w.hwnd().map_err(|e| e.to_string())?.0 as isize;
        let glass = self.glass;
        let hover = self.hover;
        w.run_on_main_thread(move || {
            crate::nocaption::apply(h);
            if hover {
                // Clicks reach the page, but the window never becomes the active one.
                unsafe {
                    let hw = windows::Win32::Foundation::HWND(h as *mut _);
                    let ex = GetWindowLongPtrW(hw, GWL_EXSTYLE);
                    SetWindowLongPtrW(hw, GWL_EXSTYLE, ex | (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0) as isize);
                    keep_glass_active(hw);
                }
            }
            if glass {
                glass_init(h);
            }
        })
        .map_err(|e| e.to_string())?;
        let app2 = app.clone();
        w.on_window_event(move |e| {
            if matches!(e, WindowEvent::Focused(false)) {
                // The focus moving inside the popup (from its window to its page) is reported as a blur too: not a reason to close.
                if unsafe { GetForegroundWindow() } == windows::Win32::Foundation::HWND(h as *mut _) {
                    return;
                }
                self.hide(&app2);
            }
        });
        Ok(w)
    }

    /// Builds the (hidden) window ahead of its first use.
    pub fn warm(&'static self, app: &AppHandle) {
        if self.hover {
            let mut g = HOVER_CARDS.lock().unwrap_or_else(|e| e.into_inner());
            if !g.iter().any(|p| std::ptr::eq(*p, self)) {
                g.push(self);
            }
        }
        let _ = self.ensure(app);
    }

    pub fn is_open(&self) -> bool {
        self.open.load(Ordering::SeqCst)
    }

    pub fn hide(&'static self, app: &AppHandle) {
        if self.open.swap(false, Ordering::SeqCst) {
            *self.closed_at.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
        }
        let _ = app.emit(self.open_event, Open(false).0);
        if self.glass {
            if let Some(Ok(h)) = app.get_webview_window(self.label).map(|w| w.hwnd()) {
                let hv = h.0 as isize;
                let _ = app.run_on_main_thread(move || crate::shell::glass::popup_fade(windows::Win32::Foundation::HWND(hv as *mut _), false));
            }
        }
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(190)); // the page fades out first
            if self.open.load(Ordering::SeqCst) {
                return;
            }
            let a = app.clone();
            let _ = app.run_on_main_thread(move || {
                if let Some(Ok(h)) = a.get_webview_window(self.label).map(|w| w.hwnd()) {
                    if !self.open.load(Ordering::SeqCst) {
                        unsafe {
                            let _ = ShowWindow(h, SW_HIDE);
                        }
                    }
                }
            });
        });
    }

    fn place(&'static self, app: &AppHandle, height_css: f64, activate: bool) -> Result<(), String> {
        let win = self.ensure(app)?;
        let me = win.hwnd().map_err(|e| e.to_string())?;
        let dock = crate::shell::anchor_hwnd();
        let k = unsafe { GetDpiForWindow(dock) }.max(96) as f64 / 96.0;
        let px = |v: f64| (v * k).round() as i32;
        let (w, h) = (px(self.width_css as f64), px(height_css.clamp(56.0, 1100.0)));
        let mut dr = RECT::default();
        unsafe { GetWindowRect(dock, &mut dr) }.map_err(|e| e.to_string())?;
        let mon = crate::shell::primary_monitor();
        let (x, y) = crate::shell::popup_pos(dr, self.icon.load(Ordering::SeqCst), (w, h), px(if self.hover { 3.0 } else { ABOVE_DOCK_CSS }), px(8.0), mon);
        unsafe {
            let flags = if activate { SWP_SHOWWINDOW | if self.hover { SWP_NOACTIVATE } else { SET_FLAGS_NONE } } else { SWP_NOACTIVATE };
            let _ = SetWindowPos(me, Some(HWND_TOPMOST), x, y, w, h, flags);
            if activate {
                if self.glass {
                    crate::shell::glass::popup_fade(me, true);
                }
                if !self.hover {
                    take_focus(me);
                }
            }
        }
        if activate {
            // Without the focus the page would otherwise stop painting frames (its open animation freezes).
            let _ = win.show();
        }
        Ok(())
    }

    /// The widget was clicked. `icon_cx`: its center along the dock in the dock's CSS px. Opens, or closes when open.
    pub async fn toggle(&'static self, app: AppHandle, icon_cx: f64, default_h: f64) -> Result<(), String> {
        let just_closed = self.closed_at.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|t| t.elapsed() < Duration::from_millis(400));
        if just_closed || self.is_open() {
            *self.closed_at.lock().unwrap_or_else(|e| e.into_inner()) = None;
            let a = app.clone();
            return app.run_on_main_thread(move || self.hide(&a)).map_err(|e| e.to_string());
        }
        let mut dr = RECT::default();
        unsafe { GetWindowRect(crate::shell::anchor_hwnd(), &mut dr) }.map_err(|e| e.to_string())?;
        self.icon.store(crate::shell::along_pos(dr, icon_cx), Ordering::SeqCst);
        self.ensure(&app)?; // build off the main thread: creating a window from inside a main-thread closure deadlocks
        self.open.store(true, Ordering::SeqCst);
        let height = match self.last_h.load(Ordering::SeqCst) {
            0 => default_h,
            h => h as f64,
        };
        let a = app.clone();
        app.run_on_main_thread(move || {
            if let Err(e) = self.place(&a, height, true) {
                log::warn!("[popup] {} place failed: {e}", self.label);
                self.open.store(false, Ordering::SeqCst);
            } else {
                let _ = a.emit(self.open_event, true);
            }
        })
        .map_err(|e| e.to_string())
    }

    /// Pointer events of a hover popup. `who` is "bar" (the trigger) or "card" (the popup itself); `icon_cx` (bar only) is
    /// the trigger's centre along the bar, CSS px. Opens after a short intent delay, closes a grace period after the pointer
    /// left both, so it can cross the gap between them.
    pub async fn hover_event(&'static self, app: AppHandle, who: &str, on: bool, icon_cx: f64, default_h: f64, top: bool) {
        const INTENT: Duration = Duration::from_millis(140);
        const GRACE: Duration = Duration::from_millis(320);
        let nap = |d: Duration| async move {
            let _ = tauri::async_runtime::spawn_blocking(move || std::thread::sleep(d)).await;
        };
        if who == "card" { &self.card_over } else { &self.bar_over }.store(on, Ordering::SeqCst);
        if on && who == "bar" {
            nap(INTENT).await;
            if self.bar_over.load(Ordering::SeqCst) && !self.is_open() {
                crate::shell::set_anchor(top);
                let _ = self.open_hover(app, icon_cx, default_h).await;
            }
        } else if !on {
            nap(GRACE).await;
            if !self.bar_over.load(Ordering::SeqCst) && !self.card_over.load(Ordering::SeqCst) && self.is_open() {
                let a = app.clone();
                let _ = app.run_on_main_thread(move || self.hide(&a));
            }
        }
    }

    /// Opens a hover popup at `icon_cx` (CSS px along the bar the pointer is on) unless it is already open.
    pub async fn open_hover(&'static self, app: AppHandle, icon_cx: f64, default_h: f64) -> Result<(), String> {
        if self.is_open() {
            return Ok(());
        }
        let mut dr = RECT::default();
        unsafe { GetWindowRect(crate::shell::anchor_hwnd(), &mut dr) }.map_err(|e| e.to_string())?;
        self.icon.store(crate::shell::along_pos(dr, icon_cx), Ordering::SeqCst);
        self.ensure(&app)?;
        self.open.store(true, Ordering::SeqCst);
        let height = match self.last_h.load(Ordering::SeqCst) {
            0 => default_h,
            h => h as f64,
        };
        let a = app.clone();
        app.run_on_main_thread(move || {
            if self.place(&a, height, true).is_err() {
                self.open.store(false, Ordering::SeqCst);
            } else {
                let _ = a.emit(self.open_event, true);
            }
        })
        .map_err(|e| e.to_string())
    }

    /// The page's content changed height.
    pub async fn fit(&'static self, app: AppHandle, height: f64) -> Result<(), String> {
        self.last_h.store(height.round() as i32, Ordering::SeqCst);
        if !self.is_open() {
            return Ok(());
        }
        let a = app.clone();
        app.run_on_main_thread(move || {
            let _ = self.place(&a, height, false);
        })
        .map_err(|e| e.to_string())
    }
}
