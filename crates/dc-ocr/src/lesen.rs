//! Von Hand eingefügte Koordinaten lesen.

use crate::rund;
use crate::text::{OCR_REGION, auswerten};
use fancy_regex::Regex;
use std::sync::LazyLock;

fn rx(m: &str) -> Regex {
    Regex::new(&m.replace(r"\d", "[0-9]")).expect("gültiges Muster")
}

static LINK_AT: LazyLock<Regex> = LazyLock::new(|| rx(r"@(-?\d{1,2}\.\d+),(-?\d{1,3}\.\d+)"));
static LINK_Q: LazyLock<Regex> =
    LazyLock::new(|| rx(r"(?i)[?&](?:q|query|ll|mlat)=(-?\d{1,2}\.\d+)(?:,|&mlon=|%2C)(-?\d{1,3}\.\d+)"));
static LINK_MAP: LazyLock<Regex> = LazyLock::new(|| rx(r"#map=\d+/(-?\d{1,2}\.\d+)/(-?\d{1,3}\.\d+)"));
static EINFACH: LazyLock<Regex> = LazyLock::new(|| {
    rx(r"(?i)^\s*(-?\d{1,2}(?:[.,]\d+)?)\s*°?\s*([NS])?\s*(?:[,;]\s*|\s+)(-?\d{1,3}(?:[.,]\d+)?)\s*°?\s*([EOW])?\s*$")
});
static DMS: LazyLock<Regex> =
    LazyLock::new(|| rx(r#"(?i)(\d{1,3})\s*°\s*(\d{1,2})\s*'\s*(\d{1,2}(?:[.,]\d+)?)\s*"?\s*([NSEOW])"#));

fn zahl(s: &str) -> f64 {
    s.replacen(',', ".", 1).parse().unwrap_or(f64::NAN)
}

/// Von Hand eingefügte Koordinaten → (Breite, Länge): `51.4312, 6.7561` (Google Maps), `51,4312 6,7561`,
/// `51°25'52.4"N 6°45'22.0"E`, Dashcam-Einblendung, Links von Google Maps (`…/@51.43,6.75,17z`, `?q=51.43,6.75`)
/// und OpenStreetMap (`#map=17/51.43/6.75`, `?mlat=…&mlon=…`).
pub fn koordinaten_lesen(text: &str) -> Option<(f64, f64)> {
    let mut t = text.trim().to_owned();
    if t.is_empty() {
        return None;
    }
    for re in [&*LINK_AT, &*LINK_Q, &*LINK_MAP] {
        if let Ok(Some(c)) = re.captures(t.as_str()) {
            t = format!("{}, {}", &c[1], &c[2]);
            break;
        }
    }
    let t: String = t
        .chars()
        .map(|c| match c {
            '’' | '‘' | '′' | '´' => '\'',
            '”' | '“' | '″' => '"',
            'º' => '°',
            x => x,
        })
        .collect();
    let (lat, lon) = if let Ok(Some(m)) = EINFACH.captures(t.as_str()) {
        let mut la = zahl(&m[1]);
        let mut lo = zahl(&m[3]);
        if m.get(2).is_some_and(|x| x.as_str().eq_ignore_ascii_case("S")) {
            la = -la;
        }
        if m.get(4).is_some_and(|x| x.as_str().eq_ignore_ascii_case("W")) {
            lo = -lo;
        }
        (la, lo)
    } else {
        let dms: Vec<_> = DMS.captures_iter(t.as_str()).flatten().collect();
        if dms.len() == 2 {
            let (mut la, mut lo) = (None, None);
            for c in &dms {
                let v = zahl(&c[1]) + zahl(&c[2]) / 60.0 + zahl(&c[3]) / 3600.0;
                let r = c[4].to_uppercase();
                let v = if r == "S" || r == "W" { -v } else { v };
                if r == "N" || r == "S" { la = Some(v) } else { lo = Some(v) }
            }
            (la?, lo?)
        } else {
            let w = auswerten(&t, &OCR_REGION);
            (w.lat?, w.lon?)
        }
    };
    ((-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)).then(|| (rund(lat, 6), rund(lon, 6)))
}
