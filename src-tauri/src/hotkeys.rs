//! Win+1 ... Win+0 open the nth dock app: the Windows taskbar's own shortcut, which the hidden taskbar no longer answers.
//! A low-level keyboard hook swallows the combination so Windows (and the Start menu) never sees it.
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::{
    Foundation::{LPARAM, LRESULT, WPARAM},
    UI::{
        Input::KeyboardAndMouse::{
            GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_CONTROL, VK_LWIN,
            VK_MENU, VK_RWIN, VK_SHIFT,
        },
        WindowsAndMessaging::{
            CallNextHookEx, DispatchMessageW, GetMessageW, SetWindowsHookExW, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG, WH_KEYBOARD_LL,
            WM_KEYDOWN, WM_SYSKEYDOWN,
        },
    },
};

static WIN_DOWN: AtomicBool = AtomicBool::new(false);
static WIN_NUMBERS: AtomicBool = AtomicBool::new(true);
static ALT_SPACE: AtomicBool = AtomicBool::new(true);

/// Takes over which shortcuts are switched on; a switched-off one goes to Windows untouched.
pub fn apply(c: &crate::config::Config) {
    WIN_NUMBERS.store(c.win_numbers.unwrap_or(true), Ordering::Relaxed);
    ALT_SPACE.store(c.alt_space.unwrap_or(true), Ordering::Relaxed);
}

fn held(vk: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(vk.0 as i32) < 0 }
}

/// A harmless key tap while Win is held: Windows then does not open the Start menu when Win is released.
fn cancel_start_menu() {
    let k = |up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0xE8), dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() }, ..Default::default() } },
    };
    unsafe { SendInput(&[k(false), k(true)], size_of::<INPUT>() as i32) };
}

unsafe extern "system" fn hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 {
        let k = unsafe { &*(lp.0 as *const KBDLLHOOKSTRUCT) };
        let down = matches!(wp.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        let vk = k.vkCode;
        // Esc: there is no separate watcher. This hook already runs; while the search card is open it also takes Esc
        // (one flag read per key, nothing at all while the card is closed).
        if vk == 0x1B && crate::search::is_open() {
            if down {
                crate::search::close_from_key();
            }
            return LRESULT(1);
        }
        if vk == 0x20 && ALT_SPACE.load(Ordering::Relaxed) && held(VK_MENU) && !held(VK_SHIFT) && !held(VK_CONTROL) && !WIN_DOWN.load(Ordering::Relaxed) {
            // Alt+Space: the search card (instead of the window menu).
            if down {
                // A harmless key while Alt is held: without it the app in front sees a lone Alt tap when Alt is released,
                // and Chromium-based apps take the focus for their menu (the card then loses it and closes).
                cancel_start_menu();
                crate::search::hotkey();
            }
            return LRESULT(1);
        }
        if k.flags.0 & LLKHF_INJECTED.0 == 0 {
            if vk == VK_LWIN.0 as u32 || vk == VK_RWIN.0 as u32 {
                WIN_DOWN.store(down, Ordering::Relaxed);
            } else if WIN_NUMBERS.load(Ordering::Relaxed) && WIN_DOWN.load(Ordering::Relaxed) && (0x30..=0x39).contains(&vk) && !held(VK_SHIFT) && !held(VK_CONTROL) && !held(VK_MENU) {
                let n = if vk == 0x30 { 9 } else { (vk - 0x31) as usize };
                if let Some(id) = crate::apps::tracker::nth_id(n) {
                    if down {
                        cancel_start_menu();
                        tauri::async_runtime::spawn(async move {
                            let _ = crate::apps::pins::app_click(id).await;
                        });
                    }
                    return LRESULT(1);
                }
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wp, lp) }
}

pub fn start() {
    if let Ok(c) = crate::settings::current() {
        apply(&c);
    }
    std::thread::spawn(|| unsafe {
        if let Err(e) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0) {
            return log::warn!("[hotkeys] keyboard hook failed: {e}");
        }
        log::info!("[hotkeys] keyboard hook active");
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
    });
}
