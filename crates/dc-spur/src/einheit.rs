//! Tempo-Einheiten und ihre Erkennung aus den Positionen.

use crate::{geo::distanz_m, median};
use serde::{Deserialize, Serialize};

/// Einheit des Roh-Tempos einer Quelle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Einheit {
    Kmh,
    Ms,
    Knoten,
    Mph,
    /// exiftool rechnet bei manchen Kameras fest „mph → km/h“ um, obwohl die Kamera schon km/h speichert – der
    /// gelesene Wert ist dann 1,609× zu hoch.
    KmhAlsMph,
    /// Wie oben mit Knoten (1,852× zu hoch).
    KmhAlsKnoten,
}

impl Einheit {
    /// Reihenfolge der Prüfung (bei Gleichstand gewinnt die frühere).
    pub const ALLE: [Einheit; 6] =
        [Einheit::Kmh, Einheit::Ms, Einheit::Knoten, Einheit::Mph, Einheit::KmhAlsMph, Einheit::KmhAlsKnoten];

    /// Faktor nach km/h.
    pub fn faktor(self) -> f64 {
        match self {
            Einheit::Kmh => 1.0,
            Einheit::Ms => 3.6,
            Einheit::Knoten => 1.852,
            Einheit::Mph => 1.609344,
            Einheit::KmhAlsMph => 1.0 / 1.609344,
            Einheit::KmhAlsKnoten => 1.0 / 1.852,
        }
    }

    /// Bezeichnung (auch Schlüssel in Korrekturdateien).
    pub fn name(self) -> &'static str {
        match self {
            Einheit::Kmh => "km/h",
            Einheit::Ms => "m/s",
            Einheit::Knoten => "Knoten",
            Einheit::Mph => "mph",
            Einheit::KmhAlsMph => "km/h (exiftool: als mph umgerechnet)",
            Einheit::KmhAlsKnoten => "km/h (exiftool: als Knoten umgerechnet)",
        }
    }

    pub fn aus_name(s: &str) -> Option<Einheit> {
        Einheit::ALLE.into_iter().find(|e| e.name() == s)
    }

    /// `GPSSpeedRef` (EXIF): K = km/h, M = mph, N = Knoten.
    pub fn aus_speed_ref(r: &str) -> Option<Einheit> {
        match r.trim().chars().next()?.to_ascii_uppercase() {
            'K' => Some(Einheit::Kmh),
            'M' => Some(Einheit::Mph),
            'N' => Some(Einheit::Knoten),
            _ => None,
        }
    }
}

/// Ergebnis der Einheitenschätzung.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Schaetzung {
    pub einheit: Einheit,
    pub faktor: f64,
    /// Belegen die Positionen die Einheit eindeutig?
    pub sicher: bool,
}

/// Roh-Punkte `(t_s, lat, lon, tempo_roh)` → Einheit des Roh-Tempos, über den Vergleich mit der aus den Positionen
/// berechneten Geschwindigkeit. Vorsichtig: eine andere Einheit als km/h nur, wenn mindestens 80 % der Abschnitte
/// auf ±10 % zu ihr passen und das Ergebnis plausibel ist (≤ 250 km/h); sonst km/h. Ohne Bewegung: km/h.
pub fn schaetzen(roh: &[(f64, f64, f64, Option<f64>)]) -> Schaetzung {
    let kmh = Schaetzung { einheit: Einheit::Kmh, faktor: 1.0, sicher: false };
    let (mut verh, mut roh_v) = (Vec::new(), Vec::new());
    for w in roh.windows(2) {
        let (a, b) = (w[0], w[1]);
        let dt = b.0 - a.0;
        let Some(tempo) = a.3 else { continue };
        if dt <= 0.0 || tempo < 1.0 {
            continue;
        }
        let v = distanz_m(a.1, a.2, b.1, b.2) / dt * 3.6;
        if v > 5.0 {
            verh.push(v / tempo);
            roh_v.push(tempo);
        }
    }
    if verh.len() < 3 {
        return kmh;
    }
    let (mut beste, mut treffer) = (Einheit::Kmh, 0);
    for e in Einheit::ALLE {
        let n = verh.iter().filter(|q| (*q / e.faktor() - 1.0).abs() <= 0.10).count();
        if n > treffer {
            (beste, treffer) = (e, n);
        }
    }
    let sicher = treffer as f64 >= 0.8 * verh.len() as f64;
    if beste != Einheit::Kmh && (!sicher || median(roh_v) * beste.faktor() > 250.0) {
        return kmh;
    }
    Schaetzung { einheit: beste, faktor: beste.faktor(), sicher }
}
