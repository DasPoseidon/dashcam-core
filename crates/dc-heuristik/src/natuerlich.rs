//! Natürliche Sortierung für Dateinamen: Zahlen nach Wert („Fahrt_2“ vor „Fahrt_10“), Buchstaben ohne Rücksicht
//! auf Groß-/Kleinschreibung und Umlaute (wie `Intl.Collator('de', { numeric: true, sensitivity: 'base' })`).

use std::cmp::Ordering;

fn grundbuchstabe(c: char) -> String {
    match c {
        'ä' | 'Ä' | 'à' | 'á' | 'â' | 'À' | 'Á' | 'Â' => "a".into(),
        'ö' | 'Ö' | 'ò' | 'ó' | 'ô' | 'Ò' | 'Ó' | 'Ô' => "o".into(),
        'ü' | 'Ü' | 'ù' | 'ú' | 'û' | 'Ù' | 'Ú' | 'Û' => "u".into(),
        'é' | 'è' | 'ê' | 'É' | 'È' | 'Ê' => "e".into(),
        'ß' => "ss".into(),
        _ => c.to_lowercase().collect(),
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Stueck {
    Zahl(u128, usize),
    Text(String),
}

fn zerlegen(s: &str) -> Vec<Stueck> {
    let mut aus = Vec::new();
    let mut zeichen = s.chars().peekable();
    while let Some(&c) = zeichen.peek() {
        if c.is_ascii_digit() {
            let mut z = String::new();
            while let Some(&d) = zeichen.peek().filter(|d| d.is_ascii_digit()) {
                z.push(d);
                zeichen.next();
            }
            let wert = z.trim_start_matches('0').parse().unwrap_or(0);
            aus.push(Stueck::Zahl(wert, z.len()));
        } else {
            let mut t = String::new();
            while let Some(&d) = zeichen.peek().filter(|d| !d.is_ascii_digit()) {
                t.push_str(&grundbuchstabe(d));
                zeichen.next();
            }
            aus.push(Stueck::Text(t));
        }
    }
    aus
}

/// Vergleicht zwei Namen natürlich; bei Gleichstand entscheidet der genaue Text (stabile Gesamtordnung).
pub fn vergleichen(a: &str, b: &str) -> Ordering {
    let (za, zb) = (zerlegen(a), zerlegen(b));
    for (x, y) in za.iter().zip(&zb) {
        let o = match (x, y) {
            (Stueck::Zahl(a, _), Stueck::Zahl(b, _)) => a.cmp(b),
            (Stueck::Text(a), Stueck::Text(b)) => a.cmp(b),
            (Stueck::Zahl(..), Stueck::Text(_)) => Ordering::Less,
            (Stueck::Text(_), Stueck::Zahl(..)) => Ordering::Greater,
        };
        if o != Ordering::Equal {
            return o;
        }
    }
    za.len().cmp(&zb.len()).then_with(|| a.cmp(b))
}
