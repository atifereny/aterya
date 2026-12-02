//! Now playing via Windows GlobalSystemMediaTransportControls (SMTC).
use crate::state::Hub;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::{OnceLock, mpsc::{Sender, channel}};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
use windows::{
    Foundation::TypedEventHandler,
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager_,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Storage::Streams::{DataReader, IRandomAccessStreamReference},
    Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx},
};

const MAX_ART_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MediaState {
    pub title: String,
    pub artist: String,
    pub art_data_url: Option<String>,
    pub playing: bool,
}

fn is_playing(s: Status) -> bool {
    s == Status::Playing
}

/// A session without a title is treated as no session.
fn build_state(title: String, artist: String, art_data_url: Option<String>, playing: bool) -> Option<MediaState> {
    if title.trim().is_empty() {
        return None;
    }
    Some(MediaState { title, artist, art_data_url, playing })
}

/// Oversized or empty images yield no art.
fn to_data_url(mime: &str, bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() || bytes.len() > MAX_ART_BYTES {
        return None;
    }
    let mime = if mime.is_empty() { "image/png" } else { mime };
    Some(format!("data:{mime};base64,{}", STANDARD.encode(bytes)))
}

fn read_art(r: &IRandomAccessStreamReference) -> Option<String> {
    let stream = r.OpenReadAsync().ok()?.join().ok()?;
    let size = usize::try_from(stream.Size().ok()?).ok()?;
    if size == 0 || size > MAX_ART_BYTES {
        return None;
    }
    let mime = stream.ContentType().map(|s| s.to_string()).unwrap_or_default();
    let reader = DataReader::CreateDataReader(&stream).ok()?;
    reader.LoadAsync(size as u32).ok()?.join().ok()?;
    let mut buf = vec![0u8; size];
    reader.ReadBytes(&mut buf).ok()?;
    to_data_url(&mime, &buf)
}

/// What the worker was told since it last ran.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct Pending {
    session: bool,
    props: bool,
    playback: bool,
}

#[derive(Debug, Clone, Copy)]
enum Sig {
    Session,
    Props,
    Playback,
}

/// Bursts of signals collapse into one refresh.
fn coalesce(sigs: impl IntoIterator<Item = Sig>) -> Pending {
    let mut p = Pending::default();
    for s in sigs {
        match s {
            Sig::Session => p.session = true,
            Sig::Props => p.props = true,
            Sig::Playback => p.playback = true,
        }
    }
    p
}

/// A playback-only change reuses the cached title/artist/art.
fn needs_props_read(p: Pending, have_cache: bool) -> bool {
    p.session || p.props || !have_cache
}

/// Art is re-read only for a new track, or when the last read found none (thumbnail may arrive late).
fn needs_art_reload(cached: Option<&(String, String, bool)>, title: &str, artist: &str) -> bool {
    match cached {
        Some((t, a, has_art)) => t != title || a != artist || !has_art,
        None => true,
    }
}

type Token = Option<i64>;

#[derive(Default)]
struct Worker {
    session: Option<(Session, Token, Token)>,
    /// (title, artist, art) of the last read, so playback-only changes do not touch the thumbnail.
    cache: Option<(String, String, Option<String>)>,
    last_emitted: Option<Option<MediaState>>,
}

impl Worker {
    fn unsubscribe(&mut self) {
        if let Some((old, a, b)) = self.session.take() {
            if let Some(a) = a {
                let _ = old.RemoveMediaPropertiesChanged(a);
            }
            if let Some(b) = b {
                let _ = old.RemovePlaybackInfoChanged(b);
            }
        }
    }

    fn subscribe(&mut self, manager: &Manager_, tx: &Sender<Sig>) {
        self.unsubscribe();
        self.cache = None;
        if let Ok(s) = manager.GetCurrentSession() {
            let t = tx.clone();
            let a = s.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                let _ = t.send(Sig::Props);
                Ok(())
            }));
            let t = tx.clone();
            let b = s.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                let _ = t.send(Sig::Playback);
                Ok(())
            }));
            // Each token is kept on its own so a half-failed subscribe is still cleaned up.
            self.session = Some((s, a.ok(), b.ok()));
        }
    }

    fn read(&mut self, manager: &Manager_, p: Pending) -> Option<MediaState> {
        let session = manager.GetCurrentSession().ok()?;
        let playing = session.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).map(is_playing).unwrap_or(false);
        if needs_props_read(p, self.cache.is_some()) {
            let props = session.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
            let title = props.Title().ok()?.to_string();
            let artist = props.Artist().map(|s| s.to_string()).unwrap_or_default();
            let cached = self.cache.as_ref().map(|(t, a, art)| (t.clone(), a.clone(), art.is_some()));
            let art = if needs_art_reload(cached.as_ref(), &title, &artist) {
                props.Thumbnail().ok().and_then(|t| read_art(&t))
            } else {
                self.cache.as_ref().and_then(|c| c.2.clone())
            };
            self.cache = Some((title, artist, art));
        }
        let (title, artist, art) = self.cache.clone()?;
        build_state(title, artist, art, playing)
    }

    fn refresh(&mut self, manager: &Manager_, tx: &Sender<Sig>, app: &AppHandle, p: Pending) {
        if p.session {
            self.subscribe(manager, tx);
        }
        let state = self.read(manager, p);
        if self.last_emitted.as_ref() != Some(&state) {
            app.state::<Hub>().emit("media://changed", state.clone());
            self.last_emitted = Some(state);
        }
    }
}

