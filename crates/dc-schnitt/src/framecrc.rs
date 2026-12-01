//! Auswertung von `ffmpeg … -f framecrc -` (je Bild eine Zeile `stream, dts, pts, dauer, größe, prüfsumme`).

use crate::r3;
use regex::Regex;
use std::sync::LazyLock;

static ZEITBASIS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^#tb 0: (\d+)/(\d+)").unwrap());
static ERSTES_BILD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^0,\s*-?\d+,\s*(-?\d+),").unwrap());
static BILDER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^0,\s*-?\d+,\s*(-?\d+),\s*(\d+),").unwrap());
static START: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"start: (-?[\d.]+)").unwrap());

fn zeitbasis(ausgabe: &str) -> Option<f64> {
    let c = ZEITBASIS.captures(ausgabe)?;
    let zaehler: f64 = c[1].parse().ok()?;
    let nenner: f64 = c[2].parse().ok()?;
    Some(zaehler / nenner.max(1.0))
}

/// Erstes Videobild aus `ffmpeg [-ss …] -i quelle -map 0:v:0 -c copy -frames:v 1 -copyts -f framecrc -` samt der
/// Eingabe-Info (`start: 1.400000`): wo ein verlustfreier Schnitt im Original wirklich beginnt (s ab Dateianfang).
pub fn start_aus_framecrc(ausgabe: &str) -> Option<f64> {
    let tb = zeitbasis(ausgabe)?;
    let pts: f64 = ERSTES_BILD.captures(ausgabe)?[1].parse().ok()?;
    let start: f64 = START.captures(ausgabe).and_then(|c| c[1].parse().ok()).unwrap_or(0.0);
    Some(r3((pts * tb - start).max(0.0)))
}

/// Videolänge eines Ergebnisses (s) aus `ffmpeg -i ergebnis -map 0:v:0 -c copy -f framecrc -`: vom ersten Bild bis
/// zum Ende des letzten (Zeitstempel × Zeitbasis; auch bei variabler Bildrate richtig).
pub fn laenge_aus_framecrc(ausgabe: &str) -> Option<f64> {
    let tb = zeitbasis(ausgabe)?;
    let (mut min, mut max) = (f64::INFINITY, f64::NEG_INFINITY);
    for c in BILDER.captures_iter(ausgabe) {
        let (Ok(pts), Ok(dauer)) = (c[1].parse::<f64>(), c[2].parse::<f64>()) else { continue };
        min = min.min(pts);
        max = max.max(pts + dauer);
    }
    min.is_finite().then(|| r3((max - min) * tb))
}
