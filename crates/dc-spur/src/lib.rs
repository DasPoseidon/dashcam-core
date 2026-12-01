//! GPS-Spur eines Clips und ihre Bereinigung.
//!
//! Dashcam-Daten sind unzuverlässig: falsche Tempo-Einheiten (auch durch Umrechnungsfehler von exiftool),
//! Verleser der OCR, springende Positionen, 0/0 ohne GPS-Empfang, Punkte im Meer. Die Regeln hier stammen aus einer
//! im Einsatz erprobten Implementierung und sind über Testvektoren (`testvektoren/spur_vektoren.json`) festgelegt.

pub mod einheit;
pub mod geo;
pub mod land;
pub mod position;
pub mod spur;
pub mod tempo;

pub use einheit::Einheit;
pub use spur::{Hinweis, Korrektur, Punkt, Spur, aus_begleitdatei, aus_punkten};

/// Rundet wie Pythons `round(x, n)`: korrekt auf Basis des exakten Binärwerts, Gleichstand zur geraden Ziffer.
pub fn runden(x: f64, stellen: usize) -> f64 {
    format!("{x:.stellen$}").parse().unwrap_or(x)
}

/// Median wie Pythons `statistics.median` (bei gerader Anzahl Mittel der beiden mittleren Werte).
pub(crate) fn median(werte: impl IntoIterator<Item = f64>) -> f64 {
    let mut v: Vec<f64> = werte.into_iter().collect();
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n == 0 {
        return f64::NAN;
    }
    if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 }
}
