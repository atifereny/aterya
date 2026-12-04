//! Brightness per display: external monitors over DDC/CI, the laptop panel over WMI.
//! Displays are numbered left to right (then top to bottom), the way they sit on the desk.
use serde::Serialize;
use std::sync::Mutex;
use windows::Win32::{
    Devices::Display::{
        DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR, GetPhysicalMonitorsFromHMONITOR,
        SetMonitorBrightness, PHYSICAL_MONITOR,
    },
    Foundation::{LPARAM, RECT},
    Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW},
};
use windows_core::BOOL;

/// Calls to the monitors are slow and must not overlap.
static BUSY: Mutex<()> = Mutex::new(());

/// Index of the laptop panel (WMI); DDC monitors are 0, 1, 2... in screen order.
const INTERNAL: usize = 1000;

#[derive(Serialize)]
pub struct Display {
    /// Position in the left-to-right order; also what `brightness_set` takes.
    index: usize,
    percent: u32,
    /// The screen's model as its EDID names it ("VG27AQML1A"); empty when unknown.
    name: String,
}

/// The monitor name stored in an EDID block: the 0xFC descriptor among the four at offset 54.
pub fn edid_name(edid: &[u8]) -> Option<String> {
    for i in 0..4 {
        let d = edid.get(54 + i * 18..54 + (i + 1) * 18)?;
        if d[0] == 0 && d[1] == 0 && d[2] == 0 && d[3] == 0xFC {
            let text: String = d[5..18].iter().take_while(|&&b| b != b'\n' && b != 0).map(|&b| b as char).collect();
            let t = text.trim();
            return (!t.is_empty()).then(|| t.to_string());
        }
    }
    None
}

fn hklm_binary(path: &str, name: &str) -> Option<Vec<u8>> {
    use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_BINARY, RegGetValueW};
    use windows::core::HSTRING;
    let (p, n) = (HSTRING::from(path), HSTRING::from(name));
    let mut size = 0u32;
    unsafe {
        if RegGetValueW(HKEY_LOCAL_MACHINE, &p, &n, RRF_RT_REG_BINARY, None, None, Some(&mut size)).is_err() || size == 0 {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        RegGetValueW(HKEY_LOCAL_MACHINE, &p, &n, RRF_RT_REG_BINARY, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut size)).ok().ok()?;
        buf.truncate(size as usize);
        Some(buf)
    }
}

/// The EDID of the first instance of a monitor model ("DELA0C0") that has one.
fn model_edid(model: &str) -> Option<Vec<u8>> {
    use windows::Win32::System::Registry::{HKEY, HKEY_LOCAL_MACHINE, KEY_READ, RegCloseKey, RegEnumKeyExW, RegOpenKeyExW};
    use windows::core::{HSTRING, PWSTR};
    let base = format!(r"SYSTEM\CurrentControlSet\Enum\DISPLAY\{model}");
    unsafe {
        let mut hk = HKEY::default();
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, &HSTRING::from(base.as_str()), None, KEY_READ, &mut hk).is_err() {
            return None;
        }
        let mut found = None;
        for i in 0.. {
            let mut buf = [0u16; 256];
            let mut n = buf.len() as u32;
            if RegEnumKeyExW(hk, i, Some(PWSTR(buf.as_mut_ptr())), &mut n, None, None, None, None).is_err() {
                break;
            }
            let inst = String::from_utf16_lossy(&buf[..n as usize]);
            if let Some(b) = hklm_binary(&format!(r"{base}\{inst}\Device Parameters"), "EDID") {
                found = Some(b);
                break;
            }
        }
        let _ = RegCloseKey(hk);
        found
    }
}

/// Names of the screens in the same order the brightness list uses (the user's screen numbering).
fn screen_names() -> Vec<String> {
    let all = crate::shell::monitors();
    crate::shell::numbered()
        .iter()
        .map(|dev| {
            all.iter()
                .find(|m| &m.device == dev)
                .and_then(|m| m.id.split('-').next().map(str::to_string))
                .and_then(|model| model_edid(&model))
                .and_then(|e| edid_name(&e))
                .unwrap_or_default()
        })
        .collect()
}

unsafe extern "system" fn collect(h: HMONITOR, _: HDC, _: *mut RECT, lp: LPARAM) -> BOOL {
    unsafe { (*(lp.0 as *mut Vec<HMONITOR>)).push(h) };
    BOOL(1)
}

