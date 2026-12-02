//! Blurred backdrop behind the pill: a DirectComposition visual painted with the host backdrop
//! brush (the same DWM blur Windows acrylic uses) and clipped by an anti-aliased rounded-rect
//! geometry. A slightly larger window region keeps clicks outside the pill going to windows below.
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::core::{w, Interface, PCWSTR};
use windows::System::DispatcherQueueController;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionRoundedRectangleGeometry, Compositor, SpriteVisual};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_HOSTBACKDROPBRUSH, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::{CreateRectRgn, CreateRoundRectRgn, SetWindowRgn};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::{CreateDispatcherQueueController, DispatcherQueueOptions, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_STYLE, MA_NOACTIVATE, STYLESTRUCT, WM_SIZE,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WINDOW_STYLE, WM_ENDSESSION, WM_MOUSEACTIVATE,
    WM_NCACTIVATE, WM_SETTINGCHANGE, WM_STYLECHANGING, WS_CAPTION, WS_MAXIMIZEBOX, WS_MINIMIZEBOX,
    WS_SYSMENU,
};
use windows_core::BOOL;
use windows_numerics::{Vector2, Vector3};

const CAPTION_BITS: WINDOW_STYLE = WINDOW_STYLE(WS_CAPTION.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0);

unsafe extern "system" fn subclass(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, on_blur: usize) -> LRESULT {
    match msg {
        WM_STYLECHANGING if wp.0 as i32 == GWL_STYLE.0 => {
            let ss = unsafe { &mut *(lp.0 as *mut STYLESTRUCT) };
            ss.styleNew &= !CAPTION_BITS.0;
        }
        // End of the Windows session: tao answers this by exiting the process from inside DefWindowProc, so
        // anything that has to happen first (taskbar back, WebView2 children stopped) must happen before it.
        WM_ENDSESSION if wp.0 != 0 => super::end_session(),
        // A taskbar must never take focus from the app the user is in (WS_EX_NOACTIVATE comes from
        // `focusable: false` in tauri.conf.json; this covers clicks routed through the webview).
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        // lParam -1: let activation change without DefWindowProc painting the inactive frame over the pill.
        WM_NCACTIVATE => return unsafe { DefSubclassProc(hwnd, msg, wp, LPARAM(-1)) },
        WM_SETTINGCHANGE if lp.0 != 0 && unsafe { PCWSTR(lp.0 as _).to_string() }.is_ok_and(|s| s == "ImmersiveColorSet") => {
            let blur = set_blur(hwnd);
            let on_blur: fn(bool) = unsafe { std::mem::transmute(on_blur) };
            on_blur(blur);
        }
        _ => {
            let r = unsafe { DefSubclassProc(hwnd, msg, wp, lp) };
            super::on_message(hwnd, msg, wp, lp); // AppBar, DPI, display, session, TaskbarCreated
            return r;
        }
    }
    unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
}

static BLUR: AtomicBool = AtomicBool::new(false);
/// Fill 0: hide the blur entirely so the desktop shows through.
static CLEAR: AtomicBool = AtomicBool::new(false);

/// Main thread only.
pub fn set_clear(fill: f32) {
    CLEAR.store(fill < 0.01, Ordering::Relaxed);
    // The blur layer brings its own gray tint: fade it in with the fill, so low values are nearly clear rather than jumping from none to a frosted bar.
    BACKDROP.with_borrow(|b| {
        if let Some(b) = b {
            let _ = b.visual.SetOpacity((fill / 0.3).clamp(0.0, 1.0));
        }
    });
    set_blur(HWND(std::ptr::null_mut()));
}

/// Whether DWM blur is live behind the pill (false: frontend should paint an opaque pill).
pub fn blur_active() -> bool {
    BLUR.load(Ordering::Relaxed)
}

fn transparency_enabled() -> bool {
    let (mut v, mut n) = (1u32, 4u32);
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("EnableTransparency"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n))
    };
    r.is_err() || v != 0 // missing value means the default, which is on
}

/// Composition objects; they live on the window's (main) thread.
struct Backdrop {
    _queue: Option<DispatcherQueueController>,
    _target: DesktopWindowTarget,
    visual: SpriteVisual,
    shape: CompositionRoundedRectangleGeometry,
    /// How strong a popup's blur is when shown (0 = none, 1 = full); the dock does not use it.
    level: std::cell::Cell<f32>,
}

thread_local! {
    static BACKDROP: RefCell<Option<Backdrop>> = const { RefCell::new(None) };
}

