//! Ist eine Aufnahme gesichert – und warum?
//!
//! Dashcams sichern Aufnahmen, indem sie sie in eigene Ordner legen, umbenennen oder schreibschützen. Die Konventionen
//! unterscheiden sich je Hersteller; [`einordnen`] wertet den Pfad aus, [`tesla_event_lesen`] die `event.json`, die
//! Tesla zu jeder gesicherten Aufnahme schreibt.
//!
//! Bekannte Konventionen:
//! - **Tesla:** `TeslaCam/RecentClips` (Ringpuffer), `SavedClips/<zeit>/` (gesichert), `SentryClips/<zeit>/`
//!   (Wächter-Modus), je Ereignis eine `event.json` mit Grund.
//! - **Viofo:** `Movie` (Daueraufnahme), `RO` (schreibgeschützt = gesichert), `Parking` (Parkmodus).
//! - **Thinkware:** `cont_rec`, `evt_rec` (G-Sensor), `manual_rec`, `sos_rec`, `parking_rec`, `motion_timelapse_rec`.
//! - **BlackVue:** Buchstabe vor der Perspektive im Namen (`…_NF.mp4`): N normal, E Ereignis, M manuell, P Parkmodus
//!   (Bewegung), I Erschütterung im Parkmodus.
//! - **allgemein:** Ordner wie `Event`, `Emergency`, `Protected`, `Locked`, `Saved`, `SOS`, `Parking`.

use serde::{Deserialize, Serialize};
use std::path::Path;

/// Sicherungszustand einer Aufnahme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sicherung {
    /// Daueraufnahme im Ringpuffer – wird von der Kamera überschrieben.
    Ungesichert,
    Gesichert,
    /// Aufnahme im Parkmodus (von der Kamera meist ebenfalls aufbewahrt).
    Parkmodus,
}

/// Grund einer Sicherung, soweit bekannt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "art", content = "text")]
pub enum Grund {
    /// Knopf an der Kamera, Bildschirm, App.
    Manuell,
    /// G-Sensor / Aufprall während der Fahrt.
    GSensor,
    /// Tesla: Hupe.
    Hupe,
    /// Wächter-/Parkmodus: Objekt oder Bewegung erkannt.
    ObjektErkannt,
    /// Wächter-/Parkmodus: Erschütterung.
    Erschuetterung,
    Notfall,
    /// Vom Nutzer im Programm nachgesichert (mit eigenem Text).
    Nachgesichert(String),
    /// Grund laut Kamera, nicht zugeordnet (Rohwert).
    Sonstiger(String),
}

/// Ergebnis der Einordnung.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Einordnung {
    pub sicherung: Sicherung,
    pub grund: Option<Grund>,
    /// Woran es erkannt wurde, z. B. `ordner:RO`, `blackvue:E`, `tesla:SentryClips`, `schreibschutz`.
    pub merkmal: String,
}

impl Einordnung {
    fn neu(sicherung: Sicherung, grund: Option<Grund>, merkmal: impl Into<String>) -> Self {
        Self { sicherung, grund, merkmal: merkmal.into() }
    }
}

