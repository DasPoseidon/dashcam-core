//! Ereignisse aus der Telemetrie – Kandidaten für „interessante Stellen“.
//!
//! Die Achsen der Beschleunigungssensoren sind je Kamera anders eingebaut. [`g_spitzen`] misst deshalb die
//! Abweichung vom typischen (Median-)Vektor der Aufnahme: Schwerkraft und Einbauwinkel fallen so heraus, ohne dass die
//! Achsenlage bekannt sein muss. [`starkes_bremsen`] nutzt nur das Tempo und funktioniert mit jeder Kamera, die eines
//! liefert.

use serde::{Deserialize, Serialize};

/// Erdbeschleunigung (m/s²).
pub const G: f64 = 9.80665;

/// Art eines Ereignisses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Art {
    /// Deutliche Abweichung der Beschleunigung vom Normalwert (Stoß, Ausweichen, Vollbremsung).
    GSpitze,
    /// Starke Verzögerung laut Tempo.
    StarkesBremsen,
}

/// Ein Ereignis mit Zeitpunkt und Stärke.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ereignis {
    pub art: Art,
    /// Zeitpunkt des Höchstwerts (s, Bezug wie die Eingabe).
    pub t_s: f64,
    pub von_s: f64,
    pub bis_s: f64,
    /// Höchstwert in g.
    pub staerke_g: f64,
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n == 0 {
        0.0
    } else if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    }
}

/// Zeitpunkte über der Schwelle zu Ereignissen zusammenfassen (Abstand ≤ `zusammen_s` = ein Ereignis).
fn buendeln(werte: &[(f64, f64)], schwelle: f64, zusammen_s: f64, art: Art) -> Vec<Ereignis> {
    let mut aus: Vec<Ereignis> = Vec::new();
    for &(t, w) in werte.iter().filter(|(_, w)| *w >= schwelle) {
        match aus.last_mut() {
            Some(e) if t - e.bis_s <= zusammen_s => {
                e.bis_s = t;
                if w > e.staerke_g {
                    (e.staerke_g, e.t_s) = (w, t);
                }
            }
            _ => aus.push(Ereignis { art, t_s: t, von_s: t, bis_s: t, staerke_g: w }),
        }
    }
    aus
}

/// G-Kraft-Spitzen: Beschleunigung `(t_s, [x, y, z] in m/s²)` → Ereignisse ab `schwelle_g` Abweichung vom Median-Vektor.
pub fn g_spitzen(messwerte: &[(f64, [f64; 3])], schwelle_g: f64) -> Vec<Ereignis> {
    if messwerte.len() < 3 {
        return vec![];
    }
    let mitte: [f64; 3] = std::array::from_fn(|k| median(messwerte.iter().map(|(_, a)| a[k]).collect()));
    let abweichung: Vec<(f64, f64)> = messwerte
        .iter()
        .map(|(t, a)| {
            (*t, ((a[0] - mitte[0]).powi(2) + (a[1] - mitte[1]).powi(2) + (a[2] - mitte[2]).powi(2)).sqrt() / G)
        })
        .collect();
    buendeln(&abweichung, schwelle_g, 1.0, Art::GSpitze)
}

/// Starkes Bremsen: Tempo `(t_s, km/h)` → Ereignisse, wo die Verzögerung über `fenster_s` mindestens `schwelle_g`
/// erreicht. Standard: 0,45 g über 1 s (eine deutliche, aber nicht zwingend Not-Bremsung).
pub fn starkes_bremsen(tempo: &[(f64, f64)], schwelle_g: f64, fenster_s: f64) -> Vec<Ereignis> {
    let mut verzoegerung = Vec::new();
    let mut j = 0;
    for i in 0..tempo.len() {
        while j < tempo.len() && tempo[j].0 - tempo[i].0 < fenster_s {
            j += 1;
        }
        let Some(&(t2, v2)) = tempo.get(j) else { break };
        let (t1, v1) = tempo[i];
        let dt = t2 - t1;
        if dt > 0.0 && dt <= 2.0 * fenster_s {
            let a = (v1 - v2) / 3.6 / dt / G; // positiv = bremsen
            verzoegerung.push(((t1 + t2) / 2.0, a));
        }
    }
    buendeln(&verzoegerung, schwelle_g, fenster_s, Art::StarkesBremsen)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn g_spitze_unabhaengig_von_einbaulage() {
        // Kamera schräg eingebaut: Schwerkraft verteilt sich auf y und z; Stoß bei t = 5 s
        let mut m: Vec<(f64, [f64; 3])> = (0..100).map(|i| (i as f64 * 0.1, [0.1, 3.0, 9.3])).collect();
        m[50].1 = [0.1 + 6.0, 3.0, 9.3];
        m[51].1 = [0.1 - 3.0, 3.0, 9.3];
        let e = g_spitzen(&m, 0.4);
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].t_s, 5.0);
        assert!((e[0].staerke_g - 6.0 / G).abs() < 1e-9);
    }

    #[test]
    fn bremsen_aus_tempo() {
        // 80 km/h, dann in 2 s auf 20 km/h (≈ 0,85 g), danach konstant
        let mut t: Vec<(f64, f64)> = (0..50).map(|i| (i as f64 * 0.2, 80.0)).collect();
        for i in 0..10 {
            t.push((10.0 + i as f64 * 0.2, 80.0 - 6.0 * f64::from(i)));
        }
        t.extend((0..20).map(|i| (12.0 + i as f64 * 0.2, 20.0)));
        let e = starkes_bremsen(&t, 0.45, 1.0);
        assert_eq!(e.len(), 1, "{e:?}");
        assert!(e[0].von_s >= 9.5 && e[0].bis_s <= 12.5, "{e:?}");
        assert!(e[0].staerke_g > 0.8 && e[0].staerke_g < 0.9, "{e:?}");
        assert!(starkes_bremsen(&t, 0.9, 1.0).is_empty());
    }
}
