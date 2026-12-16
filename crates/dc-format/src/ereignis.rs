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
//! - **Vantrue (E-Reihe):** `Normal/`, `Event/`, `Parking/`, Namen `JJJJMMTT_hhmmss_NNNN_<Art>_<Perspektive>.MP4`
//!   mit N normal, E Ereignis, P Parkmodus. Eine Sicherung legt meist zwei Dateien ab (bis zum Auslösen und danach).
//! - **allgemein:** Ordner wie `Event`, `Emergency`, `Protected`, `Locked`, `Saved`, `SOS`, `Parking`. Solche Ordner
//!   nehmen manuelle und G-Sensor-Sicherungen auf – der Grund bleibt dann offen (nicht geraten).
//! - **Foto beim Sichern:** Viele Kameras (Vantrue, 70mai, Viofo u. a.) legen beim Druck auf den Sicherungsknopf
//!   zusätzlich ein Foto ab – ein G-Sensor-Ereignis tut das meist nicht. Ein Foto aus der Zeit einer gesicherten
//!   Aufnahme spricht deshalb für „manuell“, wenn der Ordner den Grund offenlässt ([`foto_spricht_fuer_manuell`]).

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
            "evt_rec" | "impact" => Some((Sicherung::Gesichert, Some(Grund::GSensor))),
            "event" | "events" | "emergency" | "emer" | "evt" => Some((Sicherung::Gesichert, None)),
            "manual_rec" | "manual" => Some((Sicherung::Gesichert, Some(Grund::Manuell))),
            // 70mai: kurze Clips auf Knopfdruck bzw. Sprachbefehl
            "vlog" => Some((Sicherung::Gesichert, Some(Grund::Manuell))),
            "sos_rec" | "sos" | "urgent" => Some((Sicherung::Gesichert, Some(Grund::Notfall))),
            "parking_rec" | "parking" | "park" | "parked" | "motion_timelapse_rec" | "lapse" => {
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
    // Vantrue: JJJJMMTT_hhmmss_NNNN_<Art>_<Perspektive> (auch flach kopiert erkennbar)
    if let Some(art) = vantrue_art(&datei) {
        let e = match art {
            'E' => Some((Sicherung::Gesichert, None)),
            'P' => Some((Sicherung::Parkmodus, None)),
            _ => None,
        };
        if let Some((s, g)) = e {
            return Einordnung::neu(s, g, format!("vantrue:{art}"));
        }
    }
    // 70mai: <Art>JJJJMMTT-hhmmss-NNNNNN<Perspektive> (Ordner Normal/Event/Parking, auch flach kopiert erkennbar)
    if let Some(art) = siebzigmai_art(&datei) {
        let e = match art {
            "EV" => Some(Sicherung::Gesichert),
            "PA" => Some(Sicherung::Parkmodus),
            _ => None,
        };
        if let Some(s) = e {
            return Einordnung::neu(s, None, format!("70mai:{art}"));
        }
    }
    // Viofo: Parkaufnahmen tragen ein „P“ vor der Perspektive (`2026_1130_221503_0244PF`), auch außerhalb des
    // Ordners `Parking` (flach kopiert); ein Ordner wie `RO` hat oben schon entschieden
    if viofo_park(&datei) {
        return Einordnung::neu(Sicherung::Parkmodus, None, "viofo:P");
    }
    if schreibgeschuetzt {
        return Einordnung::neu(Sicherung::Gesichert, None, "schreibschutz");
    }
    Einordnung::neu(Sicherung::Ungesichert, None, "")
}

/// Foto einer Dashcam (JPEG)? Tesla-Vorschaubilder (`thumb.png`) zählen nicht.
pub fn ist_foto(pfad: &Path) -> bool {
    pfad.extension().is_some_and(|e| matches!(e.to_string_lossy().to_lowercase().as_str(), "jpg" | "jpeg"))
}

/// So viele Sekunden vor Beginn bzw. nach Ende einer Aufnahme zählt ein Foto noch zu ihr (Uhr auf die Sekunde,
/// Foto beim Knopfdruck kurz vor dem Schließen der Datei).
pub const FOTO_SPIEL_S: f64 = 3.0;

/// Ist der Grund nur aus einem Ordner geraten, der Sicherungen aller Art aufnimmt (`RO`, `Event`, `Emergency`,
/// Schreibschutz …)? Ausdrückliche Merkmale (Thinkware `evt_rec`, BlackVue `E`, Tesla) bleiben.
pub fn grund_offen(e: &Einordnung) -> bool {
    match e.merkmal.strip_prefix("ordner:") {
        Some(o) => !matches!(o, "evt_rec" | "impact" | "manual_rec" | "sos_rec" | "manual" | "sos" | "urgent"),
        None => e.merkmal == "schreibschutz" || e.merkmal == "vantrue:E",
    }
}

