use crate::boxen::{BoxKopf, boxen, kind};
use crate::{Ergebnis, Leser, ungueltig};
use dc_io::ReadAt;

/// Art einer Spur (aus dem `hdlr`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpurArt {
    Video,
    Audio,
    /// Zeitgesteuerte Metadaten/Text (z. B. GPS-Spuren mancher Kameras, GoPro GPMF).
    Daten,
    Sonstige([u8; 4]),
}

/// Eine Probe (bei Video: ein Bild) und ihre Lage in der Datei.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Probe {
    pub pos: u64,
    pub groesse: u32,
    /// Dekodierzeit in Einheiten der Zeitbasis.
    pub dts: u64,
    pub dauer: u32,
    /// Versatz der Anzeigezeit (`ctts`).
    pub cto: i32,
}

/// Eine Spur mit ihren Probentabellen.
#[derive(Debug, Clone)]
pub struct Spur {
    pub id: u32,
    pub art: SpurArt,
    pub handler: [u8; 4],
    /// Erster Probeneintrag aus `stsd`, z. B. `avc1`, `hvc1`, `mp4a`.
    pub codec: [u8; 4],
    pub zeitbasis: u32,
    /// Dauer laut `mdhd` in Einheiten der Zeitbasis.
    pub dauer: u64,
    pub breite: u16,
    pub hoehe: u16,
    /// Länge des Längenpräfixes vor NAL-Einheiten (H.264/H.265), meist 4.
    pub nal_laenge: Option<u8>,
    pub proben: Vec<Probe>,
    /// Schlüsselbilder (Indizes ab 0); `None` = jede Probe ist eins.
    pub schluessel: Option<Vec<u32>>,
    pub trak: BoxKopf,
}

impl Spur {
    /// Anzeigezeit einer Probe in s.
    pub fn zeit_s(&self, i: usize) -> f64 {
        let p = &self.proben[i];
        (p.dts as f64 + f64::from(p.cto)) / f64::from(self.zeitbasis.max(1))
    }
    pub fn dauer_s(&self) -> f64 {
        self.dauer as f64 / f64::from(self.zeitbasis.max(1))
    }
    pub fn ist_schluesselbild(&self, i: usize) -> bool {
        match &self.schluessel {
            None => true,
            Some(s) => u32::try_from(i).is_ok_and(|i| s.binary_search(&i).is_ok()),
        }
    }
    pub fn codec_text(&self) -> String {
        String::from_utf8_lossy(&self.codec).into_owned()
    }
}

/// Kopf eines Films.
#[derive(Debug, Clone)]
pub struct Film {
    pub zeitbasis: u32,
    pub dauer: u64,
    /// Erstellzeit laut `mvhd` in Sekunden seit 1904-01-01 (0 = nicht gesetzt).
    pub erstellt_1904: u64,
    pub spuren: Vec<Spur>,
    pub moov: BoxKopf,
    /// Boxen der obersten Ebene.
    pub oben: Vec<BoxKopf>,
}

impl Film {
    pub fn video(&self) -> Option<&Spur> {
        self.spuren.iter().find(|s| s.art == SpurArt::Video)
    }
    pub fn dauer_s(&self) -> f64 {
        self.dauer as f64 / f64::from(self.zeitbasis.max(1))
    }
}

/// MP4-Kopf lesen: Film und alle Spuren samt Probentabellen.
pub fn lesen(r: &impl ReadAt) -> Ergebnis<Film> {
    let oben = boxen(r, 0, r.laenge()?)?;
    let Some(moov) = oben.iter().copied().find(|b| b.ist(b"moov")) else { return ungueltig("keine moov-Box") };
    let mut film = Film { zeitbasis: 1, dauer: 0, erstellt_1904: 0, spuren: vec![], moov, oben };
    for b in boxen(r, moov.inhalt, moov.ende)? {
        if b.ist(b"mvhd") {
            let d = b.lesen(r)?;
            let mut l = Leser::neu(&d);
            let version = l.u8()?;
            l.ueberspringen(3)?;
            if version == 1 {
                film.erstellt_1904 = l.u64()?;
                l.ueberspringen(8)?;
                film.zeitbasis = l.u32()?;
                film.dauer = l.u64()?;
            } else {
                film.erstellt_1904 = u64::from(l.u32()?);
                l.ueberspringen(4)?;
                film.zeitbasis = l.u32()?;
                film.dauer = u64::from(l.u32()?);
            }
        } else if b.ist(b"trak")
            && let Some(s) = spur_lesen(r, b)?
        {
            film.spuren.push(s);
        }
    }
    Ok(film)
}

