//! Auswertung von Dashcam-Einblendungen.
//!
//! Viele Kameras betten keine Telemetrie in die Datei ein, blenden Tempo und Koordinaten aber ins Bild ein. Eine
//! OCR-Maschine (Tesseract, ocrs, …) liefert daraus Text – meist mit typischen Verlesern: `O` statt `0`, `S` statt `5`,
//! `|` statt `1`, `€` statt `E`, verschluckte oder zusätzliche Dezimalpunkte, gesperrte Schrift. [`auswerten`] macht
//! daraus Tempo und Position; [`abstimmen`] führt mehrere Lesungen desselben Bildes zusammen.
//!
//! Die OCR-Maschine selbst ist nicht Teil dieses Crates (sie hängt von der Plattform ab); [`vorbereiten`] bereitet
//! das Bild für sie auf, [`BEREICHE`] nennt die üblichen Lagen der Einblendung.

mod bild;
mod lesen;
pub mod schrift;
mod text;
mod zeit;

pub use bild::{Aufbereitung, BEREICHE, BREIT_HOEHE, BREIT_STRECKUNG, Bereich, vorbereiten};
pub use lesen::koordinaten_lesen;
pub use text::{OCR_REGION, Region, auswerten, gesperrt_normalisieren};
pub use zeit::{zeit, zeit_iso, zeit_kandidaten};

use serde::{Deserialize, Serialize};

/// Ergebnis einer Lesung: was erkannt wurde.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Lesung {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kmh: Option<f64>,
    /// Ein Buchstabe klebte am Tempo („OBOKM/H“) – zählt in [`abstimmen`] nur, wenn keine Lesung sauber ist.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub kmh_unsicher: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lat: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lon: Option<f64>,
    /// Datum und Uhrzeit der Einblendung (s seit 1970, ohne Zeitzone), nur wenn eindeutig ([`zeit_kandidaten`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zeit_s: Option<f64>,
}

impl Lesung {
    /// Anzahl erkannter Werte (für die Wahl des Lesebereichs).
    pub fn treffer(&self) -> usize {
        usize::from(self.kmh.is_some()) + usize::from(self.lat.is_some()) + usize::from(self.lon.is_some())
    }
}

/// Lesungen desselben Bildes (mehrere Vorverarbeitungen) zusammenführen: Ein Wert, den mindestens zwei Lesungen
/// gleich liefern, gewinnt; sonst der erste vorhandene.
pub fn abstimmen(lesungen: &[Lesung]) -> Lesung {
    fn haeufigster<T: Copy, K: PartialEq>(liste: &[T], schluessel: impl Fn(&T) -> K) -> Option<(T, usize)> {
        let mut zaehler: Vec<(K, usize)> = Vec::new();
        let mut beste: Option<(T, usize)> = None;
        for x in liste {
            let k = schluessel(x);
            let n = match zaehler.iter_mut().find(|(z, _)| *z == k) {
                Some((_, n)) => {
                    *n += 1;
                    *n
                }
                None => {
                    zaehler.push((k, 1));
                    1
                }
            };
            if beste.is_none_or(|(_, b)| n > b) {
                beste = Some((*x, n));
            }
        }
        beste
    }
    let mut aus = Lesung::default();
    let sauber = lesungen.iter().any(|l| l.kmh.is_some() && !l.kmh_unsicher);
    let kmh: Vec<f64> = lesungen.iter().filter(|l| !(sauber && l.kmh_unsicher)).filter_map(|l| l.kmh).collect();
    if let Some((w, n)) = haeufigster(&kmh, |x| x.to_bits()) {
        aus.kmh = Some(if n >= 2 { w } else { kmh[0] });
    }
    let pos: Vec<(f64, f64)> = lesungen.iter().filter_map(|l| Some((l.lat?, l.lon?))).collect();
    if let Some((w, n)) = haeufigster(&pos, |(la, lo)| format!("{la:.4},{lo:.4}")) {
        let (la, lo) = if n >= 2 { w } else { pos[0] };
        aus.lat = Some(la);
        aus.lon = Some(lo);
    }
    let zeit: Vec<f64> = lesungen.iter().filter_map(|l| l.zeit_s).collect();
    if let Some((w, n)) = haeufigster(&zeit, |x| x.to_bits()) {
        aus.zeit_s = Some(if n >= 2 { w } else { zeit[0] });
    }
    aus
}

/// Rundet wie `Math.round(v * 10^n) / 10^n` in JavaScript.
pub(crate) fn rund(v: f64, n: i32) -> f64 {
    let f = 10f64.powi(n);
    (v * f + 0.5).floor() / f
}