/// Opens every DDC-capable physical monitor (ordered by screen position), runs `f`, closes them.
fn with_all<R>(f: impl FnOnce(&[PHYSICAL_MONITOR]) -> R) -> R {
    let mut hs: Vec<HMONITOR> = vec![];
    let mut all: Vec<PHYSICAL_MONITOR> = vec![];
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(collect), LPARAM(&mut hs as *mut _ as isize));
        // Screen numbers as the user set them in Aterya (default: left to right).
        let order = crate::shell::numbered();
        let pos = |h: &HMONITOR| {
            let mut mi = MONITORINFOEXW::default();
            mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            let _ = GetMonitorInfoW(*h, &mut mi as *mut _ as *mut MONITORINFO);
            let n = mi.szDevice.iter().position(|&c| c == 0).unwrap_or(mi.szDevice.len());
            let dev = String::from_utf16_lossy(&mi.szDevice[..n]);
            (order.iter().position(|d| *d == dev).unwrap_or(usize::MAX), mi.monitorInfo.rcMonitor.left, mi.monitorInfo.rcMonitor.top)
        };
        hs.sort_by_key(pos);
        for h in hs {
            let mut n = 0u32;
            if GetNumberOfPhysicalMonitorsFromHMONITOR(h, &mut n).is_err() || n == 0 {
                continue;
            }
            let mut ms = vec![PHYSICAL_MONITOR::default(); n as usize];
            if GetPhysicalMonitorsFromHMONITOR(h, &mut ms).is_ok() {
                all.extend(ms);
            }
        }
        let r = f(&all);
        let _ = DestroyPhysicalMonitors(&all);
        r
    }
}

/// (min, current, max) of one monitor, None when it does not answer DDC/CI.
fn read(m: &PHYSICAL_MONITOR) -> Option<(u32, u32, u32)> {
    let (mut lo, mut cur, mut hi) = (0u32, 0u32, 0u32);
    let ok = unsafe { GetMonitorBrightness(m.hPhysicalMonitor, &mut lo, &mut cur, &mut hi) } != 0;
    (ok && hi > lo).then_some((lo, cur, hi))
}

fn powershell(script: &str) -> Option<String> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .creation_flags(0x0800_0000)
        .output()
        .ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The laptop panel's brightness, None on desktops.
fn internal_get() -> Option<u32> {
    powershell("(Get-CimInstance -Namespace root/wmi -ClassName WmiMonitorBrightness -ErrorAction Stop).CurrentBrightness")?.parse().ok()
}

fn get_blocking() -> Vec<Display> {
    let _g = BUSY.lock().unwrap();
    let names = screen_names();
    let mut v: Vec<Display> = with_all(|ms| {
        ms.iter()
            .enumerate()
            .filter_map(|(index, m)| {
                read(m).map(|(lo, cur, hi)| {
                    remember(index, lo, hi);
                    Display { index, percent: cur.saturating_sub(lo) * 100 / (hi - lo), name: names.get(index).cloned().unwrap_or_default() }
                })
            })
            .collect()
    });
    if let Some(percent) = internal_get() {
        v.push(Display { index: INTERNAL, percent, name: "Dahili ekran".into() });
    }
    v
}

/// (min, max) of each monitor's brightness range by index, learned on the first read: a change then needs no read.
static RANGES: std::sync::Mutex<Vec<Option<(u32, u32)>>> = std::sync::Mutex::new(Vec::new());

fn remember(index: usize, lo: u32, hi: u32) {
    let mut r = RANGES.lock().unwrap_or_else(|e| e.into_inner());
    if r.len() <= index {
        r.resize(index + 1, None);
    }
    r[index] = Some((lo, hi));
}

fn set_blocking(index: usize, pct: u32) {
    let _g = BUSY.lock().unwrap();
    let pct = pct.min(100);
    if index == INTERNAL {
        let _ = powershell(&format!(
            "Get-CimInstance -Namespace root/wmi -ClassName WmiMonitorBrightnessMethods -ErrorAction Stop | Invoke-CimMethod -MethodName WmiSetBrightness -Arguments @{{Timeout=1;Brightness={pct}}}"
        ));
        return;
    }
    let known = RANGES.lock().unwrap_or_else(|e| e.into_inner()).get(index).copied().flatten();
    with_all(|ms| {
        if let Some(m) = ms.get(index) {
            let range = known.or_else(|| read(m).map(|(lo, _, hi)| (lo, hi)));
            if let Some((lo, hi)) = range {
                remember(index, lo, hi);
                unsafe { SetMonitorBrightness(m.hPhysicalMonitor, lo + pct * (hi - lo) / 100) };
            }
        }
    });
}

/// Every display that answers, in screen order. The laptop panel (if any) comes last.
#[tauri::command]
pub async fn brightness_get() -> Vec<Display> {
    tauri::async_runtime::spawn_blocking(get_blocking).await.unwrap_or_default()
}

#[tauri::command]
pub async fn brightness_set(index: usize, percent: u32) {
    let _ = tauri::async_runtime::spawn_blocking(move || set_blocking(index, percent)).await;
}

#[cfg(test)]
mod tests {
    use super::edid_name;

    #[test]
    fn edid_monitor_name_is_read_from_the_fc_descriptor() {
        let mut e = vec![0u8; 128];
        let at = 54 + 18; // the second descriptor
        e[at + 3] = 0xFC;
        e[at + 5..at + 5 + 10].copy_from_slice(b"VG27AQML1A");
        e[at + 15] = b'\n';
        assert_eq!(edid_name(&e).as_deref(), Some("VG27AQML1A"));
        assert_eq!(edid_name(&vec![0u8; 128]), None, "no name descriptor");
        assert_eq!(edid_name(&[0u8; 10]), None, "too short");
    }
}
