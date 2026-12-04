//! Prayer times (Aladhan, Diyanet method) for the weather city: fetched once a day and kept in memory, shown by the
//! card the top bar's clock opens.
use crate::popup::Popup;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;
use tauri::AppHandle;

static POPUP: Popup = Popup::new("prayer", 340, "prayer://open").glass().hover();

pub fn warm(app: &AppHandle) {
    POPUP.warm(app);
}

/// Pointer over / out of the clock ("bar") or the card ("card").
#[tauri::command]
pub async fn prayer_hover(app: AppHandle, who: String, on: bool, icon_cx: f64) {
    POPUP.hover_event(app, &who, on, icon_cx, 520.0, true).await;
}

#[tauri::command]
pub async fn prayer_fit(app: AppHandle, height: f64) -> Result<(), String> {
    POPUP.fit(app, height).await
}

// ---- the notice ----

static NOTICE: Popup = Popup::new("prayernote", 360, "prayernote://show").glass().hover();

pub fn warm_notice(app: &AppHandle) {
    NOTICE.warm(app);
}

#[tauri::command]
pub async fn prayer_note_fit(app: AppHandle, height: f64) -> Result<(), String> {
    NOTICE.fit(app, height).await
}

/// Payload of the notice: which time, and whether it is the lead-up ("in N minutes") or the time itself.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub key: &'static str,
    pub name: &'static str,
    pub time: String,
    /// 0 at the time; N minutes before it for the lead-up.
    pub minutes_left: u32,
}

/// Shows the card under the bar, centred, for a few seconds (not taking the focus).
fn show_note(app: &AppHandle, note: Note) {
    use tauri::Emitter;
    let app2 = app.clone();
    tauri::async_runtime::spawn(async move {
        crate::shell::set_anchor(true);
        let mon = crate::shell::primary_monitor();
        let cx = ((mon.right - mon.left) as f64 / 2.0) / crate::shell::anchor_k();
        let _ = NOTICE.open_hover(app2.clone(), cx, 80.0).await;
        // The page listens from the first moment; give it the text once it is on screen.
        tokio_nap(250).await;
        let _ = app2.emit("prayernote://data", note);
        tokio_nap(8000).await;
        let a = app2.clone();
        let _ = app2.run_on_main_thread(move || NOTICE.hide(&a));
    });
}

async fn tokio_nap(ms: u64) {
    let _ = tauri::async_runtime::spawn_blocking(move || std::thread::sleep(Duration::from_millis(ms))).await;
}

/// What is due now: the time itself within its minute, or the lead-up `lead` minutes before. `done` holds what was
/// already announced today so nothing is shown twice.
pub fn due(times: &[(&'static str, &'static str, String)], now_min: u32, lead: u32, done: &mut Vec<String>) -> Option<Note> {
    for (key, name, t) in times {
        let Some((h, m)) = t.split_once(':') else { continue };
        let (Ok(h), Ok(m)) = (h.parse::<u32>(), m.parse::<u32>()) else { continue };
        let at = h * 60 + m;
        if now_min == at && !done.iter().any(|d| d == &format!("{key}@0")) {
            done.push(format!("{key}@0"));
            return Some(Note { key, name, time: t.clone(), minutes_left: 0 });
        }
        if lead > 0 && now_min + lead == at && !done.iter().any(|d| d == &format!("{key}@{lead}")) {
            done.push(format!("{key}@{lead}"));
            return Some(Note { key, name, time: t.clone(), minutes_left: lead });
        }
    }
    None
}

/// Checks the clock every 20 seconds; the times come from the same cache the card uses.
pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        let client = match reqwest::blocking::Client::builder().timeout(Duration::from_secs(10)).build() {
            Ok(c) => c,
            Err(_) => return,
        };
        let mut day_key = String::new();
        let mut done: Vec<String> = Vec::new();
        let mut times: Vec<(&'static str, &'static str, String)> = Vec::new();
        std::thread::sleep(Duration::from_secs(20));
        loop {
            let cfg = crate::config::Config::load(&crate::config::config_path());
            if cfg.prayer_notify.unwrap_or(true) {
                use chrono::Timelike;
                let now = chrono::Local::now();
                let today = now.date_naive();
                if day_key != today.to_string() {
                    let (lat, lon) = cfg.weather.lat.zip(cfg.weather.lon).unwrap_or((41.0082, 28.9784));
                    if let Ok(d) = day(&client, today, lat, lon) {
                        times = d.times.iter().map(|t| (t.key, t.name, t.time.clone())).collect();
                        day_key = today.to_string();
                        done.clear();
                    }
                }
                let lead = cfg.prayer_lead.unwrap_or(10).min(60);
                // Güneş (sunrise) is a time of day, not a prayer: no notice for it.
                let list: Vec<_> = times.iter().filter(|t| t.0 != "gunes").cloned().collect();
                if let Some(note) = due(&list, now.hour() * 60 + now.minute(), lead, &mut done) {
                    log::info!("[prayer] notice: {} {} ({} min)", note.name, note.time, note.minutes_left);
                    show_note(&app, note);
                }
            }
            std::thread::sleep(Duration::from_secs(20));
        }
    });
}

/// A test notice, from the settings page.
#[tauri::command]
pub fn prayer_note_test(app: AppHandle) {
    show_note(&app, Note { key: "ikindi", name: "İkindi", time: chrono::Local::now().format("%H:%M").to_string(), minutes_left: 0 });
}

