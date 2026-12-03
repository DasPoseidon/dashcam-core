//! Fahrten: Clips, zwischen denen höchstens eine einstellbare Lücke liegt.

use serde::{Deserialize, Serialize};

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

/// Fahrten von Hand getrennt oder zusammengeführt (Zeiten wie [`Clip::start_s`]).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Eingriffe {
    /// Hier beginnt eine neue Fahrt (Beginn eines Clips).
    #[serde(default)]
    pub trennen: Vec<f64>,
    /// Die Fahrt, die hier beginnt, gehört trotz Lücke zur vorherigen.
    #[serde(default)]
    pub verbinden: Vec<f64>,
}

/// So nah muss ein Clipbeginn an der Zeit eines Eingriffs liegen (s).
const EINGRIFF_TOLERANZ_S: f64 = 1.0;

impl Eingriffe {
    fn trifft(zeiten: &[f64], t: f64) -> bool {
        zeiten.iter().any(|z| (z - t).abs() < EINGRIFF_TOLERANZ_S)
    }

    /// Bei `t` trennen; war dort zusammengeführt, wird nur das aufgehoben.
    pub fn trennen_bei(&mut self, t: f64) {
        let vorher = self.verbinden.len();
        self.verbinden.retain(|z| (z - t).abs() >= EINGRIFF_TOLERANZ_S);
        if self.verbinden.len() == vorher && !Self::trifft(&self.trennen, t) {
            self.trennen.push(t);
        }
    }

    /// Die Fahrt, die bei `t` beginnt, mit der vorherigen zusammenführen; war dort getrennt, wird nur das aufgehoben.
    pub fn verbinden_bei(&mut self, t: f64) {
        let vorher = self.trennen.len();
        self.trennen.retain(|z| (z - t).abs() >= EINGRIFF_TOLERANZ_S);
        if self.trennen.len() == vorher && !Self::trifft(&self.verbinden, t) {
            self.verbinden.push(t);
        }
    }

    /// Alle Eingriffe zwischen `von` und `bis` entfernen.
    pub fn aufheben(&mut self, von: f64, bis: f64) {
        let drin = |z: &f64| *z >= von - EINGRIFF_TOLERANZ_S && *z <= bis + EINGRIFF_TOLERANZ_S;
        self.trennen.retain(|z| !drin(z));
        self.verbinden.retain(|z| !drin(z));
    }

    /// Gibt es Eingriffe zwischen `von` und `bis`?
    pub fn zwischen(&self, von: f64, bis: f64) -> bool {
        self.trennen
            .iter()
            .chain(&self.verbinden)
            .any(|z| *z >= von - EINGRIFF_TOLERANZ_S && *z <= bis + EINGRIFF_TOLERANZ_S)
    }
}

/// Clips zu Fahrten zusammenfassen: Eine neue Fahrt beginnt, wenn der nächste Clip mehr als `max_luecke_s` nach dem
/// Ende aller bisherigen beginnt. Überlappende Clips (Perspektiven) gehören zur selben Fahrt.
pub fn bilden<Id: Clone>(clips: &[Clip<Id>], max_luecke_s: f64) -> Vec<Fahrt<Id>> {
    bilden_mit(clips, max_luecke_s, &Eingriffe::default())
}

/// Wie [`bilden`], mit Trennungen und Zusammenführungen von Hand (L-8.1).
pub fn bilden_mit<Id: Clone>(clips: &[Clip<Id>], max_luecke_s: f64, eingriffe: &Eingriffe) -> Vec<Fahrt<Id>> {
    let mut sortiert: Vec<&Clip<Id>> = clips.iter().filter(|c| c.start_s.is_finite()).collect();
    sortiert.sort_by(|a, b| a.start_s.total_cmp(&b.start_s));
    let mut aus: Vec<Fahrt<Id>> = Vec::new();
    for c in sortiert {
        let ende = c.start_s + c.dauer_s.max(0.0);
        let dazu = |f: &Fahrt<Id>| {
            if c.start_s - f.start_s >= EINGRIFF_TOLERANZ_S && Eingriffe::trifft(&eingriffe.trennen, c.start_s) {
                return false;
            }
            c.start_s - f.ende_s <= max_luecke_s || Eingriffe::trifft(&eingriffe.verbinden, c.start_s)
        };
        match aus.last_mut() {
            Some(f) if dazu(f) => {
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
    fn von_hand_trennen_und_verbinden() {
        // zwei Perspektiven je Minute, zwei Fahrten mit 900 s Abstand
        let clips = [c(1, 0.0, 60.0), c(2, 0.0, 60.0), c(3, 60.0, 60.0), c(4, 60.5, 60.0), c(5, 1020.0, 60.0)];
        let mut e = Eingriffe::default();
        e.trennen_bei(60.0);
        let f = bilden_mit(&clips, STANDARD_LUECKE_S, &e);
        assert_eq!(f.iter().map(|f| f.clips.clone()).collect::<Vec<_>>(), [vec![1, 2], vec![3, 4], vec![5]]);
        e.verbinden_bei(1020.0);
        let f = bilden_mit(&clips, STANDARD_LUECKE_S, &e);
        assert_eq!(f.iter().map(|f| f.clips.clone()).collect::<Vec<_>>(), [vec![1, 2], vec![3, 4, 5]]);
        assert_eq!(f[1].luecken, [(120.5, 1020.0)]);
        // Zusammenführen an der Trennung hebt sie nur auf
        e.verbinden_bei(60.0);
        assert!(e.trennen.is_empty());
        assert_eq!(bilden_mit(&clips, STANDARD_LUECKE_S, &e).len(), 1);
        assert!(e.zwischen(1000.0, 1100.0));
        e.aufheben(0.0, 2000.0);
        assert_eq!(e, Eingriffe::default());
        // ohne Eingriffe wie bisher
        assert_eq!(bilden_mit(&clips, STANDARD_LUECKE_S, &e), bilden(&clips, STANDARD_LUECKE_S));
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
