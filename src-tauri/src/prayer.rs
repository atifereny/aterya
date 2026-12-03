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