/// The card was clicked: close it.
#[tauri::command]
pub fn prayer_note_close(app: AppHandle) {
    let a = app.clone();
    let _ = app.run_on_main_thread(move || NOTICE.hide(&a));
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Time {
    pub key: &'static str,
    pub name: &'static str,
    /// "HH:MM", local time of the city.
    pub time: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Day {
    /// "YYYY-MM-DD"
    pub date: String,
    pub times: Vec<Time>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Prayer {
    pub city: String,
    pub days: Vec<Day>,
}

const NAMES: [(&str, &str, &str); 6] = [
    ("Fajr", "imsak", "İmsak"),
    ("Sunrise", "gunes", "Güneş"),
    ("Dhuhr", "ogle", "Öğle"),
    ("Asr", "ikindi", "İkindi"),
    ("Maghrib", "aksam", "Akşam"),
    ("Isha", "yatsi", "Yatsı"),
];

/// "06:12 (+03)" -> "06:12"; None when it is not a time.
fn clock(s: &str) -> Option<String> {
    let t: String = s.trim().chars().take(5).collect();
    let (h, m) = t.split_once(':')?;
    (h.len() == 2 && m.len() == 2 && h.parse::<u8>().ok()? < 24 && m.parse::<u8>().ok()? < 60).then_some(t)
}

/// The six times of an Aladhan `timings` answer.
pub fn parse_timings(body: &str) -> Option<Vec<Time>> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    let t = v.get("data")?.get("timings")?;
    NAMES.iter().map(|&(src, key, name)| Some(Time { key, name, time: clock(t.get(src)?.as_str()?)? })).collect()
}

static CACHE: Mutex<Option<HashMap<String, Day>>> = Mutex::new(None);

fn day(client: &reqwest::blocking::Client, date: chrono::NaiveDate, lat: f64, lon: f64) -> Result<Day, String> {
    let key = format!("{date}|{lat:.3}|{lon:.3}");
    if let Some(d) = CACHE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|c| c.get(&key)) {
        return Ok(d.clone());
    }
    let url = format!("https://api.aladhan.com/v1/timings/{}?latitude={lat}&longitude={lon}&method=13", date.format("%d-%m-%Y"));
    let body = client.get(url).send().and_then(|r| r.error_for_status()).and_then(|r| r.text()).map_err(|e| e.to_string())?;
    let times = parse_timings(&body).ok_or("unexpected prayer times answer")?;
    let d = Day { date: date.to_string(), times };
    CACHE.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(key, d.clone());
    Ok(d)
}

/// Today's and tomorrow's times (tomorrow's imsak is the next one after the evening prayer).
#[tauri::command]
pub async fn prayer_times() -> Result<Prayer, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let cfg = crate::config::Config::load(&crate::config::config_path());
        let (lat, lon) = cfg.weather.lat.zip(cfg.weather.lon).unwrap_or((41.0082, 28.9784));
        let client = reqwest::blocking::Client::builder().timeout(Duration::from_secs(10)).build().map_err(|e| e.to_string())?;
        let today = chrono::Local::now().date_naive();
        let days = vec![day(&client, today, lat, lon)?, day(&client, today + chrono::Days::new(1), lat, lon)?];
        Ok(Prayer { city: cfg.weather.city.clone(), days })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notices_fire_once_at_the_time_and_in_the_lead_up() {
        let times = vec![("ogle", "Öğle", "12:55".to_string()), ("ikindi", "İkindi", "15:22".to_string())];
        let mut done = Vec::new();
        assert!(due(&times, 12 * 60 + 40, 10, &mut done).is_none(), "too early");
        let lead = due(&times, 12 * 60 + 45, 10, &mut done).expect("10 minutes before");
        assert_eq!((lead.key, lead.minutes_left), ("ogle", 10));
        assert!(due(&times, 12 * 60 + 45, 10, &mut done).is_none(), "only once");
        let now = due(&times, 12 * 60 + 55, 10, &mut done).expect("at the time");
        assert_eq!(now.minutes_left, 0);
        assert!(due(&times, 12 * 60 + 55, 10, &mut done).is_none());
        assert!(due(&times, 15 * 60 + 12, 0, &mut done).is_none(), "no lead-up when it is off");
        assert!(due(&times, 15 * 60 + 22, 0, &mut done).is_some());
    }

    #[test]
    fn clock_strips_the_zone_suffix() {
        assert_eq!(clock("06:12 (+03)").as_deref(), Some("06:12"));
        assert_eq!(clock("23:59").as_deref(), Some("23:59"));
        assert_eq!(clock("24:00"), None);
        assert_eq!(clock("soon"), None);
    }

    #[test]
    fn timings_parse_in_prayer_order() {
        let body = r#"{"code":200,"data":{"timings":{"Fajr":"06:12 (+03)","Sunrise":"07:44 (+03)","Dhuhr":"12:55 (+03)","Asr":"15:21 (+03)","Maghrib":"17:56 (+03)","Isha":"19:21 (+03)","Imsak":"06:02 (+03)"}}}"#;
        let t = parse_timings(body).unwrap();
        assert_eq!(t.iter().map(|x| x.time.as_str()).collect::<Vec<_>>(), ["06:12", "07:44", "12:55", "15:21", "17:56", "19:21"]);
        assert_eq!(t[0].name, "İmsak");
        assert_eq!(t[5].key, "yatsi");
        assert!(parse_timings(r#"{"data":{"timings":{"Fajr":"06:12"}}}"#).is_none());
    }
}
