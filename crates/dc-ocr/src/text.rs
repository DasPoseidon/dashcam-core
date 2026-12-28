//! Text der Einblendung → Tempo und Koordinaten.

use crate::{Lesung, rund};
use fancy_regex::Regex;

type Captures<'t> = fancy_regex::Captures<'t, str>;
use std::sync::LazyLock;

/// Plausibler Bereich (Breite/Länge). Außerhalb wird bei der Pixelschrift die Verwechslung `1` → `7` probiert, und
/// ein fehlender Dezimalpunkt wird so gesetzt, dass der Wert hineinfällt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Region {
    pub lat_min: f64,
    pub lon_min: f64,
    pub lat_max: f64,
    pub lon_max: f64,
}

/// Deutschland und Nachbarn.
pub const OCR_REGION: Region = Region { lat_min: 44.0, lon_min: 3.0, lat_max: 57.0, lon_max: 18.0 };

/// Regex mit ASCII-Ziffern für `\d` (wie in JavaScript).
pub(crate) fn rx(muster: &str) -> Regex {
    Regex::new(&muster.replace(r"\d", "[0-9]")).expect("gültiges Muster")
}

const SEP: &str = r"\s*[:'=\-]{0,2}\s*";

static KMH: LazyLock<Regex> = LazyLock::new(|| {
    rx(r"(?i)(?<![\dOo.,:/])([\dOo](?: ?[\dOo]){0,2}(?: ?[.,] ?\d{1,2})?)\s*(?:k\s*[mw]\s*/?\s*(?:4\s?)?h)")
});
/// Tempo in Meilen je Stunde („63MPH“, „63 mph“, OCR auch „MP/H“, „WPH“) – wird in km/h umgerechnet.
static MPH: LazyLock<Regex> = LazyLock::new(|| {
    rx(r"(?i)(?<![\dOo.,:/])([\dOo](?: ?[\dOo]){0,2}(?: ?[.,] ?\d{1,2})?)\s*(?:[mw]\s*/?\s*p\s*/?\s*h)(?![a-z])")
});
static PAAR: LazyLock<Regex> = LazyLock::new(|| rx(r"(?<![\d.])(\d{1,2}\.\d{4,})\s*[,;/]\s*(\d{1,3}\.\d{4,})(?!\d)"));
static STRICH_IM_TEMPO: LazyLock<Regex> =
    LazyLock::new(|| rx(r"(?i)(?<![\d/])(\d{1,2}) ?[/|] ?(\d)(?=\s*k\s*[mw]\s*/?\s*(?:4\s?)?h)"));
/// AZDOME zeigt ab 100 km/h Uhrzeit und Tempo ohne Lücke („12:34:56123.45KM/H“).
static ZEIT_AM_TEMPO: LazyLock<Regex> =
    LazyLock::new(|| rx(r"(?i)(\d{2} ?: ?\d{2} ?: ?\d{2})(?=\d{2,3} ?[.,] ?\d{1,2}\s*k\s*[mw])"));
/// Zeichenkette direkt vor dem Tempo, die mit einem Buchstaben endet („OB“ in „OBOKM/H“).
static KLEBT: LazyLock<Regex> = LazyLock::new(|| rx(r"(?<![A-Za-z0-9])[A-Za-z0-9]*[A-Za-z]$"));
const TEMPO_MAX: f64 = 300.0;
static ERSTER_GRAD: LazyLock<Regex> = LazyLock::new(|| rx(r"(\d{1,3})\s*°"));
static BUCHSTABE_AM_ENDE: LazyLock<Regex> = LazyLock::new(|| rx(&format!(r"(?i)[NSEW]{SEP}$")));

#[derive(Clone, Copy, PartialEq)]
enum Art {
    Dms,
    DmsNach,
    DmNach,
    Dm,
    Dez,
    Kompakt,
}

