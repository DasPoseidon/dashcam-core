//! Liegt eine Position an Land? Punkte mitten im Meer bedeuten falsche GPS- oder OCR-Daten.
//!
//! Grundlage: Natural Earth 1:50m (siehe `daten/QUELLEN.md`). Vollständig nur innerhalb von [`LAND_BEKANNT`] –
//! außerhalb wird nichts verworfen.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// Bereich (lon_min, lat_min, lon_max, lat_max), in dem die Landflächen vollständig sind.
pub const LAND_BEKANNT: (f64, f64, f64, f64) = (2.5, 45.8, 20.5, 57.5);

#[derive(Deserialize)]
struct Daten {
    laender: BTreeMap<String, Land>,
}
#[derive(Deserialize)]
struct Land {
    ringe: Vec<Vec<(f64, f64)>>,
}

struct Ring {
    punkte: Vec<(f64, f64)>,
    bbox: (f64, f64, f64, f64),
}

static RINGE: LazyLock<Vec<Ring>> = LazyLock::new(|| {
    let d: Daten = serde_json::from_str(include_str!("../daten/europa_50m.json")).expect("Landdaten");
    d.laender
        .into_values()
        .flat_map(|l| l.ringe)
        .map(|punkte| {
            let (mut a, mut b, mut c, mut e) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
            for &(x, y) in &punkte {
                (a, b, c, e) = (a.min(x), b.min(y), c.max(x), e.max(y));
            }
            Ring { punkte, bbox: (a, b, c, e) }
        })
        .collect()
});

/// An Land oder höchstens `toleranz_km` vor der Küste? Außerhalb von [`LAND_BEKANNT`] immer `true`.
pub fn an_land(lat: f64, lon: f64, toleranz_km: f64) -> bool {
    let (lat, lon) = (crate::runden(lat, 3), crate::runden(lon, 3));
    let (x0, y0, x1, y1) = LAND_BEKANNT;
    if !(x0 <= lon && lon <= x1 && y0 <= lat && lat <= y1) {
        return true;
    }
    let k = lat.to_radians().cos();
    let tg = toleranz_km / 111.0;
    let nah: Vec<&Ring> = RINGE
        .iter()
        .filter(|r| {
            let b = r.bbox;
            b.0 - tg / k <= lon && lon <= b.2 + tg / k && b.1 - tg <= lat && lat <= b.3 + tg
        })
        .collect();
    let kanten = |r: &'static Ring| r.punkte.iter().zip(r.punkte.iter().cycle().skip(1)).take(r.punkte.len());
    for r in &nah {
        let b = r.bbox;
        if !(b.0 <= lon && lon <= b.2 && b.1 <= lat && lat <= b.3) {
            continue;
        }
        let mut innen = false;
        for (&(ax, ay), &(bx, by)) in kanten(r) {
            if (ay > lat) != (by > lat) && lon < ax + (lat - ay) * (bx - ax) / (by - ay) {
                innen = !innen;
            }
        }
        if innen {
            return true;
        }
    }
    for r in &nah {
        for (&(ax, ay), &(bx, by)) in kanten(r) {
            let (vx, vy) = ((bx - ax) * k, by - ay);
            let (px, py) = ((lon - ax) * k, lat - ay);
            let f =
                if vx != 0.0 || vy != 0.0 { ((px * vx + py * vy) / (vx * vx + vy * vy)).clamp(0.0, 1.0) } else { 0.0 };
            if (px - f * vx).hypot(py - f * vy) <= tg {
                return true;
            }
        }
    }
    false
}