/// Ordnet eine Datei anhand ihres Pfads ein. `schreibgeschuetzt` = Schreibschutz-Flag der Datei (Viofo und andere
/// markieren gesicherte Dateien so).
pub fn einordnen(pfad: &Path, schreibgeschuetzt: bool) -> Einordnung {
    let teile: Vec<String> = pfad.iter().map(|t| t.to_string_lossy().to_lowercase()).collect();
    let ordner = &teile[..teile.len().saturating_sub(1)];
    let datei = pfad.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();

    // Tesla
    for t in ordner.iter().rev() {
        match t.as_str() {
            "savedclips" => return Einordnung::neu(Sicherung::Gesichert, None, "tesla:SavedClips"),
            "sentryclips" => {
                return Einordnung::neu(Sicherung::Gesichert, Some(Grund::ObjektErkannt), "tesla:SentryClips");
            }
            "recentclips" => return Einordnung::neu(Sicherung::Ungesichert, None, "tesla:RecentClips"),
            "trackclips" | "trackmode" => return Einordnung::neu(Sicherung::Gesichert, None, "tesla:TrackMode"),
            _ => {}
        }
    }
    // Ordner (nächster zuerst)
    for t in ordner.iter().rev() {
        let e = match t.as_str() {
            "ro" | "locked" | "lock" | "protected" | "protect" | "saved" | "read_only" | "readonly" => {
                Some((Sicherung::Gesichert, None))
            }
            "evt_rec" | "event" | "events" | "emergency" | "emer" | "impact" | "evt" => {
                Some((Sicherung::Gesichert, Some(Grund::GSensor)))
            }
            "manual_rec" | "manual" => Some((Sicherung::Gesichert, Some(Grund::Manuell))),
            "sos_rec" | "sos" | "urgent" => Some((Sicherung::Gesichert, Some(Grund::Notfall))),
            "parking_rec" | "parking" | "park" | "parked" | "motion_timelapse_rec" => {
                Some((Sicherung::Parkmodus, None))
            }
            "movie" | "normal" | "cont_rec" | "loop" | "video" | "dcim" | "recentclips" => None,
            _ => None,
        };
        if let Some((s, g)) = e {
            return Einordnung::neu(s, g, format!("ordner:{t}"));
        }
    }
    // BlackVue: JJJJMMTT_hhmmss_<Art><Perspektive>
    if let Some((art, _)) = blackvue_art(&datei) {
        let e = match art {
            'N' => None,
            'E' => Some((Sicherung::Gesichert, Some(Grund::GSensor))),
            'M' => Some((Sicherung::Gesichert, Some(Grund::Manuell))),
            'P' => Some((Sicherung::Parkmodus, Some(Grund::ObjektErkannt))),
            'I' => Some((Sicherung::Parkmodus, Some(Grund::Erschuetterung))),
            _ => None,
        };
        if let Some((s, g)) = e {
            return Einordnung::neu(s, g, format!("blackvue:{art}"));
        }
    }
    if schreibgeschuetzt {
        return Einordnung::neu(Sicherung::Gesichert, None, "schreibschutz");
    }
    Einordnung::neu(Sicherung::Ungesichert, None, "")
}

/// BlackVue-Dateiname (Stamm ohne Endung) `20261127_161411_EF` → Art und Perspektive (`E`, `F`); auch zum Erkennen
/// der Kameraart.
pub fn blackvue_art(stamm: &str) -> Option<(char, char)> {
    let teile: Vec<&str> = stamm.split('_').collect();
    let [datum, zeit, code] = teile[..] else { return None };
    let ok = datum.len() == 8 && zeit.len() == 6 && datum.bytes().chain(zeit.bytes()).all(|b| b.is_ascii_digit());
    let mut c = code.chars();
    let (art, persp) = (c.next()?, c.next()?);
    (ok && c.next().is_none() && art.is_ascii_uppercase() && "FRIO".contains(persp)).then_some((art, persp))
}

/// Inhalt einer Tesla-`event.json`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TeslaEreignis {
    /// Zeitpunkt des Auslösens (Ortszeit des Fahrzeugs), z. B. `2026-11-28T17:42:09`.
    pub zeit: Option<String>,
    pub ort: Option<String>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub grund: Grund,
    /// Grund im Wortlaut der Datei.
    pub grund_roh: String,
    pub kamera: Option<String>,
}

#[derive(Deserialize)]
struct EventJson {
    timestamp: Option<String>,
    city: Option<String>,
    est_lat: Option<serde_json::Value>,
    est_lon: Option<serde_json::Value>,
    reason: Option<String>,
    camera: Option<serde_json::Value>,
}

