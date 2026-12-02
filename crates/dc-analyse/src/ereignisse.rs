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
    /// Ausweichbewegung: kräftig quer in die eine, kurz darauf in die andere Richtung (S-Bewegung).
    Ausweichen,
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
    let bereinigt = tempo_bereinigen(tempo);
    let tempo = &bereinigt[..];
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
            // mehr als 1 g schafft kein Auto auf der Straße – Messfehler
            if a <= MAX_BREMSEN_G {
                verzoegerung.push(((t1 + t2) / 2.0, a));
            }
        }
    }
    buendeln(&verzoegerung, schwelle_g, fenster_s, Art::StarkesBremsen)
}

/// Stärkste glaubhafte Verzögerung (g); darüber ist es ein Messfehler.
pub const MAX_BREMSEN_G: f64 = 1.0;

/// GPS-Tempo von typischen Fehlern befreien (Bericht Desktop-Test 2026-12-02, Viofo, 1 Hz):
/// - **Einbruch:** ein oder zwei Werte fallen weit ab (z. B. 130 → 0 → 130), davor und danach fast gleich;
/// - **eingefroren:** mindestens drei exakt gleiche Werte in Folge, danach ein Sprung von mehr als 20 km/h – die
///   Kamera hat den alten Wert wiederholt; nur der erste des Plateaus bleibt. (Erst nach den Einbrüchen geprüft,
///   damit ein Ausreißer mitten in einer Konstantfahrt nicht als Sprung zählt.)
///
/// Eingabe und Ergebnis: `(t_s, km/h)`, zeitlich sortiert.
pub fn tempo_bereinigen(tempo: &[(f64, f64)]) -> Vec<(f64, f64)> {
    const EINBRUCH_KMH: f64 = 20.0;
    const GLEICH_KMH: f64 = 15.0;
    const SPRUNG_KMH: f64 = 20.0;
    let n = tempo.len();
    let mut weg = vec![false; n];
    // Einbrüche von 1–2 Werten
    for i in 1..n {
        for laenge in 1..=2 {
            let Some(&(_, nach)) = tempo.get(i + laenge) else { continue };
            let vor = tempo[i - 1].1;
            let tief = tempo[i..i + laenge].iter().all(|&(_, v)| v < vor.min(nach) - EINBRUCH_KMH);
            if tief && (vor - nach).abs() <= GLEICH_KMH {
                weg[i..i + laenge].iter_mut().for_each(|w| *w = true);
            }
        }
    }
    let tempo: Vec<(f64, f64)> = tempo.iter().zip(&weg).filter(|(_, w)| !**w).map(|(p, _)| *p).collect();
    let n = tempo.len();
    let mut weg = vec![false; n];
    // Eingefrorene Plateaus vor einem Sprung
    let mut i = 0;
    while i < n {
        let mut j = i;
        while j + 1 < n && tempo[j + 1].1 == tempo[i].1 {
            j += 1;
        }
        if j - i >= 2 && tempo[i].1 > 5.0 && tempo.get(j + 1).is_some_and(|&(_, v)| (v - tempo[j].1).abs() > SPRUNG_KMH)
        {
            weg[i + 1..=j].iter_mut().for_each(|w| *w = true);
        }
        i = j + 1;
    }
    tempo.iter().zip(&weg).filter(|(_, w)| !**w).map(|(p, _)| *p).collect()
}

/// Querbeschleunigung (g, Vorzeichen = Richtung) aus dem Lenkwinkel nach dem Einspurmodell:
/// `a = v² · tan(Lenkwinkel / Übersetzung) / Radstand`. Eingabe `(t_s, Lenkradwinkel in Grad, km/h)`.
/// Übersetzung und Radstand sind grobe Mittelwerte (16:1, 2,9 m) – genug, um heftige Bewegungen zu erkennen.
pub fn quer_aus_lenkung(werte: &[(f64, f64, f64)]) -> Vec<(f64, f64)> {
    const UEBERSETZUNG: f64 = 16.0;
    const RADSTAND_M: f64 = 2.9;
    werte
        .iter()
        .map(|&(t, grad, kmh)| {
            let v = kmh / 3.6;
            (t, v * v * (grad / UEBERSETZUNG).to_radians().tan() / RADSTAND_M / G)
        })
        .collect()
}

/// Querbeschleunigung (g, Vorzeichen = Richtung) aus Kurs und Tempo: `a = v · dKurs/dt`.
/// Eingabe `(t_s, Kurs in Grad, km/h)`, z. B. aus aufeinanderfolgenden GPS-Punkten.
pub fn quer_aus_kurs(werte: &[(f64, f64, f64)]) -> Vec<(f64, f64)> {
    werte
        .windows(2)
        .filter_map(|w| {
            let ((t1, k1, v1), (t2, k2, v2)) = (w[0], w[1]);
            let dt = t2 - t1;
            if dt <= 0.0 || dt > 2.0 {
                return None;
            }
            let dk = ((k2 - k1 + 540.0).rem_euclid(360.0) - 180.0).to_radians(); // −π…π
            let v = (v1 + v2) / 2.0 / 3.6;
            Some(((t1 + t2) / 2.0, v * dk / dt / G))
        })
        .collect()
}

