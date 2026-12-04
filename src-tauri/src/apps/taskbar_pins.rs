//! Apps pinned to the real Windows taskbar: the shortcuts in `User Pinned\TaskBar`.
//! Read once at start. Ids match the tracker's group ids: the shortcut's AppUserModelID when it has one
//! ("aumid:<id>", also what running windows group under), else its target exe path.
use crate::config::Pin;
use std::{path::PathBuf, time::SystemTime};
use windows::{
    Win32::{
        Storage::EnhancedStorage::PKEY_AppUserModel_ID,
        System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW},
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, IPersistFile, STGM_READ,
            StructuredStorage::PropVariantToStringAlloc,
        },
        UI::Shell::{
            IShellLinkW, PropertiesSystem::{GPS_DEFAULT, IPropertyStore, SHGetPropertyStoreFromParsingName}, ShellLink,
        },
    },
    core::{HSTRING, w},
};

fn dir() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar"))
}

fn aumid(lnk: &str) -> Option<String> {
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreFromParsingName(&HSTRING::from(lnk), None, GPS_DEFAULT).ok()?;
        let pv = store.GetValue(&PKEY_AppUserModel_ID).ok()?;
        let s = PropVariantToStringAlloc(&pv as *const _).ok()?;
        let out = s.to_string().ok();
        CoTaskMemFree(Some(s.0 as *const _));
        out.filter(|s| !s.is_empty())
    }
}

fn target(lnk: &str) -> Option<String> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = windows::core::Interface::cast(&link).ok()?;
        file.Load(&HSTRING::from(lnk), STGM_READ).ok()?;
        let mut buf = [0u16; 520];
        link.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
        let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..n])).filter(|s| !s.is_empty())
    }
}

/// AUMIDs of Store apps inside the taskbar's pin list (the registry value Explorer keeps): the strings shaped
/// "Name_<13 char publisher hash>!App". The list is binary and the strings may sit on odd offsets.
fn store_aumids(blob: &[u8]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for start in 0..2 {
        let units: Vec<u16> = blob.get(start..).unwrap_or_default().chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        let text = String::from_utf16_lossy(&units);
        for s in text.split(|c: char| !(c.is_ascii_alphanumeric() || "._-!".contains(c))) {
            let Some((family, app)) = s.split_once('!') else { continue };
            let hashed = family.rsplit_once('_').is_some_and(|(n, h)| !n.is_empty() && h.len() == 13 && h.chars().all(|c| c.is_ascii_alphanumeric()));
            if hashed && !app.is_empty() && !app.contains('!') && !out.iter().any(|o| o == s) {
                out.push(s.to_string());
            }
        }
    }
    out
}

/// Store apps pinned to the taskbar: Windows 11 writes no shortcut file for them, only this registry value.
fn store_pins() -> Vec<String> {
    let (key, name) = (w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Taskband"), w!("Favorites"));
    let mut buf = vec![0u8; 256 * 1024];
    let mut n = buf.len() as u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_BINARY, None, Some(buf.as_mut_ptr().cast()), Some(&mut n)) };
    if r.is_err() {
        return vec![];
    }
    store_aumids(&buf[..n as usize])
}

/// Cheap change marker for the pins: shortcut names and modified times plus the pinned Store apps, no COM.
pub fn signature() -> String {
    let Some(rd) = dir().and_then(|d| std::fs::read_dir(d).ok()) else { return String::new() };
    let mut v: Vec<String> = rd
        .flatten()
        .map(|e| format!("{}:{:?}", e.file_name().to_string_lossy(), e.metadata().and_then(|m| m.modified()).ok()))
        .collect();
    v.sort();
    v.extend(store_pins());
    v.join("|")
}

/// Taskbar pins, oldest first (the folder keeps no order, pin time is the closest stand-in).
pub fn read() -> Vec<Pin> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let Some(rd) = dir().and_then(|d| std::fs::read_dir(d).ok()) else { return vec![] };
    let mut files: Vec<(SystemTime, String)> = rd
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path().to_string_lossy().into_owned())))
        .collect();
    files.sort();
    let mut ids: Vec<String> = files.into_iter().filter_map(|(_, p)| aumid(&p).map(|a| format!("aumid:{a}")).or_else(|| target(&p))).collect();
    for a in store_pins() {
        let id = format!("aumid:{a}");
        if !ids.iter().any(|i| i.eq_ignore_ascii_case(&id)) {
            ids.push(id);
        }
    }
    ids.into_iter().map(|id| Pin { id }).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn store_apps_are_found_in_the_pin_list() {
        let mut blob = vec![7u8]; // odd offset
        for s in ["", "Claude_pzs8sxrjxfjjc!Claude", "", r"C:\x\a!b.exe", ""] {
            blob.extend(s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
        }
        assert_eq!(super::store_aumids(&blob), ["Claude_pzs8sxrjxfjjc!Claude"]);
    }

    #[test]
    #[ignore]
    fn live_read() {
        println!("{:#?}", super::read());
    }
}
