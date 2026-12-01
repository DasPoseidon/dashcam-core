//! MP4/MOV (ISO-BMFF) lesen, so weit Dashcam-Telemetrie es braucht: Boxen, Spuren, Probentabellen.
//!
//! Gelesen wird über [`ReadAt`] nur der Kopf (`moov`) – die Bilddaten in `mdat` bleiben unberührt, bis ein Leser
//! gezielt einzelne Proben anfordert.

mod boxen;
mod spur;

pub use boxen::{BoxKopf, boxen, kind, pfad};
pub use dc_io::ReadAt;
pub use spur::{Film, Probe, Spur, SpurArt, lesen};

use std::fmt;
use std::io;

/// Fehler beim Lesen einer MP4-Datei.
#[derive(Debug)]
pub enum Fehler {
    Io(io::Error),
    /// Struktur ungültig oder nicht unterstützt.
    Ungueltig(String),
}

impl fmt::Display for Fehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Fehler::Io(e) => write!(f, "Lesefehler: {e}"),
            Fehler::Ungueltig(s) => write!(f, "ungültige MP4-Datei: {s}"),
        }
    }
}

impl std::error::Error for Fehler {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Fehler::Io(e) => Some(e),
            Fehler::Ungueltig(_) => None,
        }
    }
}

impl From<io::Error> for Fehler {
    fn from(e: io::Error) -> Self {
        Fehler::Io(e)
    }
}

pub type Ergebnis<T> = Result<T, Fehler>;

pub(crate) fn ungueltig<T>(s: impl Into<String>) -> Ergebnis<T> {
    Err(Fehler::Ungueltig(s.into()))
}

/// Big-Endian-Zahlen aus einem Puffer, mit Bereichsprüfung.
pub(crate) struct Leser<'a> {
    pub d: &'a [u8],
    pub i: usize,
}

impl<'a> Leser<'a> {
    pub fn neu(d: &'a [u8]) -> Self {
        Self { d, i: 0 }
    }
    pub fn bytes(&mut self, n: usize) -> Ergebnis<&'a [u8]> {
        let ende = self.i.checked_add(n).filter(|&e| e <= self.d.len());
        let Some(ende) = ende else { return ungueltig("Box abgeschnitten") };
        let s = &self.d[self.i..ende];
        self.i = ende;
        Ok(s)
    }
    pub fn u8(&mut self) -> Ergebnis<u8> {
        Ok(self.bytes(1)?[0])
    }
    pub fn u16(&mut self) -> Ergebnis<u16> {
        Ok(u16::from_be_bytes(self.bytes(2)?.try_into().unwrap()))
    }
    pub fn u32(&mut self) -> Ergebnis<u32> {
        Ok(u32::from_be_bytes(self.bytes(4)?.try_into().unwrap()))
    }
    pub fn u64(&mut self) -> Ergebnis<u64> {
        Ok(u64::from_be_bytes(self.bytes(8)?.try_into().unwrap()))
    }
    pub fn ueberspringen(&mut self, n: usize) -> Ergebnis<()> {
        self.bytes(n).map(|_| ())
    }
}