fn spur_lesen(r: &impl ReadAt, trak: BoxKopf) -> Ergebnis<Option<Spur>> {
    let Some(mdia) = kind(r, &trak, b"mdia")? else { return Ok(None) };
    let mut id = 0;
    if let Some(tkhd) = kind(r, &trak, b"tkhd")? {
        let d = tkhd.lesen(r)?;
        let mut l = Leser::neu(&d);
        let version = l.u8()?;
        l.ueberspringen(3 + if version == 1 { 16 } else { 8 })?;
        id = l.u32()?;
    }
    let mut handler = [0u8; 4];
    if let Some(hdlr) = kind(r, &mdia, b"hdlr")? {
        let d = hdlr.lesen(r)?;
        handler.copy_from_slice(Leser { d: &d, i: 8 }.bytes(4)?);
    }
    let art = match &handler {
        b"vide" => SpurArt::Video,
        b"soun" => SpurArt::Audio,
        b"meta" | b"text" | b"sbtl" | b"subt" | b"tmcd" | b"gpmd" => SpurArt::Daten,
        h => SpurArt::Sonstige(*h),
    };
    let (mut zeitbasis, mut dauer) = (1, 0);
    if let Some(mdhd) = kind(r, &mdia, b"mdhd")? {
        let d = mdhd.lesen(r)?;
        let mut l = Leser::neu(&d);
        let version = l.u8()?;
        l.ueberspringen(3 + if version == 1 { 16 } else { 8 })?;
        zeitbasis = l.u32()?;
        dauer = if version == 1 { l.u64()? } else { u64::from(l.u32()?) };
    }
    let mut spur = Spur {
        id,
        art,
        handler,
        codec: [0; 4],
        zeitbasis: zeitbasis.max(1),
        dauer,
        breite: 0,
        hoehe: 0,
        nal_laenge: None,
        proben: vec![],
        schluessel: None,
        trak,
    };
    let Some(minf) = kind(r, &mdia, b"minf")? else { return Ok(Some(spur)) };
    let Some(stbl) = kind(r, &minf, b"stbl")? else { return Ok(Some(spur)) };
    let tabellen = boxen(r, stbl.inhalt, stbl.ende)?;
    let lies = |typ: &[u8; 4]| -> Ergebnis<Option<Vec<u8>>> {
        tabellen.iter().find(|b| b.ist(typ)).map(|b| b.lesen(r)).transpose()
    };
    if let Some(stsd) = tabellen.iter().find(|b| b.ist(b"stsd")) {
        beschreibung_lesen(r, stsd, &mut spur)?;
    }

    // Dauer je Probe (stts)
    let mut dauern: Vec<u32> = Vec::new();
    if let Some(d) = lies(b"stts")? {
        let mut l = Leser { d: &d, i: 4 };
        for _ in 0..l.u32()? {
            let (n, dauer) = (l.u32()?, l.u32()?);
            dauern.extend(std::iter::repeat_n(dauer, n as usize));
        }
    }
    // Versatz der Anzeigezeit (ctts)
    let mut versaetze: Vec<i32> = Vec::new();
    if let Some(d) = lies(b"ctts")? {
        let mut l = Leser::neu(&d);
        let version = l.u8()?;
        l.ueberspringen(3)?;
        for _ in 0..l.u32()? {
            let (n, v) = (l.u32()?, l.u32()?);
            let v = if version == 1 { v as i32 } else { i32::try_from(v).unwrap_or(i32::MAX) };
            versaetze.extend(std::iter::repeat_n(v, n as usize));
        }
    }
    // Größen (stsz)
    let groessen: Vec<u32> = match lies(b"stsz")? {
        Some(d) => {
            let mut l = Leser { d: &d, i: 4 };
            let (einheitlich, anzahl) = (l.u32()?, l.u32()?);
            if einheitlich != 0 {
                vec![einheitlich; anzahl as usize]
            } else {
                (0..anzahl).map(|_| l.u32()).collect::<Ergebnis<_>>()?
            }
        }
        None if tabellen.iter().any(|b| b.ist(b"stz2")) => return ungueltig("stz2 wird nicht unterstützt"),
        None => vec![],
    };
    // Chunks (stco/co64) und Proben je Chunk (stsc)
    let chunks: Vec<u64> = if let Some(d) = lies(b"co64")? {
        let mut l = Leser { d: &d, i: 4 };
        (0..l.u32()?).map(|_| l.u64()).collect::<Ergebnis<_>>()?
    } else if let Some(d) = lies(b"stco")? {
        let mut l = Leser { d: &d, i: 4 };
        (0..l.u32()?).map(|_| l.u32().map(u64::from)).collect::<Ergebnis<_>>()?
    } else {
        vec![]
    };
    let mut regeln: Vec<(u32, u32)> = Vec::new();
    if let Some(d) = lies(b"stsc")? {
        let mut l = Leser { d: &d, i: 4 };
        for _ in 0..l.u32()? {
            let (erster, je) = (l.u32()?, l.u32()?);
            l.ueberspringen(4)?;
            regeln.push((erster, je));
        }
    }
    let mut proben = Vec::with_capacity(groessen.len());
    let mut dts = 0u64;
    'chunks: for (ci, &start) in chunks.iter().enumerate() {
        let nr = ci as u32 + 1;
        let je = regeln.iter().rev().find(|(erster, _)| *erster <= nr).map_or(1, |r| r.1);
        let mut pos = start;
        for _ in 0..je {
            let p = proben.len();
            let Some(&groesse) = groessen.get(p) else { break 'chunks };
            let dauer = dauern.get(p).or(dauern.last()).copied().unwrap_or(0);
            proben.push(Probe { pos, groesse, dts, dauer, cto: versaetze.get(p).copied().unwrap_or(0) });
            pos += u64::from(groesse);
            dts += u64::from(dauer);
        }
    }
    spur.proben = proben;
    if let Some(d) = lies(b"stss")? {
        let mut l = Leser { d: &d, i: 4 };
        let mut s: Vec<u32> = (0..l.u32()?).map(|_| l.u32().map(|n| n.saturating_sub(1))).collect::<Ergebnis<_>>()?;
        s.sort_unstable();
        spur.schluessel = Some(s);
    }
    Ok(Some(spur))
}

/// Erster Eintrag aus `stsd`: Codec, Bildgröße, NAL-Längenpräfix (aus `avcC`/`hvcC`).
fn beschreibung_lesen(r: &impl ReadAt, stsd: &BoxKopf, spur: &mut Spur) -> Ergebnis<()> {
    let Some(eintrag) = boxen(r, stsd.inhalt + 8, stsd.ende)?.into_iter().next() else { return Ok(()) };
    spur.codec = eintrag.typ;
    if spur.art != SpurArt::Video || eintrag.inhalt_laenge() < 78 {
        return Ok(());
    }
    let d = r.lies(eintrag.inhalt, 78)?;
    let mut l = Leser { d: &d, i: 24 };
    spur.breite = l.u16()?;
    spur.hoehe = l.u16()?;
    for kind in boxen(r, eintrag.inhalt + 78, eintrag.ende)? {
        if kind.ist(b"avcC") || kind.ist(b"hvcC") {
            let d = r.lies(kind.inhalt, 23)?;
            let i = if kind.ist(b"avcC") { 4 } else { 21 };
            if let Some(b) = d.get(i) {
                spur.nal_laenge = Some((b & 0b11) + 1);
            }
        }
    }
    Ok(())
}
