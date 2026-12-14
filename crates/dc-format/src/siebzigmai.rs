//! 70mai: GPS-Protokoll der Karte (`GPSData000001.txt` im Wurzelordner, neben `Normal/`, `Event/` …).
//!
//! Die Videos selbst tragen keine Telemetrie (nur die Einblendung im Bild). Die Kamera schreibt stattdessen eine
//! fortlaufende Textdatei für die ganze Karte: Kopfzeile `$V02`, dann je Messung eine Zeile
//!
//! ```text
//! 1791695626,A,50.123456, 9.123456,26000,1388,11,98,-10,NO20261011-144610-000968F.MP4,0,0,0
//! ```
//!
//! – Zeitstempel (s, Bezug unklar: weder UTC noch Kamerazeit, je Aufnahme um Sekunden verschoben; ohne Fix `-28801`),
//! Status (`A` gültig, `V` ungültig), Breite, Länge (Dezimalgrad, Süd/West negativ), Kurs (1/100 Grad), Tempo
//! (1/100 m/s), Beschleunigung x, y, z (1/100 g) und die Datei, in die gerade aufgenommen wurde. Gesicherte Dateien
//! heißen danach anders (`EV…` statt `NO…`); Zeit und Zähler im Namen bleiben – daran werden sie zugeordnet.
//!
//! Etwa zwei Zeilen je drei Sekunden. Die Zeit im Clip ergibt sich aus dem Abstand zur ersten Zeile der Datei plus
//! [`ERSTE_ZEILE_S`] (die Zeilen beginnen kurz nach der Aufnahme); ohne gültige Zeitstempel werden die Zeilen
//! gleichmäßig über die Dauer verteilt.

use crate::runden;
use dc_begleit::{Begleitdatei, Punkt, clipzeit};
use serde_json::json;
use std::collections::HashMap;

/// Zeit der ersten Zeile einer Datei im Clip (s): an einer 70mai X800 gemessen (Position laut Protokoll gegen die
/// Einblendung im Bild, im Median 0,6 m Abweichung).
pub const ERSTE_ZEILE_S: f64 = 2.0;

/// Übliche Namen des Protokolls (es gibt `GPSData000001.txt`, `GPSData000002.txt` …).
pub fn ist_protokoll(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with("gpsdata") && n.ends_with(".txt")
}

/// Eine Messung aus dem Protokoll.
#[derive(Debug, Clone, PartialEq)]
pub struct Messung {
    /// Zeitstempel der Kamera (s); `None` ohne gültige Zeit.
    pub zeit: Option<i64>,
    /// Position (Breite, Länge), wenn gültig.
    pub position: Option<(f64, f64)>,
    pub kurs_grad: f64,
    pub kmh: f64,
    /// Beschleunigung in g (x, y, z).
    pub g: [f64; 3],
}

/// Schlüssel einer 70mai-Datei: Zeit und Zähler ohne Art und Perspektive (`20261011-144610-000968`) – gleich für
/// `NO…`, `EV…` und `PA…` derselben Aufnahme.
pub fn schluessel(name: &str) -> Option<String> {
    let stamm = name.rsplit(['/', '\\']).next()?;
    let stamm = stamm.split('.').next()?;
    let art = crate::ereignis::siebzigmai_art(stamm)?;
    let rest = &stamm[art.len()..];
    Some(rest.trim_end_matches(|c: char| c.is_ascii_uppercase()).to_owned())
}

/// Liest das Protokoll: Messungen je Datei-Schlüssel ([`schluessel`]), in Dateireihenfolge. Unlesbare Zeilen werden
/// übersprungen; `None`, wenn es kein 70mai-Protokoll ist.
pub fn lesen(text: &str) -> Option<HashMap<String, Vec<Messung>>> {
    let mut zeilen = text.lines();
    if !zeilen.next()?.trim().starts_with("$V") {
        return None;
    }
    let mut aus: HashMap<String, Vec<Messung>> = HashMap::new();
    for z in zeilen {
        let f: Vec<&str> = z.split(',').map(str::trim).collect();
        if f.len() < 10 {
            continue;
        }
        let zahl = |i: usize| f.get(i).and_then(|s| s.parse::<f64>().ok());
        let Some(k) = schluessel(f[9]) else { continue };
        let (Some(lat), Some(lon)) = (zahl(2), zahl(3)) else { continue };
        let zeit = f[0].parse::<i64>().ok().filter(|t| *t > 946_684_800);
        let gueltig = f[1] == "A" && (lat != 0.0 || lon != 0.0) && lat.abs() <= 90.0 && lon.abs() <= 180.0;
        aus.entry(k).or_default().push(Messung {
            zeit,
            position: gueltig.then_some((lat, lon)),
            kurs_grad: zahl(4).unwrap_or(0.0) / 100.0,
            kmh: zahl(5).unwrap_or(0.0) / 100.0 * 3.6,
            g: [zahl(6).unwrap_or(0.0) / 100.0, zahl(7).unwrap_or(0.0) / 100.0, zahl(8).unwrap_or(0.0) / 100.0],
        });
    }
    Some(aus)
}

