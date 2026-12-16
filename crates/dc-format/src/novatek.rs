//! Novatek-GPS („freeGPS“-Blöcke) – geschrieben von Viofo und vielen anderen Kameras mit Novatek-Chipsatz.
//!
//! Je Sekunde ein Block (meist 0x8000 Bytes) in den Mediendaten: Kopf `<Größe> "free" "GPS "`, danach Datum/Uhrzeit,
//! Status, Breite/Länge (als `GGMM.MMMM`), Tempo in Knoten, Kurs. Gefunden werden die Blöcke über einen
//! `gps `-Index in `moov` (Position + Größe je Block) oder – fehlt er – durch Durchsuchen der Mediendaten.
//!
//! Unterstützte Aufbauten (nach exiftool, `QuickTimeStream.pl`):
//! - [`Variante::A119s`]: Werte ab 0x30, Status/Richtungen bei 0x48, Gleitkommawerte ab 0x4c (klassisches Novatek).
//! - [`Variante::A119v3`]: Werte ab 0x10, Status/Richtungen bei 0x28, Gleitkommawerte ab 0x2c, Beschleunigung bei
//!   0x3c (Viofo A119 V3, A129 u. a.).
//! - [`Variante::Vantrue`]: Uhrzeit ab 0x10, Status bei 0x1c, Breite/Länge/Tempo/Kurs als double ab 0x20 (Richtungen
//!   je hinter dem Wert), Datum ab 0x50, Beschleunigung in Tausendstel g ab 0x5c, dahinter ein NMEA-Satz (Vantrue E2,
//!   Aufbau aus einer echten Datei abgeleitet).
//!
//! Verschlüsselte Varianten anderer Hersteller werden (noch) nicht gelesen.

use dc_begleit::{Begleitdatei, Punkt};
use dc_io::ReadAt;
use dc_mp4::{Ergebnis, Film, kind};
use serde::Serialize;
use serde_json::json;

/// Aufbau eines Blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Variante {
    A119s,
    A119v3,
    Vantrue,
}

/// Datum und Uhrzeit laut GPS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Zeit {
    pub jahr: u32,
    pub monat: u32,
    pub tag: u32,
    pub stunde: u32,
    pub minute: u32,
    pub sekunde: u32,
    /// Ortszeit statt UTC (manche Kameras schreiben das absolute Jahr und Ortszeit).
    pub ortszeit: bool,
}

impl Zeit {
    /// `2026-03-14T09:26:50Z` (UTC) bzw. ohne `Z` bei Ortszeit.
    pub fn iso(&self) -> String {
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}{}",
            self.jahr,
            self.monat,
            self.tag,
            self.stunde,
            self.minute,
            self.sekunde,
            if self.ortszeit { "" } else { "Z" }
        )
    }
}

/// Ein GPS-Punkt.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NovatekPunkt {
    pub zeit: Zeit,
    /// Dezimalgrad, Süd negativ.
    pub lat: f64,
    /// Dezimalgrad, West negativ.
    pub lon: f64,
    /// Tempo in km/h (gespeichert in Knoten).
    pub kmh: f64,
    pub kurs: f64,
    /// Beschleunigung, falls vorhanden – Einheit je Kamera (Viofo: Rohwerte / 256, je nach Modell g oder m/s²;
    /// Vantrue: g).
    pub beschleunigung: Option<[f64; 3]>,
    pub variante: Variante,
}

fn u32le(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}
fn f32le(b: &[u8], i: usize) -> Option<f64> {
    Some(f64::from(f32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?)))
}
fn f64le(b: &[u8], i: usize) -> Option<f64> {
    Some(f64::from_le_bytes(b.get(i..i + 8)?.try_into().ok()?))
}

/// `GGMM.MMMM` → Dezimalgrad.
fn grad(v: f64) -> f64 {
    let g = (v / 100.0).trunc();
    g + (v - g * 100.0) / 60.0
}