static MANAGER: OnceLock<Manager_> = OnceLock::new();

pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let manager = match Manager_::RequestAsync().and_then(|o| o.join()) {
            Ok(m) => m,
            Err(e) => {
                log::warn!("media manager unavailable: {e}");
                return;
            }
        };
        let _ = MANAGER.set(manager.clone());
        let (tx, rx) = channel::<Sig>();
        let t = tx.clone();
        // Handlers only signal; all blocking WinRT reads happen on this worker thread.
        let _token = manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
            let _ = t.send(Sig::Session);
            Ok(())
        }));
        let mut w = Worker::default();
        w.refresh(&manager, &tx, &app, Pending { session: true, ..Pending::default() });
        // Loop keeps the manager and session subscriptions alive for the app's lifetime.
        while let Ok(first) = rx.recv() {
            let p = coalesce(std::iter::once(first).chain(rx.try_iter()));
            w.refresh(&manager, &tx, &app, p);
        }
    });
}

/// One app that is playing (or paused on) something, as the top bar shows it.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MediaSession {
    /// The app's SourceAppUserModelId: what the commands below take.
    pub id: String,
    pub name: String,
    pub title: String,
    pub artist: String,
    pub art_data_url: Option<String>,
    pub playing: bool,
    /// The app's own icon (data URL), empty until one was found.
    pub icon: String,
}

/// "Spotify.exe" -> "Spotify"; "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify" -> "Spotify"; "chrome.exe" -> "Chrome".
pub fn session_name(id: &str) -> String {
    let base = id.rsplit('!').next().unwrap_or(id);
    let base = base.strip_suffix(".exe").or_else(|| base.strip_suffix(".EXE")).unwrap_or(base);
    let base = base.rsplit('.').next().unwrap_or(base);
    let mut c = base.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// Last read of a session: (title, artist, art, reads of the art that found none).
type Seen = (String, String, Option<String>, u8);

/// Reads every media session once a second: the top bar shows all of them and lets the user pick.
pub fn start_sessions(app: AppHandle) {
    std::thread::spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let mut seen: HashMap<String, Seen> = HashMap::new();
        let mut icons: HashMap<String, (String, Instant)> = HashMap::new();
        let mut last: Option<Vec<MediaSession>> = None;
        loop {
            std::thread::sleep(Duration::from_millis(1000));
            let Some(manager) = MANAGER.get() else { continue };
            let Ok(list) = manager.GetSessions() else { continue };
            let mut out: Vec<MediaSession> = Vec::new();
            for s in list {
                let Ok(id) = s.SourceAppUserModelId().map(|i| i.to_string()) else { continue };
                let Ok(props) = s.TryGetMediaPropertiesAsync().and_then(|o| o.join()) else { continue };
                let title = props.Title().map(|t| t.to_string()).unwrap_or_default();
                if title.trim().is_empty() {
                    continue;
                }
                let artist = props.Artist().map(|a| a.to_string()).unwrap_or_default();
                let playing = s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).map(is_playing).unwrap_or(false);
                let old = seen.get(&id);
                let same = old.is_some_and(|o| o.0 == title && o.1 == artist);
                let tries = if same { old.map_or(0, |o| o.3) } else { 0 };
                // A new track reads its picture; a track without one is retried a few times (it may arrive late).
                let art = if !same || (old.is_some_and(|o| o.2.is_none()) && tries < 4) {
                    props.Thumbnail().ok().and_then(|t| read_art(&t))
                } else {
                    old.and_then(|o| o.2.clone())
                };
                let tries = if art.is_none() { tries.saturating_add(1) } else { 0 };
                seen.insert(id.clone(), (title.clone(), artist.clone(), art.clone(), tries));
                let ic = icons.entry(id.clone()).or_insert_with(|| (String::new(), Instant::now() - Duration::from_secs(60)));
                if ic.0.is_empty() && ic.1.elapsed() > Duration::from_secs(5) {
                    ic.1 = Instant::now();
                    ic.0 = crate::mixer::source_path(&id).map(|p| crate::apps::icons::icon_for(&p, None)).unwrap_or_default();
                }
                out.push(MediaSession { name: session_name(&id), icon: ic.0.clone(), id, title, artist, art_data_url: art, playing });
            }
            if last.as_ref() != Some(&out) {
                log::info!("[media] sessions: {}", out.iter().map(|m| format!("{} ({}) -> audio {}", m.id, if m.playing { "playing" } else { "paused" }, crate::mixer::source_path(&m.id).unwrap_or_else(|| "none".into()))).collect::<Vec<_>>().join(" | "));
                app.state::<Hub>().emit("media://sessions", out.clone());
                last = Some(out);
            }
        }
    });
}