/// Ausweichbewegungen in einer Querbeschleunigung `(t_s, g mit Vorzeichen)`: mindestens `schwelle_g` in eine
/// Richtung und innerhalb von `fenster_s` mindestens 60 % davon in die andere. Eine gleichmäßige Kurve oder ein
/// Kreisverkehr (nur eine Richtung) zählt nicht.
pub fn ausweichen(quer: &[(f64, f64)], schwelle_g: f64, fenster_s: f64) -> Vec<Ereignis> {
    let treffer: Vec<(f64, f64)> = quer
        .iter()
        .enumerate()
        .filter(|(_, (_, a))| a.abs() >= schwelle_g)
        .filter(|&(i, &(t, a))| {
            quer.iter()
                .skip(i + 1)
                .take_while(|(t2, _)| t2 - t <= fenster_s)
                .any(|(_, a2)| a2.signum() != a.signum() && a2.abs() >= 0.6 * schwelle_g)
        })
        .map(|(_, &(t, a))| (t, a.abs()))
        .collect();
    buendeln(&treffer, schwelle_g, fenster_s, Art::Ausweichen)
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
    fn ausweichen_nur_bei_s_bewegung() {
        // 60 km/h geradeaus, bei 5 s kräftig links, bei 5,8 s kräftig rechts
        let mut lenk: Vec<(f64, f64, f64)> = (0..100).map(|i| (i as f64 * 0.1, 0.0, 60.0)).collect();
        for (i, w) in [(50, 60.0), (51, 90.0), (52, 60.0), (58, -60.0), (59, -90.0), (60, -40.0)] {
            lenk[i].1 = w;
        }
        let q = quer_aus_lenkung(&lenk);
        let e = ausweichen(&q, 0.35, 2.0);
        assert_eq!(e.len(), 1, "{e:?}");
        assert!(e[0].t_s >= 5.0 && e[0].t_s <= 5.2, "{e:?}");
        assert_eq!(e[0].art, Art::Ausweichen);
        // gleichmäßige Kurve (nur links): kein Ausweichen
        let kurve: Vec<(f64, f64, f64)> = (0..100).map(|i| (i as f64 * 0.1, 80.0, 60.0)).collect();
        assert!(ausweichen(&quer_aus_lenkung(&kurve), 0.35, 2.0).is_empty());
        // langsam (Parken): kaum Querbeschleunigung
        let parken: Vec<(f64, f64, f64)> = lenk.iter().map(|&(t, w, _)| (t, w * 4.0, 5.0)).collect();
        assert!(ausweichen(&quer_aus_lenkung(&parken), 0.35, 2.0).is_empty());
    }

    #[test]
    fn quer_aus_kurs_mit_umbruch() {
        // 72 km/h (20 m/s), Kurs 350° → 10° in 1 s: 20°/s ≈ 0,71 g, über die Nordrichtung hinweg
        let q = quer_aus_kurs(&[(0.0, 350.0, 72.0), (1.0, 10.0, 72.0)]);
        assert_eq!(q.len(), 1);
        assert!((q[0].1 - 20.0 * 20f64.to_radians() / G).abs() < 1e-9, "{q:?}");
        assert!(quer_aus_kurs(&[(0.0, 10.0, 72.0), (1.0, 350.0, 72.0)])[0].1 < 0.0);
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

    #[test]
    fn gps_fehler_sind_kein_bremsen() {
        // 1 Hz, 130 km/h, ein Ausreißer auf 0 und zurück
        let mut t: Vec<(f64, f64)> = (0..20).map(|i| (f64::from(i), 130.0)).collect();
        t[10].1 = 0.0;
        assert!(starkes_bremsen(&t, 0.3, 1.0).is_empty(), "Einbruch auf 0");
        assert_eq!(tempo_bereinigen(&t).len(), 19);
        // eingefrorener Wert, dann Sprung nach unten (Kamera hat 4 s lang 80 km/h wiederholt)
        let mut t: Vec<(f64, f64)> = (0..20).map(|i| (f64::from(i), 80.0 - f64::from(i) * 2.0)).collect();
        for p in &mut t[5..10] {
            p.1 = 88.0; // danach 60 km/h: Sprung um 28 km/h in einer Sekunde (~0,8 g)
        }
        assert!(starkes_bremsen(&t, 0.3, 1.0).is_empty(), "Plateau mit Sprung");
        assert_eq!(tempo_bereinigen(&t).len(), 16, "vom Plateau bleibt nur der erste Wert");
        // echte Vollbremsung: gleichmäßig 12 km/h je Sekunde (~0,34 g) bleibt erkannt
        let t: Vec<(f64, f64)> = (0..20)
            .map(|i| (f64::from(i), if i < 5 { 100.0 } else { (100.0 - f64::from(i - 5) * 12.0).max(0.0) }))
            .collect();
        let e = starkes_bremsen(&t, 0.3, 1.0);
        assert_eq!(e.len(), 1);
        assert!((0.3..0.4).contains(&e[0].staerke_g), "{}", e[0].staerke_g);
        // Konstantfahrt mit exakt gleichem Tempo ohne Sprung bleibt unangetastet
        let t: Vec<(f64, f64)> = (0..10).map(|i| (f64::from(i), 50.0)).collect();
        assert_eq!(tempo_bereinigen(&t), t);
    }
}
