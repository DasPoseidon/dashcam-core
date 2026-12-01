//! Tempo-Reihen bereinigen: Verleser, Sprünge, Glättung. Fehlende Werte sind `None`.

use crate::{median, runden};

/// So weit darf ein einzelner Messpunkt plausibel neben seinen Nachbarn liegen (kurz bremsen).
pub const MAX_DELLE_KMH: f64 = 12.0;
/// Einzelner Sprung: Wert weicht von beiden Nachbarn um mehr als das ab, die Nachbarn passen zueinander.
pub const SPRUNG_KMH: f64 = 20.0;
/// Ausreißer gegenüber dem Median des Fensters.
pub const AUSREISSER_KMH: f64 = 15.0;

/// Median über `fenster` Punkte – aber nur für Werte, die weiter als [`MAX_DELLE_KMH`] daneben liegen (Verleser).
/// Eine kurze echte Delle (bremsen, wieder beschleunigen) bleibt stehen.
pub fn glaetten(werte: &[Option<f64>], fenster: usize) -> Vec<Option<f64>> {
    (0..werte.len())
        .map(|i| {
            let von = i.saturating_sub(fenster / 2);
            let bis = (i + fenster / 2 + 1).min(werte.len());
            let w: Vec<f64> = werte[von..bis].iter().flatten().copied().collect();
            let (Some(v), false) = (werte[i], w.is_empty()) else { return werte[i] };
            let m = median(w);
            Some(if (v - m).abs() > MAX_DELLE_KMH { m } else { v })
        })
        .collect()
}

fn gueltig(werte: &[Option<f64>]) -> Vec<usize> {
    (0..werte.len()).filter(|&i| werte[i].is_some()).collect()
}

/// Indizes deutlicher Spitzen/Tiefpunkte: Wert liegt auf beiden Seiten (je bis `k` gültige Punkte) mindestens
/// `hoehe` über bzw. unter den Nachbarn. Zickzack (beide direkten Nachbarn sind selbst Ausschläge in die
/// Gegenrichtung) ist Zappeln der Einblendung und zählt nicht.
pub fn extremstellen(werte: &[Option<f64>], hoehe: f64, k: usize) -> Vec<usize> {
    let g = gueltig(werte);
    let w = |i: usize| werte[i].expect("gültig");
    let mut art = std::collections::HashMap::new(); // +1 örtliches Maximum, -1 Minimum
    for n in 1..g.len().saturating_sub(1) {
        let (a, v, b) = (w(g[n - 1]), w(g[n]), w(g[n + 1]));
        art.insert(
            g[n],
            if v > a && v > b {
                1
            } else if v < a && v < b {
                -1
            } else {
                0
            },
        );
    }
    let mut aus = Vec::new();
    for (n, &i) in g.iter().enumerate() {
        let links: Vec<f64> = g[n.saturating_sub(k)..n].iter().map(|&j| w(j)).collect();
        let rechts: Vec<f64> = g[(n + 1).min(g.len())..(n + 1 + k).min(g.len())].iter().map(|&j| w(j)).collect();
        if links.is_empty() || rechts.is_empty() {
            continue;
        }
        let v = w(i);
        let max = |s: &[f64]| s.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let min = |s: &[f64]| s.iter().copied().fold(f64::INFINITY, f64::min);
        let alle: Vec<f64> = links.iter().chain(&rechts).copied().collect();
        let typ = if max(&links).min(max(&rechts)) - v >= hoehe && v <= min(&alle) {
            -1
        } else if v - min(&links).max(min(&rechts)) >= hoehe && v >= max(&alle) {
            1
        } else {
            continue;
        };
        // Nachbar am Rand der Messreihe zählt wie ein Gegenausschlag (sonst bliebe Zappeln am Anfang stehen)
        let vorher = if n > 1 { *art.get(&g[n - 1]).unwrap_or(&-typ) } else { -typ };
        let nachher = if n + 1 < g.len() - 1 { *art.get(&g[n + 1]).unwrap_or(&-typ) } else { -typ };
        if vorher == -typ && nachher == -typ {
            continue;
        }
        aus.push(i);
    }
    aus
}

/// Gewichteter gleitender Mittelwert (1-2-3-2-1 bei `fenster = 5`); Lücken bleiben Lücken. Deutliche Spitzen und
/// Tiefpunkte ([`extremstellen`]) behalten ihren Wert – der angezeigte Tiefstwert beim Bremsen wird erreicht.
pub fn glaetten_gewichtet(werte: &[Option<f64>], fenster: usize) -> Vec<Option<f64>> {
    if fenster < 3 {
        return werte.to_vec();
    }
    let k = (fenster / 2) as isize;
    let behalten = extremstellen(werte, 4.0, 3);
    (0..werte.len())
        .map(|i| {
            if werte[i].is_none() || behalten.contains(&i) {
                return werte[i];
            }
            let (mut summe, mut gewicht) = (0.0, 0.0);
            for d in -k..=k {
                let j = i as isize + d;
                if let Some(Some(x)) = usize::try_from(j).ok().and_then(|j| werte.get(j)) {
                    let g = (k + 1 - d.abs()) as f64;
                    summe += x * g;
                    gewicht += g;
                }
            }
            Some(runden(summe / gewicht, 1))
        })
        .collect()
}

/// Indizes einzelner Tempo-Sprünge (`65 → 3 → 65`): ein Wert weicht von seinen gültigen Nachbarn um mehr als
/// [`SPRUNG_KMH`] ab, die Nachbarn passen aber zueinander (am Anfang/Ende: die nächsten zwei Werte). Echte
/// Beschleunigung (zwei Stufen nacheinander) bleibt unberührt.
pub fn sprung_stellen(werte: &[Option<f64>]) -> Vec<usize> {
    let g = gueltig(werte);
    let w = |i: usize| werte[i].expect("gültig");
    let mut aus = Vec::new();
    for (k, &i) in g.iter().enumerate() {
        let (a, c) = if k > 0 && k + 1 < g.len() {
            (w(g[k - 1]), w(g[k + 1]))
        } else if k == 0 && g.len() >= 3 {
            (w(g[1]), w(g[2]))
        } else if k + 1 == g.len() && g.len() >= 3 {
            (w(g[k - 1]), w(g[k - 2]))
        } else {
            continue;
        };
        let v = w(i);
        if (v - a).abs() > SPRUNG_KMH && (v - c).abs() > SPRUNG_KMH && (a - c).abs() <= SPRUNG_KMH {
            aus.push(i);
        }
    }
    aus
}

/// Ausreißer: Wert weicht um mehr als [`AUSREISSER_KMH`] vom Median des Fensters ab (er selbst + bis zu zwei
/// gültige Nachbarn je Seite).
pub fn ausreisser(werte: &[Option<f64>]) -> Vec<bool> {
    let g = gueltig(werte);
    werte
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let Some(v) = v else { return false };
            let k = g.iter().position(|&j| j == i).expect("gültig");
            let fenster: Vec<f64> =
                g[k.saturating_sub(2)..(k + 3).min(g.len())].iter().map(|&j| werte[j].unwrap()).collect();
            fenster.len() >= 3 && (v - median(fenster)).abs() > AUSREISSER_KMH
        })
        .collect()
}
