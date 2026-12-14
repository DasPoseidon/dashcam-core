//! Leser für herstellerspezifische Telemetrie und Ereignisse.
//!
//! - [`tesla`]: Telemetrie je Videobild aus SEI-NAL-Einheiten (ab Firmware 2025.44.25, HW3+).
//! - [`novatek`]: GPS aus „freeGPS“-Blöcken (Viofo und andere Kameras mit Novatek-Chipsatz).
//! - [`siebzigmai`]: GPS-Protokoll der 70mai-Kameras (`GPSData000001.txt` auf der Karte).
//! - [`ereignis`]: Ist eine Aufnahme gesichert, und warum (Ordner, Namen, Tesla `event.json`).

pub mod ereignis;
pub mod novatek;
pub mod siebzigmai;
pub mod tesla;

/// Rundet auf `stellen` Nachkommastellen.
pub(crate) fn runden(x: f64, stellen: i32) -> f64 {
    let f = 10f64.powi(stellen);
    (x * f).round() / f
}
