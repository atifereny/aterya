//! The card the network button of the bar opens: what the connection is, its address, speed and live traffic.
use crate::popup::Popup;
use serde::Serialize;
use tauri::AppHandle;
use windows::Networking::Connectivity::NetworkInformation;
use windows::Networking::HostNameType;

static POPUP: Popup = Popup::new("net", 330, "net://open").glass().hover();

pub fn warm(app: &AppHandle) {
    POPUP.warm(app);
}

/// Pointer over / out of the network button ("bar", on the dock or the top bar: `top`) or the card ("card").
#[tauri::command]
pub async fn net_hover(app: AppHandle, who: String, on: bool, icon_cx: f64, top: bool) {
    POPUP.hover_event(app, &who, on, icon_cx, 330.0, top).await;
}

#[tauri::command]
pub async fn net_fit(app: AppHandle, height: f64) -> Result<(), String> {
    POPUP.fit(app, height).await
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct NetInfo {
    /// "ethernet", "wifi" or "offline".
    pub kind: String,
    /// The connection's name (the Wi-Fi network, or the wired profile).
    pub name: String,
    pub ip: Option<String>,
    /// What the adapter negotiated, Mbit/s.
    pub link_mbps: Option<u64>,
    /// Wi-Fi signal, 0..=5 bars.
    pub signal: Option<u8>,
}

fn read() -> Option<NetInfo> {
    let p = NetworkInformation::GetInternetConnectionProfile().ok()?;
    let ad = p.NetworkAdapter().ok()?;
    let wifi = p.IsWlanConnectionProfile().unwrap_or(false);
    let id = ad.NetworkAdapterId().ok();
    let ip = NetworkInformation::GetHostNames().ok().and_then(|names| {
        names
            .into_iter()
            .find(|h| {
                h.Type().is_ok_and(|t| t == HostNameType::Ipv4)
                    && h.IPInformation().and_then(|i| i.NetworkAdapter()).and_then(|a| a.NetworkAdapterId()).ok() == id
            })
            .and_then(|h| h.CanonicalName().ok())
            .map(|s| s.to_string())
    });
    let bps = ad.OutboundMaxBitsPerSecond().ok().filter(|&b| b > 0);
    Some(NetInfo {
        kind: if wifi { "wifi" } else { "ethernet" }.into(),
        name: p.ProfileName().map(|s| s.to_string()).unwrap_or_default(),
        ip,
        link_mbps: bps.map(|b| b / 1_000_000),
        signal: if wifi { p.GetSignalBars().ok().and_then(|r| r.Value().ok()) } else { None },
    })
}

#[tauri::command]
pub async fn net_info() -> NetInfo {
    tauri::async_runtime::spawn_blocking(|| read().unwrap_or(NetInfo { kind: "offline".into(), ..Default::default() })).await.unwrap_or_default()
}

/// Opens the Windows network settings.
#[tauri::command]
pub fn net_open_settings() {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("cmd").args(["/c", "start", "", "ms-settings:network"]).creation_flags(0x0800_0000).spawn();
}
