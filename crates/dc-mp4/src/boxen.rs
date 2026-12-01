use crate::{Ergebnis, ungueltig};
use dc_io::ReadAt;

/// Kopf einer Box: Typ und Lage in der Datei.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoxKopf {
    pub typ: [u8; 4],
    /// Beginn der Box (Kopf).
    pub start: u64,
    /// Beginn des Inhalts (nach Kopf).
    pub inhalt: u64,
    /// Ende der Box (exklusiv).
    pub ende: u64,
}

impl BoxKopf {
    pub fn ist(&self, typ: &[u8; 4]) -> bool {
        &self.typ == typ
    }
    pub fn typ_text(&self) -> String {
        String::from_utf8_lossy(&self.typ).into_owned()
    }
    pub fn inhalt_laenge(&self) -> u64 {
        self.ende - self.inhalt
    }
    /// Inhalt der Box lesen (nur für kleine Boxen gedacht).
    pub fn lesen(&self, r: &impl ReadAt) -> Ergebnis<Vec<u8>> {
        let n = usize::try_from(self.inhalt_laenge()).map_err(|_| crate::Fehler::Ungueltig("Box zu groß".into()))?;
        if n > 256 << 20 {
            return ungueltig(format!("Box {} zu groß zum Lesen ({n} Bytes)", self.typ_text()));
        }
        let mut v = vec![0; n];
        r.read_exact_at(self.inhalt, &mut v)?;
        Ok(v)
    }
}

/// Alle Boxen im Bereich `[von, bis)` (eine Ebene).
pub fn boxen(r: &impl ReadAt, von: u64, bis: u64) -> Ergebnis<Vec<BoxKopf>> {
    let mut aus = Vec::new();
    let mut pos = von;
    while pos + 8 <= bis {
        let mut kopf = [0u8; 8];
        r.read_exact_at(pos, &mut kopf)?;
        let mut groesse = u64::from(u32::from_be_bytes(kopf[..4].try_into().unwrap()));
        let typ: [u8; 4] = kopf[4..].try_into().unwrap();
        let mut kopf_laenge = 8;
        if groesse == 1 {
            let mut g = [0u8; 8];
            r.read_exact_at(pos + 8, &mut g)?;
            groesse = u64::from_be_bytes(g);
            kopf_laenge = 16;
        } else if groesse == 0 {
            groesse = bis - pos;
        }
        if groesse < kopf_laenge {
            break; // Müll am Ende (manche Kameras füllen mit Nullen auf)
        }
        let ende = pos.saturating_add(groesse).min(bis);
        aus.push(BoxKopf { typ, start: pos, inhalt: pos + kopf_laenge, ende });
        pos = pos.saturating_add(groesse);
    }
    Ok(aus)
}

/// Erstes Kind mit diesem Typ.
pub fn kind(r: &impl ReadAt, eltern: &BoxKopf, typ: &[u8; 4]) -> Ergebnis<Option<BoxKopf>> {
    Ok(boxen(r, eltern.inhalt, eltern.ende)?.into_iter().find(|b| b.ist(typ)))
}

/// Box über einen Pfad ab Dateiebene, z. B. `[b"moov", b"udta"]`.
pub fn pfad(r: &impl ReadAt, typen: &[&[u8; 4]]) -> Ergebnis<Option<BoxKopf>> {
    let mut bereich = (0, r.laenge()?);
    let mut gefunden = None;
    for typ in typen {
        let Some(b) = boxen(r, bereich.0, bereich.1)?.into_iter().find(|b| b.ist(typ)) else { return Ok(None) };
        bereich = (b.inhalt, b.ende);
        gefunden = Some(b);
    }
    Ok(gefunden)
}