/// Vantrue-Dateiname (Stamm) `20251202_110250_0626_E_A` → Art (`N`, `E`, `P`).
pub fn vantrue_art(stamm: &str) -> Option<char> {
    let teile: Vec<&str> = stamm.split('_').collect();
    let [datum, zeit, nr, art, persp] = teile[..] else { return None };
    let ziffern = |t: &str, n: usize| t.len() == n && t.bytes().all(|b| b.is_ascii_digit());
    let einzeln = |t: &str| t.len() == 1 && t.bytes().all(|b| b.is_ascii_uppercase());
    (ziffern(datum, 8)
        && ziffern(zeit, 6)
        && nr.len() >= 3
        && nr.bytes().all(|b| b.is_ascii_digit())
        && einzeln(art)
        && einzeln(persp))
    .then(|| art.chars().next())
    .flatten()
}

/// Viofo-Parkaufnahme am Namen: `JJJJ_MMTT_hhmmss_NNNN` und dann `P` vor dem Buchstaben der Perspektive.
pub fn viofo_park(stamm: &str) -> bool {
    let teile: Vec<&str> = stamm.split('_').collect();
    let [jahr, tag, zeit, rest] = teile[..] else { return false };
    let ziffern = |t: &str, n: usize| t.len() == n && t.bytes().all(|b| b.is_ascii_digit());
    let nr = rest.trim_end_matches(|c: char| c.is_ascii_uppercase());
    let art = &rest[nr.len()..];
    ziffern(jahr, 4)
        && ziffern(tag, 4)
        && ziffern(zeit, 6)
        && nr.len() >= 3
        && ziffern(nr, nr.len())
        && art.len() == 2
        && art.starts_with('P')
}

/// Art einer 70mai-Datei aus dem Namen (`EV20261011-144610-000968F`): `NO` normal, `EV` Ereignis (G-Sensor oder
/// Knopf), `PA` Parkmodus.
pub fn siebzigmai_art(stamm: &str) -> Option<&str> {
    let (art, rest) = (stamm.get(..2)?, stamm.get(2..)?);
    let teile: Vec<&str> = rest.split('-').collect();
    let [datum, zeit, nr] = teile[..] else { return None };
    let ziffern = |t: &str, n: usize| t.len() == n && t.bytes().all(|b| b.is_ascii_digit());
    let nr = nr.trim_end_matches(|c: char| c.is_ascii_uppercase());
    (matches!(art, "NO" | "EV" | "PA")
        && ziffern(datum, 8)
        && ziffern(zeit, 6)
        && nr.len() >= 4
        && ziffern(nr, nr.len()))
    .then_some(art)
}

