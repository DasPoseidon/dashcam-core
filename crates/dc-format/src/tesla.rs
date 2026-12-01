//! Tesla-Dashcam: Telemetrie je Videobild.
//!
//! Seit Firmware 2025.44.25 (ab HW3) schreibt Tesla vor jedes Bild eine SEI-NAL-Einheit „user data unregistered“
//! (Nutzlast-Typ 5) mit einer Protobuf-Nachricht: Tempo, GPS-Position, Fahrtrichtung, Gang, Lenkwinkel, Blinker,
//! Bremse, Gaspedal, Autopilot-Zustand, Beschleunigung in drei Achsen. Aufbau laut
//! [teslamotors/dashcam](https://github.com/teslamotors/dashcam) (`dashcam.proto`): Nutzdaten `0x42 … 0x42 0x69`,
//! dann Protobuf, dann das RBSP-Endbyte.
//!
//! Gelesen wird je Bild nur der Anfang der Probe (die SEI steht vor den Bilddaten), auf Wunsch nur jedes n-te Bild –
//! so bleibt das Auslesen auch über langsame Kartenleser oder WLAN klein.
//!
//! **proto3:** Felder mit Standardwert werden nicht übertragen. Ein stehendes Auto hat also *kein* Tempo-Feld – das
//! heißt 0 km/h, nicht „unbekannt“. Ebenso Gang P (= 0), Blinker aus, Kurs genau 0°.

use dc_begleit::{Begleitdatei, Punkt, clipzeit};
use dc_io::ReadAt;
use dc_mp4::{Ergebnis, Film, SpurArt};
use serde::Serialize;

/// Gang laut Fahrzeug.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
pub enum Gang {
    #[default]
    Parken,
    Fahren,
    Rueckwaerts,
    Neutral,
    Unbekannt(u64),
}

impl Gang {
    fn aus(n: u64) -> Self {
        match n {
            0 => Gang::Parken,
            1 => Gang::Fahren,
            2 => Gang::Rueckwaerts,
            3 => Gang::Neutral,
            x => Gang::Unbekannt(x),
        }
    }
    /// Kurzzeichen wie im Fahrzeug: P, D, R, N.
    pub fn zeichen(self) -> &'static str {
        match self {
            Gang::Parken => "P",
            Gang::Fahren => "D",
            Gang::Rueckwaerts => "R",
            Gang::Neutral => "N",
            Gang::Unbekannt(_) => "?",
        }
    }
}

/// Zustand der Fahrassistenz.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
pub enum Autopilot {
    #[default]
    Aus,
    /// „Full Self-Driving (Supervised)“.
    SelbstFahrend,
    Autosteer,
    /// Abstandstempomat.
    Tacc,
    Unbekannt(u64),
}

impl Autopilot {
    fn aus(n: u64) -> Self {
        match n {
            0 => Autopilot::Aus,
            1 => Autopilot::SelbstFahrend,
            2 => Autopilot::Autosteer,
            3 => Autopilot::Tacc,
            x => Autopilot::Unbekannt(x),
        }
    }
}

/// Telemetrie eines Bildes (proto3-Standardwerte für fehlende Felder).
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
pub struct SeiDaten {
    pub version: u32,
    pub gang: Gang,
    pub bildnr: u64,
    pub tempo_mps: f32,
    /// Gaspedal 0…1.
    pub gaspedal: f32,
    /// Lenkradwinkel in Grad.
    pub lenkwinkel: f32,
    pub blinker_links: bool,
    pub blinker_rechts: bool,
    pub bremse: bool,
    pub autopilot: Autopilot,
    pub lat: f64,
    pub lon: f64,
    /// Fahrtrichtung in Grad.
    pub kurs: f64,
    /// Beschleunigung in m/s² (x, y, z).
    pub beschleunigung: [f64; 3],
}

impl SeiDaten {
    /// Hat das Bild eine GPS-Position? Ohne Fix stehen Breite und Länge auf 0.
    pub fn hat_position(&self) -> bool {
        !(self.lat.abs() < 1e-6 && self.lon.abs() < 1e-6)
    }
    pub fn tempo_kmh(&self) -> f64 {
        f64::from(self.tempo_mps) * 3.6
    }
}

fn varint(b: &[u8], i: &mut usize) -> Option<u64> {
    let (mut v, mut s) = (0u64, 0u32);
    loop {
        let x = *b.get(*i)?;
        *i += 1;
        v |= u64::from(x & 0x7F) << s;
        if x & 0x80 == 0 {
            return Some(v);
        }
        s += 7;
        if s > 63 {
            return None;
        }
    }
}