fn zahl(v: Option<&serde_json::Value>) -> Option<f64> {
    match v? {
        serde_json::Value::Number(n) => n.as_f64(),
        serde_json::Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// Tesla-Grund → [`Grund`]. Bekannte Bausteine werden erkannt, alles andere bleibt im Wortlaut erhalten.
pub fn tesla_grund(roh: &str) -> Grund {
    let r = roh.to_lowercase();
    if r.contains("honk") {
        Grund::Hupe
    } else if r.contains("sentry") && (r.contains("accel") || r.contains("bump") || r.contains("impact")) {
        Grund::Erschuetterung
    } else if r.contains("sentry") {
        Grund::ObjektErkannt
    } else if r.contains("user_interaction") || r.contains("dashcam") || r.contains("save") {
        Grund::Manuell
    } else if r.contains("collision") || r.contains("emergency") || r.contains("crash") {
        Grund::Notfall
    } else {
        Grund::Sonstiger(roh.to_owned())
    }
}

/// `event.json` aus einem Tesla-Ereignisordner lesen.
pub fn tesla_event_lesen(text: &str) -> Option<TeslaEreignis> {
    let e: EventJson = serde_json::from_str(text).ok()?;
    let grund_roh = e.reason.unwrap_or_default();
    Some(TeslaEreignis {
        zeit: e.timestamp.filter(|s| !s.is_empty()),
        ort: e.city.filter(|s| !s.trim().is_empty()),
        lat: zahl(e.est_lat.as_ref()),
        lon: zahl(e.est_lon.as_ref()),
        grund: tesla_grund(&grund_roh),
        grund_roh,
        kamera: e.camera.map(|c| match c {
            serde_json::Value::String(s) => s,
            x => x.to_string(),
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(p: &str) -> (Sicherung, Option<Grund>) {
        let x = einordnen(Path::new(p), false);
        (x.sicherung, x.grund)
    }

    #[test]
    fn hersteller() {
        use Sicherung::*;
        assert_eq!(e("/media/VIOFO/DCIM/Movie/2026_1127_160211_0123F.MP4"), (Ungesichert, None));
        assert_eq!(e("/media/VIOFO/DCIM/Movie/RO/2026_1127_161411_0129F.MP4"), (Gesichert, None));
        assert_eq!(e("/media/VIOFO/DCIM/Parking/2026_1130_221503_0244F.MP4"), (Parkmodus, None));
        assert_eq!(
            e("E:/TeslaCam/SentryClips/2026-11-30_22-15-03/2026-11-30_22-14-03-front.mp4"),
            (Gesichert, Some(Grund::ObjektErkannt))
        );
        assert_eq!(e("/TeslaCam/SavedClips/2026-11-28_17-42-09/2026-11-28_17-41-03-back.mp4"), (Gesichert, None));
        assert_eq!(e("/TeslaCam/RecentClips/2026-11-28_17-41-03-front.mp4"), (Ungesichert, None));
        assert_eq!(e("/sd/evt_rec/REC_2026_11_27_16_14_11_F.MP4"), (Gesichert, Some(Grund::GSensor)));
        assert_eq!(e("/sd/manual_rec/x.MP4"), (Gesichert, Some(Grund::Manuell)));
        assert_eq!(e("/sd/Record/20261127_161411_EF.mp4"), (Gesichert, Some(Grund::GSensor)));
        assert_eq!(e("/sd/Record/20261127_161411_NR.mp4"), (Ungesichert, None));
        assert_eq!(e("/sd/Record/20261127_161411_IF.mp4"), (Parkmodus, Some(Grund::Erschuetterung)));
        assert_eq!(e("/sd/Protected/clip.mp4"), (Gesichert, None));
        assert_eq!(e("/sd/Ereignisse_eventual/clip.mp4"), (Ungesichert, None));
        assert_eq!(einordnen(Path::new("/sd/clip.mp4"), true).merkmal, "schreibschutz");
    }

    #[test]
    fn tesla_event() {
        let t = r#"{"timestamp":"2026-11-28T17:42:09","city":"Musterstadt","est_lat":"51.5012","est_lon":"7.4801",
                    "reason":"user_interaction_honk","camera":"0"}"#;
        let e = tesla_event_lesen(t).unwrap();
        assert_eq!(e.grund, Grund::Hupe);
        assert_eq!(e.lat, Some(51.5012));
        assert_eq!(e.kamera.as_deref(), Some("0"));
        assert_eq!(tesla_grund("sentry_aware_object_detection"), Grund::ObjektErkannt);
        assert_eq!(tesla_grund("user_interaction_dashcam_icon_tapped"), Grund::Manuell);
        assert_eq!(tesla_grund("neuer_grund"), Grund::Sonstiger("neuer_grund".into()));
        assert!(tesla_event_lesen("kein json").is_none());
    }

    #[test]
    fn blackvue_namen() {
        assert_eq!(blackvue_art("20261127_161411_NF"), Some(('N', 'F')));
        assert_eq!(blackvue_art("20261127_161411_PR"), Some(('P', 'R')));
        assert_eq!(blackvue_art("2026_1127_161411_0001F"), None);
        assert_eq!(blackvue_art("20261127_161411_NX"), None);
    }
}
