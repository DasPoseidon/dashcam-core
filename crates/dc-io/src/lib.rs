//! Lesen über Byte-Bereiche.
//!
//! Dashcam-Videos sind groß (eine 4K-Minute ≈ 300 MB), Telemetrie steckt aber in wenigen, verstreuten Bytes
//! (MP4-Kopf, je Bild einige hundert Bytes SEI). [`ReadAt`] liest gezielt Bereiche – aus einer Datei, aus dem
//! Speicher und später aus Quellen wie dem Android-Speicherzugriff oder per HTTP-Range vom Kamera-WLAN.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// Quelle, aus der an beliebiger Stelle gelesen werden kann.
pub trait ReadAt {
    /// Gesamtlänge in Bytes.
    fn laenge(&self) -> io::Result<u64>;

    /// Liest ab `pos` höchstens `puffer.len()` Bytes; liefert die Anzahl (0 = Ende).
    fn read_at(&self, pos: u64, puffer: &mut [u8]) -> io::Result<usize>;

    /// Füllt `puffer` vollständig oder meldet `UnexpectedEof`.
    fn read_exact_at(&self, mut pos: u64, mut puffer: &mut [u8]) -> io::Result<()> {
        while !puffer.is_empty() {
            let n = self.read_at(pos, puffer)?;
            if n == 0 {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "Quelle endet vorzeitig"));
            }
            pos += n as u64;
            puffer = &mut puffer[n..];
        }
        Ok(())
    }

    /// Liest `n` Bytes ab `pos` in einen neuen Puffer – höchstens bis zum Ende der Quelle.
    fn lies(&self, pos: u64, n: usize) -> io::Result<Vec<u8>> {
        let ende = self.laenge()?;
        let n = n.min(ende.saturating_sub(pos) as usize);
        let mut v = vec![0; n];
        self.read_exact_at(pos, &mut v)?;
        Ok(v)
    }
}

impl ReadAt for [u8] {
    fn laenge(&self) -> io::Result<u64> {
        Ok(self.len() as u64)
    }

    fn read_at(&self, pos: u64, puffer: &mut [u8]) -> io::Result<usize> {
        let Ok(start) = usize::try_from(pos) else { return Ok(0) };
        let Some(rest) = self.get(start..) else { return Ok(0) };
        let n = rest.len().min(puffer.len());
        puffer[..n].copy_from_slice(&rest[..n]);
        Ok(n)
    }
}

impl ReadAt for Vec<u8> {
    fn laenge(&self) -> io::Result<u64> {
        self.as_slice().laenge()
    }
    fn read_at(&self, pos: u64, puffer: &mut [u8]) -> io::Result<usize> {
        self.as_slice().read_at(pos, puffer)
    }
}

impl<T: ReadAt + ?Sized> ReadAt for &T {
    fn laenge(&self) -> io::Result<u64> {
        (**self).laenge()
    }
    fn read_at(&self, pos: u64, puffer: &mut [u8]) -> io::Result<usize> {
        (**self).read_at(pos, puffer)
    }
}

/// Datei als [`ReadAt`] (plattformunabhängig über Suchen + Lesen).
#[derive(Debug)]
pub struct Datei {
    datei: Mutex<File>,
    laenge: u64,
}

impl Datei {
    pub fn oeffnen(pfad: impl AsRef<Path>) -> io::Result<Self> {
        let datei = File::open(pfad)?;
        let laenge = datei.metadata()?.len();
        Ok(Self { datei: Mutex::new(datei), laenge })
    }
}

impl ReadAt for Datei {
    fn laenge(&self) -> io::Result<u64> {
        Ok(self.laenge)
    }

    fn read_at(&self, pos: u64, puffer: &mut [u8]) -> io::Result<usize> {
        let mut f = self.datei.lock().map_err(|_| io::Error::other("Datei-Sperre vergiftet"))?;
        f.seek(SeekFrom::Start(pos))?;
        f.read(puffer)
    }
}

/// Zählt, wie viele Bytes und Lesezugriffe eine Quelle hatte – um den Lese-Aufwand zu prüfen (Kartenleser,
/// Kamera-WLAN).
#[derive(Debug)]
pub struct Zaehler<R> {
    innen: R,
    bytes: AtomicU64,
    zugriffe: AtomicU64,
}

impl<R> Zaehler<R> {
    pub fn neu(innen: R) -> Self {
        Self { innen, bytes: AtomicU64::new(0), zugriffe: AtomicU64::new(0) }
    }
    pub fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::Relaxed)
    }
    pub fn zugriffe(&self) -> u64 {
        self.zugriffe.load(Ordering::Relaxed)
    }
}

impl<R: ReadAt> ReadAt for Zaehler<R> {
    fn laenge(&self) -> io::Result<u64> {
        self.innen.laenge()
    }
    fn read_at(&self, pos: u64, puffer: &mut [u8]) -> io::Result<usize> {
        let n = self.innen.read_at(pos, puffer)?;
        self.bytes.fetch_add(n as u64, Ordering::Relaxed);
        self.zugriffe.fetch_add(1, Ordering::Relaxed);
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speicher_und_zaehler() {
        let d: Vec<u8> = (0u8..100).collect();
        let z = Zaehler::neu(d);
        assert_eq!(z.lies(98, 10).unwrap(), [98, 99]);
        assert_eq!(z.lies(200, 4).unwrap(), Vec::<u8>::new());
        let mut p = [0; 3];
        z.read_exact_at(10, &mut p).unwrap();
        assert_eq!(p, [10, 11, 12]);
        assert!(z.read_exact_at(99, &mut p).is_err());
        assert_eq!(z.bytes(), 2 + 3 + 1);
    }
}