/// Protobuf-Nachricht `SeiMetadata` → [`SeiDaten`]. Unbekannte Felder werden übersprungen.
pub fn proto_lesen(b: &[u8]) -> Option<SeiDaten> {
    let mut d = SeiDaten::default();
    let mut i = 0;
    let mut felder = 0;
    while i < b.len() {
        let schluessel = varint(b, &mut i)?;
        let (nr, typ) = (schluessel >> 3, schluessel & 7);
        let mut ganz = 0u64;
        let mut f32_wert = 0f32;
        let mut f64_wert = 0f64;
        match typ {
            0 => ganz = varint(b, &mut i)?,
            1 => {
                f64_wert = f64::from_le_bytes(b.get(i..i + 8)?.try_into().ok()?);
                i += 8;
            }
            5 => {
                f32_wert = f32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?);
                i += 4;
            }
            2 => {
                let n = usize::try_from(varint(b, &mut i)?).ok()?;
                i = i.checked_add(n).filter(|&e| e <= b.len())?;
            }
            _ => return None,
        }
        felder += 1;
        match nr {
            1 => d.version = ganz as u32,
            2 => d.gang = Gang::aus(ganz),
            3 => d.bildnr = ganz,
            4 => d.tempo_mps = f32_wert,
            5 => d.gaspedal = f32_wert,
            6 => d.lenkwinkel = f32_wert,
            7 => d.blinker_links = ganz != 0,
            8 => d.blinker_rechts = ganz != 0,
            9 => d.bremse = ganz != 0,
            10 => d.autopilot = Autopilot::aus(ganz),
            11 => d.lat = f64_wert,
            12 => d.lon = f64_wert,
            13 => d.kurs = f64_wert,
            14 => d.beschleunigung[0] = f64_wert,
            15 => d.beschleunigung[1] = f64_wert,
            16 => d.beschleunigung[2] = f64_wert,
            _ => felder -= 1,
        }
    }
    (felder > 0).then_some(d)
}

/// Emulationsschutz-Bytes (`00 00 03`) entfernen.
fn ohne_emulation(b: &[u8]) -> Vec<u8> {
    let mut aus = Vec::with_capacity(b.len());
    let mut nullen = 0;
    for &x in b {
        if nullen >= 2 && x == 3 {
            nullen = 0;
            continue;
        }
        aus.push(x);
        nullen = if x == 0 { nullen + 1 } else { 0 };
    }
    aus
}

/// Eine SEI-NAL-Einheit (mit NAL-Kopf, H.264 oder H.265) im Tesla-Format → Telemetrie.
pub fn sei_lesen(nal: &[u8]) -> Option<SeiDaten> {
    let kopf = *nal.first()?;
    let start = if kopf & 0x1F == 6 {
        1 // H.264: SEI
    } else if (kopf >> 1) & 0x3F == 39 {
        2 // H.265: Prefix-SEI, zwei Byte Kopf
    } else {
        return None;
    };
    let mut i = start;
    if *nal.get(i)? != 5 {
        return None; // nur „user data unregistered“
    }
    i += 1;
    while *nal.get(i)? == 0xFF {
        i += 1; // Nutzlast-Größe in 255er-Schritten
    }
    i += 1;
    let anfang = i;
    while nal.get(i) == Some(&0x42) {
        i += 1;
    }
    if i == anfang || nal.get(i) != Some(&0x69) || i + 2 > nal.len() {
        return None;
    }
    proto_lesen(&ohne_emulation(&nal[i + 1..nal.len() - 1]))
}

/// Sucht in einer Probe (längenpräfixierte NAL-Einheiten) die Tesla-SEI.
fn sei_in_probe(probe: &[u8], praefix: usize) -> Option<SeiDaten> {
    let mut i = 0;
    while i + praefix <= probe.len() {
        let laenge = probe[i..i + praefix].iter().fold(0usize, |a, &b| a << 8 | usize::from(b));
        i += praefix;
        if laenge == 0 || i >= probe.len() {
            return None;
        }
        let ende = i.checked_add(laenge)?;
        if ende <= probe.len()
            && let Some(d) = sei_lesen(&probe[i..ende])
        {
            return Some(d);
        }
        i = ende;
    }
    None
}

/// Telemetrie eines Bildes.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Bild {
    /// Index des Bildes in der Videospur.
    pub index: usize,
    /// Zeit ab Clipanfang in s (Dekodierzeit).
    pub zeit_s: f64,
    pub daten: SeiDaten,
}

