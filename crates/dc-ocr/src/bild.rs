//! Bild für die OCR-Maschine aufbereiten.

use serde::{Deserialize, Serialize};

/// Lage eines Lesebereichs relativ zum Bild (0…1).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Bereich {
    pub x: f64,
    pub y: f64,
    pub b: f64,
    pub h: f64,
}

/// Wo Dashcams ihre Einblendung zeigen: oberer und unterer Balken über die ganze Breite (deckt Viofo, Vantrue,
/// Kenwood, Transcend … ab; auch zweizeilig).
pub const BEREICHE: [Bereich; 2] =
    [Bereich { x: 0.0, y: 0.0, b: 1.0, h: 0.15 }, Bereich { x: 0.0, y: 0.85, b: 1.0, h: 0.15 }];

/// Vorverarbeitung: weiße Schrift mit drei Schwellen, grau kontrastverstärkt, nur farbige (gelb, orange …) Schrift.
/// Mehrere Aufbereitungen desselben Bildes werden gelesen und mit [`crate::abstimmen`] zusammengeführt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Aufbereitung {
    Weiss,
    WeissHell,
    WeissMax,
    Grau,
    Farbig,
}

impl Aufbereitung {
    pub const ALLE: [Aufbereitung; 5] = [
        Aufbereitung::Weiss,
        Aufbereitung::WeissHell,
        Aufbereitung::WeissMax,
        Aufbereitung::Grau,
        Aufbereitung::Farbig,
    ];
}

fn helligkeit(p: &[u8; 4]) -> f64 {
    0.299 * f64::from(p[0]) + 0.587 * f64::from(p[1]) + 0.114 * f64::from(p[2])
}

/// RGBA-Pixel für die OCR aufbereiten: dunkle Schrift auf hellem Grund (in place).
pub fn vorbereiten(rgba: &mut [u8], art: Aufbereitung) {
    let schwelle = match art {
        Aufbereitung::Weiss => Some(185.0),
        Aufbereitung::WeissHell => Some(215.0),
        Aufbereitung::WeissMax => Some(245.0),
        _ => None,
    };
    if let Some(s) = schwelle {
        for p in rgba.as_chunks_mut::<4>().0 {
            let w = if helligkeit(p) > s { 0 } else { 255 };
            p[..3].fill(w);
        }
    } else if art == Aufbereitung::Farbig {
        for p in rgba.as_chunks_mut::<4>().0 {
            let (max, min) = (p[..3].iter().max().copied().unwrap(), p[..3].iter().min().copied().unwrap());
            let sat = if max == 0 { 0.0 } else { f64::from(max - min) / f64::from(max) * 255.0 };
            let w = if sat > 80.0 && max > 120 { 0 } else { 255 };
            p[..3].fill(w);
        }
    } else {
        let (mut lo, mut hi) = (255.0f64, 0.0f64);
        for p in rgba.as_chunks::<4>().0 {
            let h = helligkeit(p);
            (lo, hi) = (lo.min(h), hi.max(h));
        }
        let f = if hi > lo { 255.0 / (hi - lo) } else { 1.0 };
        for p in rgba.as_chunks_mut::<4>().0 {
            let w = ((helligkeit(p) - lo) * f + 0.5).floor().clamp(0.0, 255.0) as u8;
            p[..3].fill(w);
        }
    }
}