fn find_session(id: &str) -> Result<Session, String> {
    let manager = MANAGER.get().ok_or("media not ready")?;
    let list = manager.GetSessions().map_err(|e| e.to_string())?;
    for s in list {
        if s.SourceAppUserModelId().is_ok_and(|i| i.to_string() == id) {
            return Ok(s);
        }
    }
    Err("session gone".into())
}

/// Previous, play/pause or next of one app's session.
#[tauri::command]
pub async fn media_session_control(id: String, action: String) -> Result<(), String> {
    if !matches!(action.as_str(), "prev" | "toggle" | "next") {
        return Err(format!("unknown media action: {action}"));
    }
    tauri::async_runtime::spawn_blocking(move || {
        let s = find_session(&id)?;
        match action.as_str() {
            "prev" => s.TrySkipPreviousAsync(),
            "toggle" => s.TryTogglePlayPauseAsync(),
            _ => s.TrySkipNextAsync(),
        }
        .map_err(|e| e.to_string())?;
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
pub struct AppVolume {
    pub volume: u8,
    pub muted: bool,
}

/// The volume of the app behind a session; None when its audio session cannot be found.
#[tauri::command]
pub async fn media_volume_get(id: String) -> Option<AppVolume> {
    tauri::async_runtime::spawn_blocking(move || crate::mixer::source_volume(&id).map(|(volume, muted)| AppVolume { volume, muted }))
        .await
        .ok()
        .flatten()
}

#[tauri::command]
pub async fn media_volume_set(id: String, value: u8) -> bool {
    tauri::async_runtime::spawn_blocking(move || crate::mixer::source_set(&id, Ok(value))).await.unwrap_or(false)
}

#[tauri::command]
pub async fn media_mute_set(id: String, muted: bool) -> bool {
    tauri::async_runtime::spawn_blocking(move || crate::mixer::source_set(&id, Err(muted))).await.unwrap_or(false)
}

/// Async so the WinRT call stays off the UI thread.
#[tauri::command]
pub async fn media_control(action: String) -> Result<(), String> {
    if !matches!(action.as_str(), "prev" | "toggle" | "next") {
        return Err(format!("unknown media action: {action}"));
    }
    tauri::async_runtime::spawn_blocking(move || {
        let manager = MANAGER.get().ok_or("media not ready")?;
        let session = manager.GetCurrentSession().map_err(|e| e.to_string())?;
        match action.as_str() {
            "prev" => session.TrySkipPreviousAsync(),
            "toggle" => session.TryTogglePlayPauseAsync(),
            _ => session.TrySkipNextAsync(),
        }
        .map_err(|e| e.to_string())?;
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_playing_status_is_playing() {
        assert!(is_playing(Status::Playing));
        assert!(!is_playing(Status::Paused));
        assert!(!is_playing(Status::Stopped));
    }

    #[test]
    fn empty_title_means_no_session() {
        assert_eq!(build_state("  ".into(), "a".into(), None, true), None);
        let s = build_state("t".into(), "a".into(), None, false).unwrap();
        assert_eq!((s.title.as_str(), s.playing), ("t", false));
    }

    #[test]
    fn data_url_defaults_mime_and_caps_size() {
        assert_eq!(to_data_url("", &[1, 2, 3]).unwrap(), "data:image/png;base64,AQID");
        assert!(to_data_url("image/jpeg", &[1]).unwrap().starts_with("data:image/jpeg;"));
        assert_eq!(to_data_url("image/png", &vec![0; MAX_ART_BYTES + 1]), None);
        assert_eq!(to_data_url("image/png", &[]), None);
    }

    #[test]
    fn signals_coalesce() {
        assert_eq!(coalesce([Sig::Props, Sig::Props, Sig::Playback]), Pending { session: false, props: true, playback: true });
        assert_eq!(coalesce([]), Pending::default());
    }

    #[test]
    fn playback_only_skips_props_read() {
        let pb = Pending { playback: true, ..Pending::default() };
        assert!(!needs_props_read(pb, true));
        assert!(needs_props_read(pb, false));
        assert!(needs_props_read(Pending { props: true, ..pb }, true));
    }

    #[test]
    fn art_reloads_only_on_new_track_or_missing_art() {
        let c = ("t".to_string(), "a".to_string(), true);
        assert!(!needs_art_reload(Some(&c), "t", "a"));
        assert!(needs_art_reload(Some(&c), "t2", "a"));
        assert!(needs_art_reload(Some(&("t".into(), "a".into(), false)), "t", "a"));
        assert!(needs_art_reload(None, "t", "a"));
    }

    #[test]
    fn session_names() {
        assert_eq!(session_name("Spotify.exe"), "Spotify");
        assert_eq!(session_name("chrome.exe"), "Chrome");
        assert_eq!(session_name("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), "Spotify");
        assert_eq!(session_name("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"), "ZuneMusic");
    }

    #[test]
    fn unknown_action_is_err() {
        let r = tauri::async_runtime::block_on(media_control("bogus".into()));
        assert!(r.is_err());
    }
}
