//! Positionen bereinigen: Sprünge (Verleser) und Punkte im Meer.

use crate::geo::zu_weit;
use crate::land::an_land;
use crate::median;
use crate::spur::{Hinweis, Spur};

/// Einzelne Positionen, die weit von ihren Nachbarn wegspringen (Verleser wie 51,2864 → 51,2364), verwerfen – das
/// Tempo bleibt. Maßstab ist der Median der je `nachbarn` Positionen davor und danach, so reißt ein Ausreißer seine
/// Nachbarn nicht mit. → Anzahl verworfen.
pub fn spruenge_verwerfen(spur: &mut Spur, nachbarn: usize) -> usize {
    let pos: Vec<usize> = (0..spur.punkte.len()).filter(|&i| spur.punkte[i].hat_position()).collect();
    let p = |i: usize| &spur.punkte[pos[i]];
    let mut weg = Vec::new();
    for i in 0..pos.len() {
        let nb: Vec<usize> = (i.saturating_sub(nachbarn)..i).chain(i + 1..(i + 1 + nachbarn).min(pos.len())).collect();
        if nb.len() < 2 {
            continue;
        }
        let mitte = (median(nb.iter().map(|&j| p(j).lat.unwrap())), median(nb.iter().map(|&j| p(j).lon.unwrap())));
        let dt = nb.iter().map(|&j| (p(i).t_ms - p(j).t_ms).abs()).max().unwrap_or(0) as f64 / 1000.0;
        if zu_weit(mitte, (p(i).lat.unwrap(), p(i).lon.unwrap()), dt) {
            weg.push(pos[i]);
        }
    }
    entfernen(spur, &weg);
    if !weg.is_empty() {
        spur.hinweise.push(Hinweis::PositionenGesprungen { anzahl: weg.len() });
    }
    weg.len()
}

/// Positionen mitten im Meer verwerfen (das Tempo bleibt). → Anzahl verworfen.
pub fn im_meer_verwerfen(spur: &mut Spur) -> usize {
    let weg: Vec<usize> = (0..spur.punkte.len())
        .filter(|&i| {
            let p = &spur.punkte[i];
            matches!((p.lat, p.lon), (Some(la), Some(lo)) if !an_land(la, lo, 3.0))
        })
        .collect();
    entfernen(spur, &weg);
    if !weg.is_empty() {
        spur.hinweise.push(Hinweis::PositionenImMeer { anzahl: weg.len() });
    }
    weg.len()
}

fn entfernen(spur: &mut Spur, weg: &[usize]) {
    if weg.is_empty() {
        return;
    }
    for &i in weg {
        spur.punkte[i].lat = None;
        spur.punkte[i].lon = None;
    }
    spur.punkte.retain(|p| p.lat.is_some() || p.kmh.is_some());
}