/// Zeiten der Messungen ab Clipanfang (s): Abstand zur ersten gültigen Zeit; Messungen derselben Sekunde gleichmäßig
/// darin verteilt. Ohne gültige Zeiten gleichmäßig über `dauer_s` (sonst eine Minute).
pub fn zeiten(m: &[Messung], dauer_s: Option<f64>) -> Vec<f64> {
    let Some(erste) = m.iter().filter_map(|x| x.zeit).min() else {
        let d = dauer_s.unwrap_or(60.0);
        return (0..m.len()).map(|i| i as f64 * d / m.len().max(1) as f64).collect();
    };
    let mut aus = Vec::with_capacity(m.len());
    let mut i = 0;
    while i < m.len() {
        // gleiche Sekunde (oder ohne Zeit zwischen zwei Zeiten): bis zur nächsten anderen Zeit
        let t = m[i].zeit.map(|z| (z - erste) as f64 + ERSTE_ZEILE_S);
        let mut j = i + 1;
        while j < m.len() && (m[j].zeit.is_none() || m[j].zeit == m[i].zeit) {
            j += 1;
        }
        let von = t.or_else(|| aus.last().copied()).unwrap_or(0.0);
        let bis = m.get(j).and_then(|x| x.zeit).map_or(von + 1.0, |z| (z - erste) as f64 + ERSTE_ZEILE_S).max(von);
        let n = (j - i) as f64;
        for k in 0..j - i {
            aus.push(von + (bis - von).min(1.0) * k as f64 / n);
        }
        i = j;
    }
    aus
}

/// Begleitdatei (Zeiten ab Clipanfang) und Beschleunigung (s ab Clipanfang, in g) einer Datei.
pub fn begleitdatei(
    m: &[Messung],
    dauer_s: Option<f64>,
    source: Option<String>,
) -> (Begleitdatei, Vec<(f64, [f64; 3])>) {
    let t = zeiten(m, dauer_s);
    let points = m
        .iter()
        .zip(&t)
        .filter_map(|(x, t)| {
            let (lat, lon) = x.position?;
            let mut weitere = serde_json::Map::new();
            weitere.insert("beschleunigung".into(), json!(x.g));
            Some(Punkt {
                time: Some(clipzeit((t * 1000.0).round() as u64)),
                lat: Some(runden(lat, 7)),
                lon: Some(runden(lon, 7)),
                speed: Some(runden(x.kmh, 2)),
                speed_ref: Some("K".into()),
                track: Some(runden(x.kurs_grad, 1)),
                weitere,
            })
        })
        .collect();
    let mut b = Begleitdatei::neu(source, "70mai", points);
    b.zeitbezug = Some("clip".into());
    b.speed_unit = Some("km/h (aus m/s umgerechnet)".into());
    let g = m.iter().zip(&t).map(|(x, t)| (*t, x.g)).collect();
    (b, g)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Erfundene Werte im Aufbau der Kamera.
    const PROTOKOLL: &str = "$V02
1700000000,A,48.100000, 11.500000,9000,1388,11,98,-10,NO20260325-091542-000123F.MP4,0,0,0
1700000001,A,48.100100, 11.500000,9000,1388,-16,111,-16,NO20260325-091542-000123F.MP4,0,0,0
1700000001,A,48.100200, 11.500000,9100,1416,-4,98,-9,NO20260325-091542-000123F.MP4,0,0,0
1700000003,V,0.000000, 0.000000,0,0,6,97,-10,NO20260325-091542-000123F.MP4,0,0,0
1700000004,A,48.100400, 11.500000,9000,1444,-1,100,-3,NO20260325-091542-000123F.MP4,0,0,0
-28801,A,48.200000, 11.600000,0,0,0,100,0,NO20260325-091642-000124F.MP4,0,0,0
-28801,A,48.200100, 11.600000,0,0,0,100,0,NO20260325-091642-000124F.MP4,0,0,0
kaputt
";

    #[test]
    fn protokoll_lesen() {
        assert!(ist_protokoll("GPSData000001.txt") && !ist_protokoll("liesmich.txt"));
        assert_eq!(
            schluessel("/k/Event/Front/EV20260325-091542-000123F.MP4").as_deref(),
            Some("20260325-091542-000123")
        );
        assert_eq!(schluessel("NO20260325-091542-000123R.MP4").as_deref(), Some("20260325-091542-000123"));
        assert_eq!(schluessel("2026_0325_091542_0001F.MP4"), None);
        assert!(lesen("kein Protokoll").is_none());
        let p = lesen(PROTOKOLL).unwrap();
        let m = &p["20260325-091542-000123"];
        assert_eq!(m.len(), 5);
        assert_eq!(m[0].position, Some((48.1, 11.5)));
        assert!((m[0].kmh - 49.968).abs() < 1e-6, "{}", m[0].kmh);
        assert!((m[0].kurs_grad - 90.0).abs() < 1e-9 && (m[0].g[1] - 0.98).abs() < 1e-9);
        assert_eq!(m[3].position, None, "Status V");
        // zwei Messungen in derselben Sekunde: dazwischen verteilt
        assert_eq!(zeiten(m, None), vec![2.0, 3.0, 3.5, 5.0, 6.0]);
        // ohne gültige Zeit: über die Dauer verteilt
        assert_eq!(zeiten(&p["20260325-091642-000124"], Some(60.0)), vec![0.0, 30.0]);
    }

    #[test]
    fn begleitdatei_der_datei() {
        let p = lesen(PROTOKOLL).unwrap();
        let (b, g) = begleitdatei(&p["20260325-091542-000123"], Some(60.0), Some("EV.MP4".into()));
        assert_eq!(b.points.len(), 4, "ohne die ungültige Messung");
        assert_eq!(b.zeitbezug.as_deref(), Some("clip"));
        assert_eq!(b.points[2].time.as_deref(), Some("2000-01-01T00:00:03.500"));
        assert_eq!(b.points[0].speed, Some(49.97));
        assert_eq!(g.len(), 5, "Beschleunigung auch ohne Position");
        let s = dc_begleit::Begleitdatei::lesen(&b.schreiben()).unwrap();
        assert_eq!(s.points.len(), 4);
    }
}
