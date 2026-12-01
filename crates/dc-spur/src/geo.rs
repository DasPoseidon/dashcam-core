//! Geometrie auf der Kugel.

/// Abstand zweier Punkte in m (Haversine, Erdradius 6371 km).
pub fn distanz_m(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let r = 6_371_000.0;
    let (p1, p2) = (lat1.to_radians(), lat2.to_radians());
    let (dp, dl) = (p2 - p1, (lon2 - lon1).to_radians());
    let a = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    2.0 * r * a.sqrt().min(1.0).asin()
}

/// Kurs von Punkt 1 nach Punkt 2 in Grad (0 = Nord, im Uhrzeigersinn).
pub fn kurs_grad(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let y = (lon2 - lon1).to_radians().sin() * lat2.to_radians().cos();
    let x = lat1.to_radians().cos() * lat2.to_radians().sin()
        - lat1.to_radians().sin() * lat2.to_radians().cos() * (lon2 - lon1).to_radians().cos();
    (y.atan2(x).to_degrees() + 360.0).rem_euclid(360.0)
}

/// Echte Koordinate? Viele Kameras zeigen ohne GPS-Empfang „0.0000“ – Breite oder Länge von (fast) genau 0 gilt
/// daher als „keine Position“, ebenso Werte außerhalb ±90/±180.
pub fn koordinate_gueltig(lat: Option<f64>, lon: Option<f64>) -> bool {
    match (lat, lon) {
        (Some(la), Some(lo)) => (0.0001..=90.0).contains(&la.abs()) && (0.0001..=180.0).contains(&lo.abs()),
        _ => false,
    }
}

/// Schneller „fährt“ kein Auto – eine Position, die so weit springt, ist ein Verleser.
pub const POSITION_SPRUNG_KMH: f64 = 250.0;
/// Viele Kameras zeigen nur 4 Nachkommastellen (≈ 11 m Raster) – ein Rasterschritt ist kein Sprung.
pub const RASTER_GRAD: f64 = 0.0001;

/// Liegt `b` weiter von `a`, als ein Auto in `dt_s` fahren kann (plus ein Rasterschritt)?
pub fn zu_weit(a: (f64, f64), b: (f64, f64), dt_s: f64) -> bool {
    let raster_m = distanz_m(a.0, a.1, a.0 + RASTER_GRAD, a.1 + RASTER_GRAD);
    distanz_m(a.0, a.1, b.0, b.1) > POSITION_SPRUNG_KMH / 3.6 * dt_s.abs() + raster_m
}