/// `own_queue`: make the thread's dispatcher queue (the dock does; popups share the one it made on the main thread).
fn create_backdrop(hwnd: HWND, own_queue: bool) -> windows::core::Result<Backdrop> {
    let opts = DispatcherQueueOptions {
        dwSize: size_of::<DispatcherQueueOptions>() as u32,
        threadType: DQTYPE_THREAD_CURRENT,
        apartmentType: DQTAT_COM_NONE,
    };
    let queue = if own_queue { Some(unsafe { CreateDispatcherQueueController(opts)? }) } else { None }; // Compositor needs one on this thread
    let compositor = Compositor::new()?;
    // Not topmost: the visual sits under the WebView2 child, so the CSS pill paints over the blur.
    let target = unsafe { compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd, false)? };
    let visual = compositor.CreateSpriteVisual()?;
    visual.SetBrush(&compositor.CreateHostBackdropBrush()?)?;
    let shape = compositor.CreateRoundedRectangleGeometry()?;
    visual.SetClip(&compositor.CreateGeometricClipWithGeometry(&shape)?)?; // anti-aliased edge
    target.SetRoot(&visual)?;
    Ok(Backdrop { _queue: queue, _target: target, visual, shape, level: std::cell::Cell::new(1.0) })
}

/// Blur on when "Transparency effects" is on and the backdrop exists; otherwise the frontend
/// paints a solid pill. Must run on the window's thread.
fn set_blur(_hwnd: HWND) -> bool {
    let want = transparency_enabled();
    let blur = BACKDROP.with_borrow(|b| b.as_ref().is_some_and(|b| b.visual.SetIsVisible(want && !CLEAR.load(Ordering::Relaxed)).is_ok())) && want;
    log::info!("[glass] transparency effects {}, blur {}", if want { "on" } else { "off" }, blur);
    BLUR.store(blur, Ordering::Relaxed);
    blur
}

/// Blur (re-checked live on theme changes, reported through `on_blur`), dark mode,
/// and an empty region until the pill is measured. Must run on the window's thread.
pub fn apply(hwnd: HWND, on_blur: fn(bool)) {
    unsafe {
        // tao keeps WS_CAPTION on undecorated windows (and re-applies it on focus changes); with the
        // WM_NCACTIVATE override this stops an inactive frame being painted as a light band on the pill.
        let _ = SetWindowSubclass(hwnd, Some(subclass), 1, on_blur as usize);
        SetWindowLongPtrW(hwnd, GWL_STYLE, GetWindowLongPtrW(hwnd, GWL_STYLE) & !(CAPTION_BITS.0 as isize));
        let flags = SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, flags);
        let on = BOOL(1);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &on as *const _ as _, 4);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as _, 4);
        match create_backdrop(hwnd, true) {
            Ok(b) => BACKDROP.set(Some(b)),
            Err(e) => log::warn!("[glass] no composition backdrop ({e}); solid pill"),
        }
        set_blur(hwnd);
        // Nothing visible (or clickable) until the frontend reports the pill bounds.
        SetWindowRgn(hwnd, Some(CreateRectRgn(0, 0, 0, 0)), true);
    }
}

thread_local! {
    /// Popup windows with the dock's glass behind their page, by window handle.
    static POPUPS: RefCell<HashMap<isize, Backdrop>> = RefCell::new(HashMap::new());
}

/// Sizes a popup's blur to its window. `radius` is the corner radius in CSS px.
fn fit_popup(hwnd: HWND, radius: f32) {
    let mut rc = windows::Win32::Foundation::RECT::default();
    if unsafe { GetClientRect(hwnd, &mut rc) }.is_err() {
        return;
    }
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    let rad = phys(radius as f64, dpi) as f32;
    let size = Vector2 { X: (rc.right - rc.left) as f32, Y: (rc.bottom - rc.top) as f32 };
    POPUPS.with_borrow(|m| {
        if let Some(b) = m.get(&(hwnd.0 as isize)) {
            let _ = b.visual.SetSize(size);
            let _ = b.shape.SetSize(size);
            let _ = b.shape.SetCornerRadius(Vector2 { X: rad, Y: rad });
        }
    });
}

/// Keeps a popup's blur the size of its window. `radius` (reference data) is the corner radius in CSS px, as f32 bits.
unsafe extern "system" fn popup_subclass(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, radius: usize) -> LRESULT {
    let r = unsafe { DefSubclassProc(hwnd, msg, wp, lp) };
    if msg == WM_SIZE {
        fit_popup(hwnd, f32::from_bits(radius as u32));
    }
    r
}