/// Gesicherte Aufnahme (`beginn_s` bis `beginn_s + dauer_s`, Zeit wie aus dem Dateinamen) und Zeiten der Fotos
/// (gleiche Uhr, sortiert): Liegt ein Foto in der Aufnahme und lässt der Ordner den Grund offen, gilt sie als
/// manuell gesichert (Merkmal `…+foto`). Gibt zurück, ob sich etwas geändert hat.
pub fn foto_spricht_fuer_manuell(e: &mut Einordnung, beginn_s: f64, dauer_s: f64, fotos: &[i64]) -> bool {
    if e.sicherung != Sicherung::Gesichert || !grund_offen(e) || !matches!(e.grund, None | Some(Grund::GSensor)) {
        return false;
    }
    let (von, bis) = (beginn_s - FOTO_SPIEL_S, beginn_s + dauer_s.max(0.0) + FOTO_SPIEL_S);
    let i = fotos.partition_point(|&f| (f as f64) < von);
    if fotos.get(i).is_none_or(|&f| f as f64 > bis) {
        return false;
    }
    e.grund = Some(Grund::Manuell);
    e.merkmal.push_str("+foto");
    true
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
        // Viofo-Parkaufnahmen am Namen („P“ vor der Perspektive), auch flach kopiert; „RO“ geht vor
        assert_eq!(e("/ablage/2026_1130_221503_0244PF.MP4"), (Parkmodus, None));
        assert_eq!(einordnen(Path::new("/ablage/2026_1130_221503_0244PR.MP4"), false).merkmal, "viofo:P");
        assert_eq!(e("/VIOFO/DCIM/Movie/RO/2026_1130_221503_0244PF.MP4").0, Gesichert);
        assert_eq!(e("/ablage/2026_1130_221503_0244F.MP4"), (Ungesichert, None));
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
        // allgemeiner Ereignis-Ordner: Grund offen; Vantrue auch flach am Namen
        assert_eq!(e("/sd/Event/20251202_110250_0626_E_A.MP4"), (Gesichert, None));
        assert_eq!(e("/ablage/20251202_110250_0626_E_A.MP4"), (Gesichert, None));
        assert_eq!(e("/ablage/20251202_110250_0626_N_B.MP4"), (Ungesichert, None));
        assert_eq!(e("/ablage/20251202_110250_0626_P_A.MP4"), (Parkmodus, None));
        assert_eq!(e("/sd/impact/x.MP4"), (Gesichert, Some(Grund::GSensor)));
        // 70mai: am Namen, auch flach kopiert
        assert_eq!(e("/ablage/EV20260325-091542-000123F.MP4"), (Gesichert, None));
        assert_eq!(e("/ablage/PA20260325-091542-000124F.MP4"), (Parkmodus, None));
        assert_eq!(e("/ablage/NO20260325-091542-000125R.MP4"), (Ungesichert, None));
        assert_eq!(einordnen(Path::new("/ablage/EV20260325-091542-000123F.MP4"), false).merkmal, "70mai:EV");
        assert_eq!(siebzigmai_art("NO20260325-091542-000127F"), Some("NO"));
        assert_eq!(siebzigmai_art("EVENT-2026"), None);
        assert_eq!(e("/70MAI/Normal/Rear/NO20260325-091542-000125R.MP4"), (Ungesichert, None));
        assert_eq!(e("/70MAI/Event/Front/EV20260325-091542-000126F.MP4"), (Gesichert, None));
        assert_eq!(e("/70MAI/Lapse/Front/x.MP4"), (Parkmodus, None));
        assert_eq!(e("/70MAI/Vlog/Front/x.MP4"), (Gesichert, Some(Grund::Manuell)));
        assert_eq!(vantrue_art("20251202_110250_0626_E_A"), Some('E'));
        assert_eq!(vantrue_art("2026_1127_161411_0129F"), None);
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
    fn foto_beim_sichern() {
        let fotos = [1_000, 2_000];
        let mut ev = einordnen(Path::new("/sd/Event/F/clip.mp4"), false);
        assert_eq!(ev.grund, None);
        assert!(foto_spricht_fuer_manuell(&mut ev, 1_990.0, 60.0, &fotos));
        assert_eq!((ev.grund, ev.merkmal.as_str()), (Some(Grund::Manuell), "ordner:event+foto"));
        // kein Foto in der Aufnahme
        let mut ro = einordnen(Path::new("/DCIM/Movie/RO/clip.mp4"), false);
        assert!(!foto_spricht_fuer_manuell(&mut ro, 1_100.0, 60.0, &fotos));
        assert_eq!(ro.grund, None);
        // knapp nach dem Ende
        assert!(foto_spricht_fuer_manuell(&mut ro, 1_900.0, 98.0, &fotos));
        // ausdrückliches Merkmal und ungesicherte Aufnahmen bleiben
        let mut thinkware = einordnen(Path::new("/sd/evt_rec/REC_2026_11_27_16_14_11_F.MP4"), false);
        assert!(!foto_spricht_fuer_manuell(&mut thinkware, 1_990.0, 60.0, &fotos));
        let mut blackvue = einordnen(Path::new("/sd/Record/20261127_161411_EF.mp4"), false);
        assert!(!foto_spricht_fuer_manuell(&mut blackvue, 1_990.0, 60.0, &fotos));
        let mut normal = einordnen(Path::new("/DCIM/Movie/clip.mp4"), false);
        assert!(!foto_spricht_fuer_manuell(&mut normal, 1_990.0, 60.0, &fotos));
        let mut schutz = einordnen(Path::new("/sd/clip.mp4"), true);
        assert!(foto_spricht_fuer_manuell(&mut schutz, 1_990.0, 60.0, &fotos));
        assert!(ist_foto(Path::new("/DCIM/Photo/2026_1127_161411_0001F.JPG")));
        assert!(!ist_foto(Path::new("/TeslaCam/SavedClips/x/thumb.png")));
    }

    #[test]
    fn blackvue_namen() {
        assert_eq!(blackvue_art("20261127_161411_NF"), Some(('N', 'F')));
        assert_eq!(blackvue_art("20261127_161411_PR"), Some(('P', 'R')));
        assert_eq!(blackvue_art("2026_1127_161411_0001F"), None);
        assert_eq!(blackvue_art("20261127_161411_NX"), None);
    }
}