static KOORD: LazyLock<Vec<(Art, Regex)>> = LazyLock::new(|| {
    vec![
        // Grad/Minuten/Sekunden, Buchstabe davor: N52° 13' 41" (Kenwood)
        (Art::Dms, rx(&format!(r#"(?i)([NSEW]){SEP}(\d{{1,3}})\s*°\s*(\d{{1,2}})\s*'\s*(\d{{1,2}}(?:[.,]\d+)?)"#))),
        // Grad/Minuten/Sekunden, Buchstabe dahinter: 52°18'47.5"N
        (Art::DmsNach, rx(r#"(?i)(\d{1,3})\s*°\s*(\d{1,2})\s*'\s*(\d{1,2}(?:[.,]\d+)?)?\s*"?\s*([NSEW])"#)),
        // Grad + Dezimalminuten, Buchstabe dahinter: 9°12.345'E,50°1.234'N (70mai; OCR auch „12. 345'E“)
        // (folgt dem Buchstaben direkt eine Zahl, gehört er zur nächsten Angabe: „N 48° 12,5000' E 011° 34,2500'“)
        (
            Art::DmNach,
            rx(
                r"(?i)(?<![\d.])(\d{1,3})(?:\s*°\s*|\s+)(\d{1,2}[.,] ?\d{2,})\s*'?\s*([NSEW])(?![A-Za-z])(?!\s*[:']?\s*\d)",
            ),
        ),
        // Grad + Dezimalminuten: E8 27.4815 / N52 0.7142 (Transcend DrivePro)
        (Art::Dm, rx(&format!(r"(?i)([NSEW]){SEP}(\d{{1,3}})(?:\s*°\s*|\s+)(\d{{1,2}}[.,]\d{{2,}})"))),
        // Dezimalgrad: N:50.1234 E:10.4321 / N50.12340 E8.76540
        (Art::Dez, rx(&format!(r"(?i)([NSEW]){SEP}(\d{{1,3}}[.,]\d{{3,}})"))),
        // kompakt (Pixelschrift): Grad + Minuten + Minuten-Nachkommastellen, N48125000 E011342500
        (Art::Kompakt, rx(r"(?i)([NS])(\d{2})(\d{2})(\d{3,4})(?!\d)|([EW])(\d{3})(\d{2})(\d{3,4})(?!\d)")),
    ]
});

static N_EURO_ZIFFER: LazyLock<Regex> = LazyLock::new(|| rx(r"(?<=[\dSOo|!lI])[€£](?=[\dSOo|!lI:'])"));
static N_EURO_ANFANG: LazyLock<Regex> = LazyLock::new(|| rx(r"(?<![A-Za-z])[€£](?=\s?[:']?\s?\d)"));
static N_EURO_DOPPELT: LazyLock<Regex> = LazyLock::new(|| rx(r"(?<![A-Za-z])([NSEW])\s?[€£¢](?=\s?[:']?\s?\d)"));
/// Viofo A139 zeigt den Dezimalpunkt als winzigen Mittelpunkt, den OCR je nach Version als „·“, „-“, „:“, „-:“, „—“,
/// „~“, „=“ … liest, ebenso das Zeichen nach N/E („E-10:2345“): jedes Satzzeichen dazwischen gilt als Punkt.
/// Ein Buchstabe mitten in einer Zahl („410E0 1110“, Zahlensalat aus der Erkennung) ist keine Himmelsrichtung.
static N_PUNKT: LazyLock<Regex> = LazyLock::new(|| {
    rx(r"(?<![A-Za-z0-9])([NSEW])\s?[^\w\s]{0,2}\s?(\d{1,3})(?:\s*[^\w\s]+\s*_?|\s*_+\s*|\s+)(\d{4,})")
});
/// „EG.543211“ (Viofo A119 Mini 2): die 6 direkt nach dem Buchstaben als „G“ gelesen.
static N_G_SECHS: LazyLock<Regex> = LazyLock::new(|| rx(r"(?<![A-Za-z0-9])([NSEW])(\s?[:']?\s?)G(?=\s?[.,]\s?\d{3,})"));
/// Schrägstrich in den Nachkommastellen („E:10.3456/78“, „E10.3467/8/9“): dünne Ziffer doppelt gelesen.
static N_SCHRAEG: LazyLock<Regex> =
    LazyLock::new(|| rx(r"(?<![A-Za-z0-9])([NSEW]\s?[:']?\s?\d{1,3}[.,]\d{2,})((?:/\d+)+)(?![.,]?\d)"));
static N_OHNE_PUNKT: LazyLock<Regex> = LazyLock::new(|| rx(r"(?<![A-Za-z])([NSEW])(\s?:\s?)(\d{5,9})(?![\d.,])"));
static N_KENWOOD: LazyLock<Regex> = LazyLock::new(|| {
    rx(r#"(?<![A-Za-z"])([NSEW])\s?(\d{1,3})\s*(?:[°"]\s*|\s+)(\d{1,2})\s*[°'"]\s*(\d{1,2}(?:[.,]\d+)?)\s*["°]"#)
});
static N_PIXEL: LazyLock<Regex> = LazyLock::new(|| rx(r"(?<![A-Za-z])([NSEW])([\dSsOo|!lI]{7,10})(?![\dSsOo|!lI])"));
static GESPERRT: LazyLock<Regex> = LazyLock::new(|| {
    rx(
        r#"([NSEW])\s*[:=-]?\s*([\dOo](?:\s?[\dOo]){0,2})\s*°?\s*(\d\s?\d|\d)\s*['"]\s*(\d(?:\s?\d)?(?:\s?[.,]\s?\d(?:\s?\d){0,3})?)\s*"?"#,
    )
});

fn ersetzen(re: &Regex, t: &str, f: impl Fn(&Captures<'_>) -> String) -> String {
    re.replace_all(t, |c: &Captures<'_>| f(c)).into_owned()
}

fn g<'a>(c: &'a Captures<'_>, i: usize) -> &'a str {
    c.get(i).map_or("", |m| m.as_str())
}

/// Pixelschrift-Verleser in Koordinaten zu Ziffern machen (S→5, |/!/l/I→1, O→0, €→E), Dezimalpunkte reparieren.
fn koordinaten_normalisieren(t: &str, region: &Region) -> String {
    let t = ersetzen(&N_EURO_ZIFFER, t, |_| "E".into());
    let t = ersetzen(&N_EURO_ANFANG, &t, |_| "E".into());
    let t = ersetzen(&N_EURO_DOPPELT, &t, |c| g(c, 1).into());
    // breite Schrift „N50 .123456“, Mittelpunkt als Dezimalpunkt „N:50·1234“ → „N:50.1234“
    let t = ersetzen(&N_G_SECHS, &t, |c| format!("{}{}6", g(c, 1), g(c, 2)));
    let t = ersetzen(&N_PUNKT, &t, |c| format!("{}{}.{}", g(c, 1), g(c, 2), g(c, 3)));
    let t = ersetzen(&N_SCHRAEG, &t, |c| format!("{}{}", g(c, 1), g(c, 2).replace('/', "")));
    // Dezimalpunkt gar nicht gelesen („N:501234 E:104321“): so teilen, dass der Wert in die Region fällt
    let t = ersetzen(&N_OHNE_PUNKT, &t, |c| {
        let (b, sep, z) = (g(c, 1), g(c, 2), g(c, 3));
        let ist_lat = "NS".contains(&b.to_uppercase());
        let (lo, hi) = if ist_lat { (region.lat_min, region.lat_max) } else { (region.lon_min, region.lon_max) };
        let stellen: &[usize] = if ist_lat { &[2] } else { &[2, 1, 3] };
        for &k in stellen {
            let v: f64 = format!("{}.{}", &z[..k], &z[k..]).parse().unwrap_or(f64::NAN);
            if z.len() - k >= 4 && v >= lo && v <= hi {
                return format!("{b}{sep}{}.{}", &z[..k], &z[k..]);
            }
        }
        g(c, 0).into()
    });
    // Kenwood klein: Minuten-Strich als „°“ oder „"“ gelesen → „N52° 13' 41"“
    let t = ersetzen(&N_KENWOOD, &t, |c| format!("{}{}° {}' {}\"", g(c, 1), g(c, 2), g(c, 3), g(c, 4)));
    ersetzen(&N_PIXEL, &t, |c| {
        let z: String = g(c, 2)
            .chars()
            .map(|ch| match ch {
                'S' | 's' => '5',
                '|' | '!' | 'l' | 'I' => '1',
                'O' | 'o' => '0',
                x => x,
            })
            .collect();
        format!("{}{z}", g(c, 1))
    })
}

/// Grad/Minuten (kompakt) → Dezimalgrad; außerhalb der Region werden `1` durch `7` ersetzt (wenigste zuerst).
fn kompakt_wert(seite: &str, grad: &str, minuten: &str, nachkomma: &str, region: &Region) -> f64 {
    let ist_lat = "NS".contains(seite);
    let (lo, hi) = if ist_lat { (region.lat_min, region.lat_max) } else { (region.lon_min, region.lon_max) };
    let text: Vec<char> = format!("{grad}{minuten}{nachkomma}").chars().collect();
    let einsen: Vec<usize> = (0..text.len()).filter(|&i| text[i] == '1').collect();
    let gl = grad.chars().count();
    for n in 0..=einsen.len().min(3) {
        for auswahl in kombinationen(&einsen, n) {
            let k: String = text.iter().enumerate().map(|(i, &z)| if auswahl.contains(&i) { '7' } else { z }).collect();
            let gr: f64 = k[..gl].parse().unwrap_or(0.0);
            let mi: f64 = format!("{}.{}", &k[gl..gl + 2], &k[gl + 2..]).parse().unwrap_or(f64::NAN);
            if mi >= 60.0 {
                continue;
            }
            let v = gr + mi / 60.0;
            if v >= lo && v <= hi {
                return v;
            }
        }
    }
    let mi: f64 = format!("{minuten}.{nachkomma}").parse().unwrap_or(f64::NAN);
    if mi < 60.0 { grad.parse::<f64>().unwrap_or(0.0) + mi / 60.0 } else { 0.0 }
}

fn kombinationen(liste: &[usize], n: usize) -> Vec<Vec<usize>> {
    if n == 0 {
        return vec![vec![]];
    }
    let mut aus = Vec::new();
    for i in 0..liste.len() {
        for mut rest in kombinationen(&liste[i + 1..], n - 1) {
            rest.insert(0, liste[i]);
            aus.push(rest);
        }
    }
    aus
}

fn zahl(s: &str) -> f64 {
    s.replacen(',', ".", 1).parse().unwrap_or(f64::NAN)
}

fn ganz(s: &str) -> f64 {
    s.parse::<u64>().map_or(f64::NAN, |x| x as f64)
}

/// Buchstaben, als die enge oder dünne Schrift Ziffern liest (nur direkt am Tempo).
fn ziffer_am_tempo(c: char) -> char {
    match c {
        'O' | 'o' => '0',
        'S' | 's' => '5',
        'G' | 'B' => '6',
        'Z' => '2',
        'T' | 'I' | 'l' => '1',
        x => x,
    }
}

fn wert(art: Art, c: &Captures<'_>, region: &Region) -> (String, f64) {
    match art {
        Art::Dms => (g(c, 1).to_uppercase(), ganz(g(c, 2)) + ganz(g(c, 3)) / 60.0 + zahl(g(c, 4)) / 3600.0),
        Art::DmsNach => {
            let s = if g(c, 3).is_empty() { 0.0 } else { zahl(g(c, 3)) };
            (g(c, 4).to_uppercase(), ganz(g(c, 1)) + ganz(g(c, 2)) / 60.0 + s / 3600.0)
        }
        Art::DmNach => (g(c, 3).to_uppercase(), ganz(g(c, 1)) + zahl(&g(c, 2).replace(' ', "")) / 60.0),
        Art::Dm => (g(c, 1).to_uppercase(), ganz(g(c, 2)) + zahl(g(c, 3)) / 60.0),
        Art::Dez => (g(c, 1).to_uppercase(), zahl(g(c, 2))),
        Art::Kompakt => {
            let o = if c.get(1).is_some() { 1 } else { 5 };
            let seite = g(c, o).to_uppercase();
            let v = kompakt_wert(&seite, g(c, o + 1), g(c, o + 2), g(c, o + 3), region);
            (seite, v)
        }
    }
}

fn koordinaten(t: &str, region: &Region) -> (Option<f64>, Option<f64>) {
    let (mut lat, mut lon) = (None, None);
    let (mut lat_stellen, mut lon_stellen) = (None, None);
    // Grad/Min/Sek: Buchstabe vor dem ersten „°“-Wert → Format „Buchstabe davor“, sonst „dahinter“
    let davor = match ERSTER_GRAD.find(t).ok().flatten() {
        Some(m) => BUCHSTABE_AM_ENDE.is_match(&t[..m.start()]).unwrap_or(false),
        None => false,
    };
    for (art, re) in KOORD.iter() {
        if (*art == Art::Dms && !davor) || (*art == Art::DmsNach && davor) {
            continue;
        }
        for c in re.captures_iter(t).flatten() {
            let (seite, v) = wert(*art, &c, region);
            let ist_lat = seite == "N" || seite == "S";
            if ist_lat && lat.is_none() && v > 0.0 && v <= 90.0 {
                lat = Some(if seite == "S" { -v } else { v });
            } else if !ist_lat && lon.is_none() && v > 0.0 && v <= 180.0 {
                lon = Some(if seite == "W" { -v } else { v });
            } else {
                continue;
            }
            if *art == Art::Dez {
                let n = g(&c, 2).split(['.', ',']).nth(1).map_or(0, str::len);
                if ist_lat { lat_stellen = Some(n) } else { lon_stellen = Some(n) }
            }
        }
        if lat.is_some() && lon.is_some() {
            break;
        }
    }
    // Eine Kamera zeigt beide mit gleich vielen Nachkommastellen – fehlen zwei oder mehr, ist der Wert abgeschnitten
    // (Sonnenreflex auf der Einblendung: „N48.121212 E9.345“)
    if let (Some(a), Some(b)) = (lat_stellen, lon_stellen)
        && a.abs_diff(b) >= 2
    {
        return if a > b { (lat, None) } else { (None, lon) };
    }
    if (lat.is_none() || lon.is_none())
        && let Ok(Some(p)) = PAAR.captures(t)
    {
        let (a, b) = (zahl(g(&p, 1)), zahl(g(&p, 2)));
        if a > 0.0 && a <= 90.0 && b > 0.0 && b <= 180.0 {
            return (Some(a), Some(b));
        }
    }
    (lat, lon)
}

/// Gesperrte Schrift (Vantrue …): Leerzeichen in den Zahlen, `O` statt `0`, „°“ fehlt → `N051° 25' 52.44"`.
/// Nur als zweiter Versuch (würde sonst `52°18'47"N 9°12'33"E` falsch zuordnen).
pub fn gesperrt_normalisieren(t: &str) -> String {
    let z = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    ersetzen(&GESPERRT, t, |c| {
        format!("{}{}° {}' {}\" ", g(c, 1), z(g(c, 2)).replace(['O', 'o'], "0"), z(g(c, 3)), z(g(c, 4)))
    })
}

/// OCR-Text → Tempo (km/h) und Position, soweit erkannt (Breite und Länge unabhängig gesucht; eine Position gibt es
/// nur mit beiden).
pub fn auswerten(text: &str, region: &Region) -> Lesung {
    let t: String = text
        .chars()
        .map(|c| match c {
            '’' | '‘' | '′' | '´' => '\'',
            '”' | '“' | '″' => '"',
            'º' => '°',
            x => x,
        })
        .collect();
    let mut aus = Lesung::default();
    let t = koordinaten_normalisieren(&t, region);
    // „117KMH“ → „11/7KMH“ gelesen (dünne Ziffer als Strich) – sonst bliebe nur „7“
    let t = ersetzen(&STRICH_IM_TEMPO, &t, |c| format!("{}{}", g(c, 1), g(c, 2)));
    let t = ersetzen(&ZEIT_AM_TEMPO, &t, |c| format!("{} ", g(c, 1)));
    let tempo = |m: &Captures| {
        let z: String =
            g(m, 1).chars().filter(|c| *c != ' ').map(|c| if c == 'O' || c == 'o' { '0' } else { c }).collect();
        Some(zahl(&z)).filter(|v| !v.is_nan())
    };
    if let Ok(Some(m)) = KMH.captures(t.as_str()) {
        aus.kmh = tempo(&m);
        // Buchstabe klebt am Tempo („OBOKM/H“ = 060, „TT4KM/H“ = 114): als Ziffer deuten, wenn es aufgeht
        let start = m.get(1).map_or(0, |x| x.start());
        if !g(&m, 1).contains(['.', ','])
            && let Ok(Some(davor)) = KLEBT.find(&t[..start])
        {
            aus.kmh_unsicher = true;
            let roh: String = format!("{}{}", davor.as_str(), g(&m, 1).replace(' ', ""));
            let z: String = roh.chars().map(ziffer_am_tempo).collect();
            if z.len() <= 3 && z.bytes().all(|b| b.is_ascii_digit()) && ganz(&z) <= TEMPO_MAX {
                aus.kmh = Some(ganz(&z));
            }
        }
    } else if let Ok(Some(m)) = MPH.captures(t.as_str()) {
        aus.kmh = tempo(&m).map(|v| rund(v * 1.609_344, 1));
    }
    let (mut lat, mut lon) = koordinaten(&t, region);
    if lat.is_none() || lon.is_none() {
        let (la, lo) = koordinaten(&gesperrt_normalisieren(&t), region);
        if la.is_some() && lo.is_some() {
            (lat, lon) = (la, lo);
        }
    }
    if let (Some(la), Some(lo)) = (lat, lon) {
        aus.lat = Some(rund(la, 6));
        aus.lon = Some(rund(lo, 6));
    }
    aus.zeit_s = crate::zeit::zeit(text);
    aus
}
