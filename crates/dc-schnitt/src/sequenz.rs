//! Mehrere Dateien hintereinander auf **einer** Zeitleiste (eine Spur = eine Perspektive, z. B. 1-Minuten-Dateien
//! einer Fahrt). Zeiten in Sekunden.

use serde::Serialize;

fn d(x: f64) -> f64 {
    if x.is_finite() { x.max(0.0) } else { 0.0 }
}

/// Startzeit jeder Datei auf der gemeinsamen Zeitleiste: `[0, d0, d0+d1, …]`.
pub fn versatz(dauern: &[f64]) -> Vec<f64> {
    let mut s = 0.0;
    dauern
        .iter()
        .map(|&x| {
            let v = s;
            s += d(x);
            v
        })
        .collect()
}

/// Gesamtlänge der Spur.
pub fn laenge(dauern: &[f64]) -> f64 {
    dauern.iter().map(|&x| d(x)).sum()
}

/// Position auf der Zeitleiste → Datei und Zeit darin.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Stelle {
    pub datei: usize,
    pub lokal: f64,
}

/// Gemeinsame Zeit `t` → Datei und Zeit in der Datei; `None` hinter dem Ende (bzw. bei leerer Spur).
/// Genau auf einer Grenze gehört `t` zur folgenden Datei.
pub fn stelle(dauern: &[f64], t: f64) -> Option<Stelle> {
    if dauern.is_empty() || t >= laenge(dauern) {
        return None;
    }
    let v = versatz(dauern);
    let zeit = t.max(0.0);
    let mut i = 0;
    while i < dauern.len() - 1 && zeit >= v[i + 1] {
        i += 1;
    }
    Some(Stelle { datei: i, lokal: zeit - v[i] })
}

/// Schnitt einer einzelnen Datei für einen Ausschnitt der Zeitleiste.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Ausschnitt {
    pub datei: usize,
    pub in_s: f64,
    pub out_s: f64,
    /// Datei ganz, ohne Schnitt.
    pub ganz: bool,
}

/// Ausschnitt `[von, bis]` der Zeitleiste → Schnitt je berührter Datei.
pub fn ausschnitte(dauern: &[f64], von: f64, bis: f64, toleranz: f64) -> Vec<Ausschnitt> {
    let v = versatz(dauern);
    dauern
        .iter()
        .enumerate()
        .filter_map(|(i, &dauer)| {
            let in_s = (von - v[i]).max(0.0);
            let out_s = dauer.min(bis - v[i]);
            (out_s - in_s > toleranz).then_some(Ausschnitt {
                datei: i,
                in_s,
                out_s,
                ganz: in_s <= toleranz && out_s >= dauer - toleranz,
            })
        })
        .collect()
}