/// Wie gelesen wird.
#[derive(Debug, Clone, Copy)]
pub struct Optionen {
    /// Nur jedes n-te Bild lesen (1 = alle). Die Begleitdatei behält ohnehin höchstens 5 Punkte je Sekunde.
    pub schritt: usize,
    pub max_bilder: Option<usize>,
    /// So viele Bytes je Bild zuerst lesen – die SEI steht vorn; sonst wird das ganze Bild durchsucht.
    pub kopf_bytes: usize,
}

impl Default for Optionen {
    fn default() -> Self {
        Self { schritt: 1, max_bilder: None, kopf_bytes: 4096 }
    }
}

/// Liest die Telemetrie aus der ersten Videospur. Leer, wenn die Datei keine Tesla-SEI enthält (andere Kamera,
/// ältere Firmware, geparkt). Bricht früh ab, wenn die ersten 30 gelesenen Bilder keine Tesla-SEI haben.
pub fn telemetrie(r: &impl ReadAt, film: &Film, opt: Optionen) -> Ergebnis<Vec<Bild>> {
    let Some(spur) = film.spuren.iter().find(|s| s.art == SpurArt::Video) else { return Ok(vec![]) };
    let praefix = usize::from(spur.nal_laenge.unwrap_or(4));
    let mut aus = Vec::new();
    let schritt = opt.schritt.max(1);
    for (gelesen, index) in (0..spur.proben.len()).step_by(schritt).enumerate() {
        if opt.max_bilder.is_some_and(|m| gelesen >= m) {
            break;
        }
        if gelesen >= 30 && aus.is_empty() {
            return Ok(vec![]);
        }
        let p = &spur.proben[index];
        let groesse = p.groesse as usize;
        let mut d = sei_in_probe(&r.lies(p.pos, groesse.min(opt.kopf_bytes))?, praefix);
        if d.is_none() && groesse > opt.kopf_bytes {
            d = sei_in_probe(&r.lies(p.pos, groesse)?, praefix);
        }
        if let Some(daten) = d {
            aus.push(Bild { index, zeit_s: p.dts as f64 / f64::from(spur.zeitbasis), daten });
        }
    }
    Ok(aus)
}

/// Höchstens 5 Punkte je Sekunde in die Begleitdatei (Tesla liefert ~36 Bilder/s).
pub const PUNKT_ABSTAND_S: f64 = 0.2;

/// Telemetrie → Punkte der Begleitdatei (Tempo in km/h, Zeiten ab Clipanfang). Bilder ohne GPS-Fix entfallen.
pub fn punkte(bilder: &[Bild]) -> Vec<Punkt> {
    let mut aus = Vec::new();
    let mut letzte: Option<f64> = None;
    for b in bilder {
        if !b.daten.hat_position() || letzte.is_some_and(|l| b.zeit_s - l < PUNKT_ABSTAND_S) {
            continue;
        }
        letzte = Some(b.zeit_s);
        let ms = (b.zeit_s * 1000.0).round().max(0.0) as u64;
        aus.push(Punkt {
            time: Some(clipzeit(ms)),
            lat: Some(crate::runden(b.daten.lat, 7)),
            lon: Some(crate::runden(b.daten.lon, 7)),
            speed: Some(crate::runden(b.daten.tempo_kmh(), 2)),
            speed_ref: Some("K".into()),
            track: Some(crate::runden(b.daten.kurs, 1)),
            weitere: Default::default(),
        });
    }
    aus
}

/// Begleitdatei aus der Telemetrie (Zeiten ab Anfang dieser Datei).
pub fn begleitdatei(bilder: &[Bild], source: Option<String>) -> Begleitdatei {
    let mut b = Begleitdatei::neu(source, "tesla-sei", punkte(bilder));
    b.zeitbezug = Some("clip".into());
    b.speed_unit = Some("km/h (Fahrzeugtempo laut Tesla)".into());
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emulation_und_groesse() {
        assert_eq!(ohne_emulation(&[0, 0, 3, 1, 0, 0, 3, 0]), [0, 0, 1, 0, 0, 0]);
        // Nutzlast ≥ 255 Bytes: Größe in mehreren Bytes
        let mut nal = vec![0x06, 0x05, 0xFF, 0x02];
        nal.extend([0x42; 3]);
        nal.push(0x69);
        nal.extend([0x08, 0x01]); // version = 1
        nal.push(0x80);
        assert_eq!(sei_lesen(&nal).unwrap().version, 1);
        assert!(sei_lesen(&[0x06, 0x04, 0x01]).is_none());
    }
}
