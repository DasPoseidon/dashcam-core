//! Begleitdatei `<video>.gps.json` – Telemetrie neben dem Clip, damit sie mit der Datei wandert und nur einmal
//! ausgewertet werden muss.
//!
//! Format 1 (rückwärtskompatibel gehalten):
//!
//! ```json
//! { "kind": "gps-track", "format": 1, "source": "clip.mp4", "count": 2, "speed_unit": "km/h",
//!   "points": [ { "time": "2000-01-01T00:00:00.000", "lat": 51.7, "lon": 8.7, "speed": 50.0,
//!                 "speed_ref": "K", "track": 45.0 } ] }
//! ```
//!
//! Unbekannte Felder bleiben beim Lesen und Schreiben erhalten.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

/// Endung der Begleitdatei, an den vollen Dateinamen angehängt (`clip.mp4` → `clip.mp4.gps.json`).
pub const ENDUNG: &str = ".gps.json";

/// Ein Messpunkt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Punkt {
    /// Zeitstempel (`2000-01-01T00:00:00.222` = 222 ms ab Clipanfang bei `zeitbezug: clip`; sonst echte Zeit).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<String>,
    #[serde(default)]
    pub lat: Option<f64>,
    #[serde(default)]
    pub lon: Option<f64>,
    /// Tempo als Rohwert; Einheit laut `speed_ref` (K = km/h, M = mph, N = Knoten) bzw. `speed_unit`.
    #[serde(default)]
    pub speed: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed_ref: Option<String>,
    /// Kurs in Grad.
    #[serde(default)]
    pub track: Option<f64>,
    #[serde(flatten)]
    pub weitere: Map<String, Value>,
}

/// Inhalt einer Begleitdatei.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Begleitdatei {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    #[serde(default = "art")]
    pub kind: String,
    #[serde(default = "eins")]
    pub format: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Herkunft der Daten, z. B. `tesla-sei`, `novatek`, `exiftool`, `ocr`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quelle: Option<String>,
    /// `clip`: Zeiten ab Anfang **dieser** Datei (Basis 2000-01-01); sonst echte Uhrzeiten.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zeitbezug: Option<String>,
    /// Versatz dieser Datei zum Kamera-Original (ms), z. B. nach einem Zuschnitt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip_offset_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extracted_at: Option<String>,
    #[serde(default)]
    pub count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed_unit: Option<String>,
    /// Ältere Dateien tragen die Tempo-Einheit nur hier statt je Punkt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed_ref: Option<String>,
    #[serde(default)]
    pub points: Vec<Punkt>,
    #[serde(flatten)]
    pub weitere: Map<String, Value>,
}

fn art() -> String {
    "gps-track".into()
}
fn eins() -> u32 {
    1
}

impl Begleitdatei {
    /// Neue Begleitdatei für diese Punkte.
    pub fn neu(source: Option<String>, quelle: &str, points: Vec<Punkt>) -> Self {
        Self {
            app: Some("dashcam-core".into()),
            kind: art(),
            format: 1,
            source,
            quelle: Some(quelle.into()),
            zeitbezug: None,
            clip_offset_ms: None,
            extracted_at: None,
            count: points.len(),
            speed_unit: None,
            speed_ref: None,
            points,
            weitere: Map::new(),
        }
    }

    pub fn lesen(text: &str) -> serde_json::Result<Self> {
        let mut d: Self = serde_json::from_str(text)?;
        // Einheit der Datei auf die Punkte übertragen, wenn sie dort fehlt (ältere Dateien)
        if let Some(r) = d.speed_ref.clone()
            && d.points.iter().all(|p| p.speed_ref.is_none())
        {
            for p in &mut d.points {
                p.speed_ref = Some(r.clone());
            }
        }
        Ok(d)
    }

    pub fn schreiben(&self) -> String {
        let mut d = self.clone();
        d.count = d.points.len();
        serde_json::to_string_pretty(&d).expect("Begleitdatei ist serialisierbar") + "\n"
    }
}

/// Pfad der Begleitdatei zu einem Video.
pub fn pfad_fuer(video: &Path) -> PathBuf {
    let mut s = video.as_os_str().to_owned();
    s.push(ENDUNG);
    PathBuf::from(s)
}

/// Zeitstempel relativ zum Clipanfang im Format der Begleitdatei (`2000-01-01T00:01:02.345`).
pub fn clipzeit(ms: u64) -> String {
    let (h, rest) = (ms / 3_600_000, ms % 3_600_000);
    let (tag, h) = (h / 24, h % 24);
    format!("2000-01-{:02}T{:02}:{:02}:{:02}.{:03}", 1 + tag, h, rest / 60_000, rest % 60_000 / 1000, rest % 1000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rundreise_und_unbekannte_felder() {
        let alt = r#"{"app":"udcc","kind":"gps-track","format":1,"source":"a.mp4","count":1,
            "speed_unit":"roh","speed_ref":"M","kamera":"X1",
            "points":[{"time":"2026:11:28 17:41:41","lat":51.5,"lon":8.7,"speed":31.0,"track":12.5,"sat":7}]}"#;
        let d = Begleitdatei::lesen(alt).unwrap();
        assert_eq!(d.points[0].speed_ref.as_deref(), Some("M"));
        assert_eq!(d.points[0].weitere["sat"], 7);
        assert_eq!(d.weitere["kamera"], "X1");
        let wieder = Begleitdatei::lesen(&d.schreiben()).unwrap();
        assert_eq!(wieder, d);
    }

    #[test]
    fn zeiten_und_pfad() {
        assert_eq!(clipzeit(0), "2000-01-01T00:00:00.000");
        assert_eq!(clipzeit(62_345), "2000-01-01T00:01:02.345");
        assert_eq!(clipzeit(25 * 3_600_000), "2000-01-02T01:00:00.000");
        assert_eq!(pfad_fuer(Path::new("/x/clip.mp4")), Path::new("/x/clip.mp4.gps.json"));
    }
}
