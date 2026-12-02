//! Fahrten: Clips, zwischen denen höchstens eine einstellbare Lücke liegt.

use serde::Serialize;

/// Standard für die größte Lücke innerhalb einer Fahrt (s).
pub const STANDARD_LUECKE_S: f64 = 300.0;
/// Kleinere Lücken (Dateiwechsel der Kamera) gelten nicht als Aufnahmelücke (s).
pub const DATEIWECHSEL_S: f64 = 2.0;

/// Ein Clip mit Lage auf der Zeitachse (Sekunden, beliebiger gemeinsamer Bezug, z. B. Unix-Zeit).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Clip<Id> {
    pub id: Id,
    pub start_s: f64,
    pub dauer_s: f64,
}

/// Eine Fahrt.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Fahrt<Id> {
    pub start_s: f64,
    pub ende_s: f64,
    /// Clips in zeitlicher Reihenfolge (Perspektiven derselben Zeit stehen nebeneinander).
    pub clips: Vec<Id>,
    /// Aufnahmelücken innerhalb der Fahrt `(von, bis)`.
    pub luecken: Vec<(f64, f64)>,
}

impl<Id> Fahrt<Id> {
    pub fn dauer_s(&self) -> f64 {
        self.ende_s - self.start_s
    }
}

/// Clips zu Fahrten zusammenfassen: Eine neue Fahrt beginnt, wenn der nächste Clip mehr als `max_luecke_s` nach dem
/// Ende aller bisherigen beginnt. Überlappende Clips (Perspektiven) gehören zur selben Fahrt.
pub fn bilden<Id: Clone>(clips: &[Clip<Id>], max_luecke_s: f64) -> Vec<Fahrt<Id>> {
    let mut sortiert: Vec<&Clip<Id>> = clips.iter().filter(|c| c.start_s.is_finite()).collect();
    sortiert.sort_by(|a, b| a.start_s.total_cmp(&b.start_s));
    let mut aus: Vec<Fahrt<Id>> = Vec::new();
    for c in sortiert {
        let ende = c.start_s + c.dauer_s.max(0.0);
        match aus.last_mut() {
            Some(f) if c.start_s - f.ende_s <= max_luecke_s => {
                if c.start_s - f.ende_s > DATEIWECHSEL_S {
                    f.luecken.push((f.ende_s, c.start_s));
                }
                f.ende_s = f.ende_s.max(ende);
                f.clips.push(c.id.clone());
            }
            _ => aus.push(Fahrt { start_s: c.start_s, ende_s: ende, clips: vec![c.id.clone()], luecken: vec![] }),
        }
    }
    aus
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(id: u32, start: f64, dauer: f64) -> Clip<u32> {
        Clip { id, start_s: start, dauer_s: dauer }
    }

    #[test]
    fn fahrten_und_luecken() {
        let clips = [
            c(1, 0.0, 60.0),
            c(2, 0.0, 60.0), // Heck zur selben Zeit
            c(3, 60.5, 60.0),
            c(4, 150.0, 60.0),  // 29,5 s Lücke (Stromausfall)
            c(5, 1000.0, 60.0), // neue Fahrt
            c(6, f64::NAN, 1.0),
        ];
        let f = bilden(&clips, STANDARD_LUECKE_S);
        assert_eq!(f.len(), 2);
        assert_eq!(f[0].clips, [1, 2, 3, 4]);
        assert_eq!(f[0].luecken, [(120.5, 150.0)]);
        assert_eq!((f[0].start_s, f[0].ende_s), (0.0, 210.0));
        assert_eq!(f[1].clips, [5]);
        assert_eq!(bilden(&clips, 10.0).len(), 3);
    }
}