fn ist_base64_oder_text(s: &[u8]) -> bool {
    let ohne_nullen = s.iter().rposition(|&c| c != 0).map_or(&s[..0], |i| &s[..=i]);
    let base64 = (8..=22).contains(&ohne_nullen.len())
        && ohne_nullen.iter().all(|&c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/' | b'='));
    let text = ohne_nullen.contains(&b'.') && ohne_nullen.iter().all(|&c| c.is_ascii_digit() || c == b'.');
    base64 || text
}

/// Vantrue E2: alle Werte als double, je eine Richtungsangabe dahinter (siehe Modulbeschreibung).
fn vantrue_lesen(b: &[u8]) -> Option<NovatekPunkt> {
    let (status, ns, ew) = (*b.get(0x1c)?, *b.get(0x28)?, *b.get(0x38)?);
    if !(matches!(status, b'A' | b'V')
        && matches!(ns, b'N' | b'S')
        && matches!(ew, b'E' | b'W')
        && b.get(0x1d..0x20)? == [0, 0, 0]
        && b.len() >= 0x68)
    {
        return None;
    }
    if status != b'A' {
        return None;
    }
    let w = |i: usize| u32le(b, i);
    let (stunde, minute, sekunde) = (w(0x10)?, w(0x14)?, w(0x18)?);
    let (jahr, monat, tag) = (w(0x50)?, w(0x54)?, w(0x58)?);
    if !(1..=12).contains(&monat) || !(1..=31).contains(&tag) || stunde > 24 || minute > 59 || sekunde > 60 {
        return None;
    }
    let (lat, lon, knoten, kurs) = (f64le(b, 0x20)?, f64le(b, 0x30)?, f64le(b, 0x40)?, f64le(b, 0x48)?);
    if !(0.0..=9000.0).contains(&lat) || !(0.0..=18000.0).contains(&lon) || !(0.0..1000.0).contains(&knoten) {
        return None;
    }
    let a = |i: usize| f64::from(i32::from_le_bytes(b[i..i + 4].try_into().unwrap())) / 1000.0;
    let beschleunigung = (b[0x5c..0x68] != [0u8; 12]).then(|| [a(0x5c), a(0x60), a(0x64)]);
    Some(NovatekPunkt {
        zeit: Zeit {
            jahr: if jahr < 2000 { jahr + 2000 } else { jahr },
            monat,
            tag,
            stunde,
            minute,
            sekunde,
            ortszeit: false,
        },
        lat: if ns == b'S' { -grad(lat) } else { grad(lat) },
        lon: if ew == b'W' { -grad(lon) } else { grad(lon) },
        kmh: knoten * 1.852,
        kurs,
        beschleunigung,
        variante: Variante::Vantrue,
    })
}

/// Einen Block (ab dem Größenfeld) auswerten. `None` ohne GPS-Fix oder bei unbekanntem Aufbau.
pub fn block_lesen(b: &[u8]) -> Option<NovatekPunkt> {
    if b.len() < 92 || b.get(4..12)? != b"freeGPS " {
        return None;
    }
    if matches!(b.get(0x1c), Some(b'A' | b'V')) && matches!(b.get(0x28), Some(b'N' | b'S')) {
        return vantrue_lesen(b);
    }
    let richtung = |i: usize| -> Option<(bool, bool)> {
        let (a, ns, ew) = (b[i], b[i + 1], b[i + 2]);
        (a == b'A' && matches!(ns, b'N' | b'S') && matches!(ew, b'E' | b'W')).then_some((ns == b'S', ew == b'W'))
    };
    let (variante, basis_zeit, (sued, west), lat, lon, knoten, kurs) =
        if b[37..40] == [0, 0, 0] && b[40] == b'A' && matches!(b[41], b'N' | b'S') && matches!(b[42], b'E' | b'W') {
            // Verschlüsselte/als Text gespeicherte Koordinaten (andere Hersteller) nicht als Zahlen deuten
            if b.len() >= 0x78 && (ist_base64_oder_text(&b[0x2c..0x40]) && ist_base64_oder_text(&b[0x40..0x54])) {
                return None;
            }
            (Variante::A119v3, 0x10, richtung(40)?, f32le(b, 0x2c)?, f32le(b, 0x30)?, f32le(b, 0x34)?, f32le(b, 0x38)?)
        } else {
            let r = richtung(0x48)?;
            let (mut lat, mut lon) = (f32le(b, 0x4c)?, f32le(b, 0x50)?);
            // Manche Kameras (Transcend) speichern zusätzlich genauere double-Werte
            if let (Some(l2), Some(o2)) = (f64le(b, 0x70), f64le(b, 0x80))
                && (l2 - lat).abs() < 0.001
                && (o2 - lon).abs() < 0.001
            {
                (lat, lon) = (l2, o2);
            }
            (Variante::A119s, 0x30, r, lat, lon, f32le(b, 0x54)?, f32le(b, 0x58)?)
        };
    let w = |k: usize| u32le(b, basis_zeit + 4 * k);
    let (stunde, minute, sekunde, jahr, monat, tag) = (w(0)?, w(1)?, w(2)?, w(3)?, w(4)?, w(5)?);
    if !(1..=12).contains(&monat) || !(1..=31).contains(&tag) || stunde > 24 || minute > 59 || sekunde > 60 {
        return None;
    }
    let beschleunigung = (variante == Variante::A119v3)
        .then(|| &b[60..72])
        .filter(|t| *t != [0u8; 12] && *t != [1, 0, 2, 0, 3, 0, 4, 0, 5, 0, 6, 0])
        .map(|t| {
            let a = |i: usize| f64::from(i32::from_le_bytes(t[i..i + 4].try_into().unwrap())) / 256.0;
            [a(0), a(4), a(8)]
        });
    let (lat, lon) = (grad(lat), grad(lon));
    Some(NovatekPunkt {
        zeit: Zeit {
            jahr: if jahr < 2000 { jahr + 2000 } else { jahr },
            monat,
            tag,
            stunde,
            minute,
            sekunde,
            ortszeit: jahr >= 2000 && variante == Variante::A119v3,
        },
        lat: if sued { -lat } else { lat },
        lon: if west { -lon } else { lon },
        kmh: knoten * 1.852,
        kurs,
        beschleunigung,
        variante,
    })
}

/// Größe eines geschriebenen Blocks (Bytes). Kameras schreiben meist 0x8000; die Leser brauchen nur den Anfang.
pub const BLOCK_GROESSE: usize = 0x100;

/// Dezimalgrad → `GGMM.MMMM` (Betrag).
fn ggmm(grad: f64) -> f32 {
    let a = grad.abs();
    let g = a.trunc();
    (g * 100.0 + (a - g) * 60.0) as f32
}

/// Einen Block im Aufbau der Viofo A119 V3 schreiben – Gegenstück zu [`block_lesen`], zum Einbetten in eigene
/// Dateien (Zuschnitte). Ganzer Block ab dem Größenfeld (`<Größe> "free" "GPS "`), [`BLOCK_GROESSE`] Bytes. Ortszeit
/// wird wie bei der A119 V3 mit vierstelligem Jahr geschrieben, UTC mit zweistelligem; die Beschleunigung fehlt.
pub fn block_schreiben(p: &NovatekPunkt) -> Vec<u8> {
    let mut b = vec![0u8; BLOCK_GROESSE];
    b[..4].copy_from_slice(&(BLOCK_GROESSE as u32).to_be_bytes());
    b[4..12].copy_from_slice(b"freeGPS ");
    let z = &p.zeit;
    let jahr = if z.ortszeit { z.jahr } else { z.jahr.saturating_sub(2000) };
    for (i, w) in [z.stunde, z.minute, z.sekunde, jahr, z.monat, z.tag].into_iter().enumerate() {
        b[0x10 + 4 * i..0x14 + 4 * i].copy_from_slice(&w.to_le_bytes());
    }
    b[0x28] = b'A';
    b[0x29] = if p.lat < 0.0 { b'S' } else { b'N' };
    b[0x2a] = if p.lon < 0.0 { b'W' } else { b'E' };
    let knoten = (p.kmh / 1.852) as f32;
    for (i, w) in [ggmm(p.lat), ggmm(p.lon), knoten, p.kurs as f32].into_iter().enumerate() {
        b[0x2c + 4 * i..0x30 + 4 * i].copy_from_slice(&w.to_le_bytes());
    }
    b
}

/// Punkte als Blöcke mit `gps `-Index in eine MP4 einbetten (wie Viofo/Novatek-Kameras): Player überspringen beides,
/// [`lesen`] und exiftool (`-ee`) finden sie. Je Punkt ein Block; die Leser zählen die Zeit ab dem ersten Punkt, er
/// sollte also am Dateianfang liegen.
///
/// Die Mediendaten bleiben unberührt (die Positionen in `moov` gelten weiter): Blöcke und ein neues `moov` mit Index
/// werden angehängt, erst danach wird das alte `moov` zu `free` – bricht es vorher ab, bleibt die Datei mit dem alten
/// `moov` abspielbar. Lag `moov` vorn (`faststart`), steht es danach hinten. Gibt die Zahl der Blöcke zurück.
pub fn einbetten(pfad: &std::path::Path, punkte: &[NovatekPunkt]) -> Result<usize, String> {
    use std::io::{Seek, SeekFrom, Write};
    if punkte.is_empty() {
        return Ok(0);
    }
    let fehler = |e: &dyn std::fmt::Display| format!("{}: {e}", pfad.display());
    let r = dc_io::Datei::oeffnen(pfad).map_err(|e| fehler(&e))?;
    let laenge = r.laenge().map_err(|e| fehler(&e))?;
    let oben = dc_mp4::boxen(&r, 0, laenge).map_err(|e| fehler(&e))?;
    let mut moovs = oben.iter().filter(|b| b.ist(b"moov"));
    let (Some(moov), None) = (moovs.next(), moovs.next()) else {
        return Err(fehler(&"kein bzw. mehr als ein moov"));
    };
    if moov.inhalt != moov.start + 8 || oben.last().is_none_or(|b| b.ende != laenge) {
        return Err(fehler(&"unerwarteter Aufbau (moov mit 64-Bit-Größe oder Rest am Dateiende)"));
    }
    if !oben.iter().any(|b| b.ist(b"mdat")) {
        return Err(fehler(&"keine Mediendaten"));
    }
    if kind(&r, moov, b"gps ").map_err(|e| fehler(&e))?.is_some() {
        return Err(fehler(&"hat schon einen GPS-Index"));
    }
    let inhalt = moov.lesen(&r).map_err(|e| fehler(&e))?;
    drop(r);
    let n = punkte.len();
    // der Index kennt nur 32-Bit-Positionen
    let erster = laenge;
    let neues_moov = erster + (n * BLOCK_GROESSE) as u64;
    let index_laenge = 16 + 8 * n;
    let moov_laenge = 8 + inhalt.len() + index_laenge;
    if neues_moov > u64::from(u32::MAX) || u32::try_from(moov_laenge).is_err() {
        return Err(fehler(&"Datei zu groß für den GPS-Index (über 4 GB)"));
    }
    let mut daten = Vec::with_capacity(n * BLOCK_GROESSE + moov_laenge);
    for p in punkte {
        daten.extend(block_schreiben(p));
    }
    // der Index gleich hinter `mvhd`: exiftool ordnet ihn sonst dem zuletzt gelesenen Handler zu (bei libav das
    // `mdir` in `udta`) und liest ihn dann nicht
    let mvhd = inhalt
        .get(..8)
        .filter(|k| &k[4..8] == b"mvhd")
        .map_or(0, |k| u32::from_be_bytes(k[..4].try_into().unwrap()) as usize)
        .min(inhalt.len());
    daten.extend((moov_laenge as u32).to_be_bytes());
    daten.extend(b"moov");
    daten.extend(&inhalt[..mvhd]);
    daten.extend((index_laenge as u32).to_be_bytes());
    daten.extend(b"gps ");
    daten.extend(0u32.to_be_bytes());
    daten.extend((n as u32).to_be_bytes());
    for i in 0..n {
        daten.extend(((erster as usize + i * BLOCK_GROESSE) as u32).to_be_bytes());
        daten.extend((BLOCK_GROESSE as u32).to_be_bytes());
    }
    daten.extend(&inhalt[mvhd..]);
    let mut f = std::fs::OpenOptions::new().write(true).open(pfad).map_err(|e| fehler(&e))?;
    f.seek(SeekFrom::Start(erster)).map_err(|e| fehler(&e))?;
    f.write_all(&daten).map_err(|e| fehler(&e))?;
    f.sync_data().map_err(|e| fehler(&e))?;
    // jetzt erst das alte moov aufgeben
    f.seek(SeekFrom::Start(moov.start + 4)).map_err(|e| fehler(&e))?;
    f.write_all(b"free").map_err(|e| fehler(&e))?;
    f.sync_data().map_err(|e| fehler(&e))?;
    Ok(n)
}

/// Lage der Blöcke laut `gps `-Index in `moov`; `None` ohne Index.
pub fn index_lesen(r: &impl ReadAt, film: &Film) -> Ergebnis<Option<Vec<(u64, u64)>>> {
    let Some(gps) = kind(r, &film.moov, b"gps ")? else { return Ok(None) };
    let d = gps.lesen(r)?;
    if d.len() < 8 {
        return Ok(Some(vec![]));
    }
    let n = u32::from_be_bytes(d[4..8].try_into().unwrap()) as usize;
    let n = n.min((d.len() - 8) / 8);
    Ok(Some(
        (0..n)
            .map(|i| {
                let e = &d[8 + i * 8..16 + i * 8];
                (
                    u64::from(u32::from_be_bytes(e[..4].try_into().unwrap())),
                    u64::from(u32::from_be_bytes(e[4..].try_into().unwrap())),
                )
            })
            .filter(|&(pos, groesse)| pos > 0 && groesse >= 12)
            .collect(),
    ))
}

/// Blöcke im Bereich `[von, bis)` suchen (Signatur `\0..\0freeGPS `). Liest den ganzen Bereich – teuer bei großen
/// Dateien, nur nötig ohne Index.
pub fn suchen(r: &impl ReadAt, von: u64, bis: u64) -> Ergebnis<Vec<(u64, u64)>> {
    const FENSTER: usize = 1 << 20;
    let mut aus = Vec::new();
    let mut pos = von;
    while pos < bis {
        let n = usize::try_from((bis - pos).min(FENSTER as u64 + 12)).unwrap_or(FENSTER);
        let d = r.lies(pos, n)?;
        if d.len() < 12 {
            break;
        }
        let mut i = 0;
        let mut weiter = pos + (d.len() as u64).saturating_sub(11).max(1);
        while let Some(k) = d[i..].windows(8).position(|w| w == b"freeGPS ") {
            let start = i + k;
            if start >= 4 && d[start - 4] == 0 && d[start - 1] == 0 {
                let block = pos + start as u64 - 4;
                let laenge = u64::from(u32::from_be_bytes(d[start - 4..start].try_into().unwrap())).max(12);
                aus.push((block, laenge));
                weiter = weiter.max(block + laenge);
            }
            i = start + 8;
        }
        if d.len() < n {
            break;
        }
        pos = weiter.max(pos + 1);
    }
    aus.dedup();
    Ok(aus)
}

/// Wie gelesen wird.
#[derive(Debug, Clone, Copy)]
pub struct Optionen {
    /// Ohne Index die Mediendaten durchsuchen (liest die ganze Datei).
    pub suchen: bool,
}

impl Default for Optionen {
    fn default() -> Self {
        Self { suchen: true }
    }
}

/// Alle GPS-Punkte einer Datei (ohne Fix entfallen).
pub fn lesen(r: &impl ReadAt, film: &Film, opt: Optionen) -> Ergebnis<Vec<NovatekPunkt>> {
    let bloecke = match index_lesen(r, film)? {
        Some(b) => b,
        None if opt.suchen => {
            let mut b = Vec::new();
            for m in film.oben.iter().filter(|b| b.ist(b"mdat")) {
                b.extend(suchen(r, m.inhalt, m.ende)?);
            }
            b
        }
        None => vec![],
    };
    let mut aus = Vec::new();
    for (pos, groesse) in bloecke {
        let d = r.lies(pos, usize::try_from(groesse.min(0x100)).unwrap_or(0x100))?;
        if let Some(p) = block_lesen(&d) {
            aus.push(p);
        }
    }
    Ok(aus)
}

/// Begleitdatei aus den Punkten (echte Uhrzeiten laut GPS).
pub fn begleitdatei(punkte: &[NovatekPunkt], source: Option<String>) -> Begleitdatei {
    let points = punkte
        .iter()
        .map(|p| {
            let mut weitere = serde_json::Map::new();
            if let Some(a) = p.beschleunigung {
                weitere.insert("beschleunigung".into(), json!(a));
            }
            Punkt {
                time: Some(p.zeit.iso()),
                lat: Some(crate::runden(p.lat, 7)),
                lon: Some(crate::runden(p.lon, 7)),
                speed: Some(crate::runden(p.kmh, 2)),
                speed_ref: Some("K".into()),
                track: Some(crate::runden(p.kurs, 1)),
                weitere,
            }
        })
        .collect();
    let mut b = Begleitdatei::neu(source, "novatek", points);
    b.speed_unit = Some("km/h (aus Knoten umgerechnet)".into());
    b
}
