//! Datum und Uhrzeit aus dem Text der Einblendung (Lastenheft L-6): `2025-06-30 14:07:19`, `2025/08/17 10:03:44`,
//! `21/02/2026 07:12:09`, `02/14/2025 09:41:17`, `07.11.23, 08:14:52` …
//!
//! Ob Tag oder Monat vorne steht, stellt man an der Kamera ein; bei `04/05/2022` ist das am Text allein nicht zu
//! entscheiden. [`zeit_kandidaten`] liefert dann beide Lesarten, der Aufrufer wählt (z. B. die nächste zur Zeit aus
//! dem Dateinamen). Ein Punkt als Trenner (`07.11.23`) gilt immer als Tag.Monat.Jahr.

use crate::text::rx;
use fancy_regex::Regex;
use std::sync::LazyLock;

static DATUM_ZEIT: LazyLock<Regex> = LazyLock::new(|| {
    rx(r"(?<![\d.:/\-])(\d{1,4})([./\-])(\d{1,2})\2(\d{2,4})(?:,|\s)\s*(\d{1,2}):(\d{2}):(\d{2})(?![\d:])")
});

/// Tage seit 1970-01-01 (proleptischer gregorianischer Kalender).
fn tage(j: i64, m: i64, t: i64) -> i64 {
    let (y, mm) = if m <= 2 { (j - 1, m + 9) } else { (j, m - 3) };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * mm + 2) / 5 + t - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn tage_im_monat(j: i64, m: i64) -> i64 {
    match m {
        2 if (j % 4 == 0 && j % 100 != 0) || j % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Sekunden seit 1970 (Zeit der Einblendung, ohne Zeitzone) – `None`, wenn das Datum nicht gültig ist.
fn sekunden(j: i64, m: i64, t: i64, h: i64, mi: i64, s: i64) -> Option<f64> {
    let gueltig = (1990..=2100).contains(&j)
        && (1..=12).contains(&m)
        && (1..=tage_im_monat(j, m)).contains(&t)
        && h < 24
        && mi < 60
        && s < 60;
    gueltig.then(|| (tage(j, m, t) * 86_400 + h * 3600 + mi * 60 + s) as f64)
}

/// Alle Lesarten der ersten Datums- und Zeitangabe im Text (Sekunden seit 1970, Zeit der Einblendung): leer ohne
/// vollständige Angabe, zwei Werte, wenn Tag und Monat vertauscht sein können.
pub fn zeit_kandidaten(text: &str) -> Vec<f64> {
    let Ok(Some(m)) = DATUM_ZEIT.captures(text) else { return Vec::new() };
    let n = |i: usize| m.get(i).and_then(|g| g.as_str().parse::<i64>().ok());
    let (Some(a), Some(b), Some(c), Some(h), Some(mi), Some(s)) = (n(1), n(3), n(4), n(5), n(6), n(7)) else {
        return Vec::new();
    };
    let (len_a, len_c) = (m.get(1).map_or(0, |g| g.as_str().len()), m.get(4).map_or(0, |g| g.as_str().len()));
    let punkt = m.get(2).is_some_and(|g| g.as_str() == ".");
    let mut aus: Vec<f64> = Vec::new();
    let mut probieren = |j: i64, mo: i64, t: i64| {
        if let Some(z) = sekunden(j, mo, t, h, mi, s)
            && !aus.contains(&z)
        {
            aus.push(z);
        }
    };
    if len_a == 4 {
        // Jahr vorne: J-M-T
        if len_c <= 2 {
            probieren(a, b, c);
        }
    } else if len_c == 4 || len_c == 2 {
        let j = if len_c == 2 { 2000 + c } else { c };
        probieren(j, b, a); // T/M/J
        if !punkt {
            probieren(j, a, b); // M/T/J
        }
    }
    aus
}

/// Datum und Uhrzeit, wenn der Text sie eindeutig nennt.
pub fn zeit(text: &str) -> Option<f64> {
    match zeit_kandidaten(text).as_slice() {
        [z] => Some(*z),
        _ => None,
    }
}

/// `2026-03-14T09:26:50` (ohne Zeitzone).
pub fn zeit_iso(s: f64) -> String {
    let s = s.floor() as i64;
    let (tg, rest) = (s.div_euclid(86_400), s.rem_euclid(86_400));
    let z = tg + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let t = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let j = yoe + era * 400 + i64::from(m <= 2);
    format!("{j:04}-{m:02}-{t:02}T{:02}:{:02}:{:02}", rest / 3600, rest / 60 % 60, rest % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iso(text: &str) -> Vec<String> {
        zeit_kandidaten(text).into_iter().map(zeit_iso).collect()
    }

    #[test]
    fn schreibweisen() {
        assert_eq!(iso("2025-06-30 14:07:19 98 km/h"), ["2025-06-30T14:07:19"]);
        assert_eq!(iso("x 2025/08/17 10:03:44"), ["2025-08-17T10:03:44"]);
        assert_eq!(iso("21/02/2026 07:12:09"), ["2026-02-21T07:12:09"]);
        assert_eq!(iso("02/14/2025 09:41:17"), ["2025-02-14T09:41:17"]);
        assert_eq!(iso("07.11.23, 08:14:52. GPS"), ["2023-11-07T08:14:52"]);
        // Tag und Monat nicht zu unterscheiden
        assert_eq!(iso("04/05/2022 15:22:41"), ["2022-05-04T15:22:41", "2022-04-05T15:22:41"]);
        assert_eq!(zeit("04/05/2022 15:22:41"), None);
        assert_eq!(iso("03/03/2026 12:00:00"), ["2026-03-03T12:00:00"]);
        // unvollständig oder ungültig
        assert!(iso("11/04/2025 06:31:").is_empty());
        assert!(iso("03/03/2026").is_empty());
        assert!(iso("31.02.2026 10:00:00").is_empty());
        assert!(iso("2026-03-14 25:00:00").is_empty());
        // Schaltjahr
        assert_eq!(iso("29.02.2024 23:59:59"), ["2024-02-29T23:59:59"]);
        assert_eq!(zeit_iso(0.0), "1970-01-01T00:00:00");
    }
}