/// Fades a popup's blur in or out on the compositor (the page fades itself with CSS; both take `FADE_MS`). Main thread only.
pub fn popup_fade(hwnd: HWND, show: bool) {
    const FADE_MS: i64 = if true { 200 } else { 0 };
    POPUPS.with_borrow(|m| {
        let Some(b) = m.get(&(hwnd.0 as isize)) else { return };
        let go = || -> windows::core::Result<()> {
            let anim = b.visual.Compositor()?.CreateScalarKeyFrameAnimation()?;
            anim.InsertKeyFrame(1.0, if show { b.level.get() } else { 0.0 })?;
            anim.SetDuration(windows::Foundation::TimeSpan { Duration: FADE_MS * 10_000 })?;
            if show {
                b.visual.SetOpacity(0.0)?;
            }
            b.visual.StartAnimation(&windows::core::HSTRING::from("Opacity"), &anim)
        };
        let _ = go();
    });
}

/// Sets how strong a popup's blur is (0 = clear glass, 1 = full), live. Main thread only.
pub fn popup_set_level(hwnd: HWND, level: f32) {
    POPUPS.with_borrow(|m| {
        if let Some(b) = m.get(&(hwnd.0 as isize)) {
            b.level.set(level);
            if unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(hwnd) }.as_bool() {
                let _ = b.visual.StopAnimation(&windows::core::HSTRING::from("Opacity"));
                let _ = b.visual.SetOpacity(level);
            }
        }
    });
}

/// Puts the dock's blurred glass behind a popup's page (the page paints its tint and border over it). `level` is the
/// blur strength (0 = clear glass, 1 = full), `radius_css` the page's corner radius. Returns whether the blur is on.
/// Main thread only.
pub fn apply_popup(hwnd: HWND, level: f32, radius_css: f64) -> bool {
    unsafe {
        let on = BOOL(1);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &on as *const _ as _, 4);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as _, 4);
        match create_backdrop(hwnd, false) {
            Ok(b) => {
                let _ = b.visual.SetOpacity(0.0); // faded in when the popup opens (`popup_fade`)
                let _ = b.visual.SetIsVisible(transparency_enabled());
                b.level.set(level);
                POPUPS.with_borrow_mut(|m| m.insert(hwnd.0 as isize, b));
                let _ = SetWindowSubclass(hwnd, Some(popup_subclass), 2, (radius_css as f32).to_bits() as usize);
                fit_popup(hwnd, radius_css as f32); // the window may already have its size
                log::info!("[glass] popup backdrop on (level {level}, blur {})", transparency_enabled());
                true
            }
            Err(e) => {
                log::warn!("[glass] no popup backdrop ({e})");
                false
            }
        }
    }
}

/// CSS px -> physical px at `dpi`.
fn phys(css: f64, dpi: u32) -> f64 {
    css * dpi as f64 / 96.0
}

/// Hit region margin (physical px) around the pill. GDI regions are aliased; keeping the region's
/// stair-step this far outside the anti-aliased clip makes it invisible (only transparent pixels).
const HIT_SLACK: i32 = 2;

/// Place the blur behind the pill (a rounded rect at the window's top, or bottom for a top dock) and make the same
/// area, plus HIT_SLACK, the window's hit region. All arguments are CSS px. Window's thread only.
pub fn set_region(hwnd: HWND, x: f64, y: f64, width: f64, height: f64, radius: f64) {
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    let z = super::zoom();
    let (l, t, w, h, r) = (phys(x, dpi) * z, phys(y, dpi) * z, phys(width, dpi) * z, phys(height, dpi) * z, phys(radius, dpi) * z);
    BACKDROP.with_borrow(|b| {
        if let Some(b) = b {
            let size = Vector2 { X: w as f32, Y: h as f32 };
            let _ = b.visual.SetOffset(Vector3 { X: l as f32, Y: t as f32, Z: 0.0 });
            let _ = b.visual.SetSize(size);
            let _ = b.shape.SetSize(size);
            let _ = b.shape.SetCornerRadius(Vector2 { X: r as f32, Y: r as f32 });
        }
    });
    let s = HIT_SLACK;
    let (l, rgt, top, bot, d) = (l.floor() as i32 - s, (l + w).ceil() as i32 + s, t.floor() as i32 - s, (t + h).ceil() as i32 + s, (2.0 * r).round() as i32 + 2 * s);
    unsafe {
        SetWindowRgn(hwnd, Some(CreateRoundRectRgn(l, top, rgt + 1, bot + 1, d, d)), true); // system owns the region
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn css_to_physical() {
        assert_eq!(super::phys(64.0, 96), 64.0);
        assert_eq!(super::phys(64.0, 144), 96.0);
        assert_eq!(super::phys(22.0, 120), 27.5);
    }
}
