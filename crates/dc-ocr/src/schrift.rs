//! Pixelschrift-Erkennung: Dashcams blenden Datum, Tempo und Koordinaten fast immer in einer festen Bitmap-Schrift
//! ein – oft weiß mit schwarzem Rand. Allgemeine OCR-Maschinen lesen das schlecht; hier werden die Zeichen als
//! zusammenhängende Flächen gefunden und mit gelernten Mustern verglichen. Gelernt wird aus einer Zeile, deren
//! richtigen Text der Nutzer einmal eingibt (oder die eine andere Quelle liefert); die Schrift lässt sich je
//! Kamera speichern.

use crate::bild::{Aufbereitung, vorbereiten};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Raster, auf das jedes Zeichen gebracht wird (Breite × Höhe).
const RB: usize = 8;
const RH: usize = 12;
/// Höchstens so viele Muster je Zeichen.
const MUSTER_JE_ZEICHEN: usize = 6;

/// Kasten im Bild (x0..x1, y0..y1, Ende ausschließlich).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kasten {
    pub x0: usize,
    pub y0: usize,
    pub x1: usize,
    pub y1: usize,
}

impl Kasten {
    fn breite(&self) -> usize {
        self.x1 - self.x0
    }
    fn hoehe(&self) -> usize {
        self.y1 - self.y0
    }
    fn vereinen(&self, o: &Kasten) -> Kasten {
        Kasten { x0: self.x0.min(o.x0), y0: self.y0.min(o.y0), x1: self.x1.max(o.x1), y1: self.y1.max(o.y1) }
    }
}

/// Merkmale eines Zeichens: Rasterwerte (Anteil Schrift je Zelle) und Lage in der Zeile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Glyph {
    pub raster: Vec<f32>,
    /// Breite / Zeilenhöhe.
    pub breite: f32,
    /// Ober- und Unterkante relativ zur Zeile (0 = oben, 1 = unten).
    pub oben: f32,
    pub unten: f32,
}

/// Eine erkannte Textzeile.
#[derive(Debug, Clone, PartialEq)]
pub struct Zeile {
    pub kasten: Kasten,
    pub glyphen: Vec<Glyph>,
    /// Vor dem Zeichen i steht ein Leerzeichen.
    pub leer_vor: Vec<bool>,
}

/// Schwarzweiß-Maske: `true` = Schrift.
struct Maske {
    b: usize,
    h: usize,
    px: Vec<bool>,
}

impl Maske {
    fn aus_rgba(rgba: &[u8], b: usize, h: usize, art: Aufbereitung) -> Self {
        let mut kopie = rgba.to_vec();
        vorbereiten(&mut kopie, art); // dunkle Schrift auf hellem Grund
        let px = kopie.as_chunks::<4>().0.iter().map(|p| p[0] < 128).collect();
        Self { b, h, px }
    }

    fn an(&self, x: usize, y: usize) -> bool {
        self.px[y * self.b + x]
    }

    /// Zusammenhängende Flächen (8er-Nachbarschaft): Kasten und Pixelzahl; dazu je Pixel die Nummer seiner Fläche
    /// (+1, 0 = keine).
    fn flaechen(&self) -> (Vec<(Kasten, usize)>, Vec<u32>) {
        let mut gesehen = vec![false; self.px.len()];
        let mut marke = vec![0u32; self.px.len()];
        let mut aus = Vec::new();
        let mut stapel = Vec::new();
        for start in 0..self.px.len() {
            if !self.px[start] || gesehen[start] {
                continue;
            }
            gesehen[start] = true;
            stapel.push(start);
            let (sx, sy) = (start % self.b, start / self.b);
            let mut k = Kasten { x0: sx, y0: sy, x1: sx + 1, y1: sy + 1 };
            let mut n = 0;
            while let Some(i) = stapel.pop() {
                n += 1;
                marke[i] = aus.len() as u32 + 1;
                let (x, y) = (i % self.b, i / self.b);
                k = k.vereinen(&Kasten { x0: x, y0: y, x1: x + 1, y1: y + 1 });
                for dy in -1i64..=1 {
                    for dx in -1i64..=1 {
                        let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                        if nx < 0 || ny < 0 || nx >= self.b as i64 || ny >= self.h as i64 {
                            continue;
                        }
                        let j = ny as usize * self.b + nx as usize;
                        if self.px[j] && !gesehen[j] {
                            gesehen[j] = true;
                            stapel.push(j);
                        }
                    }
                }
            }
            aus.push((k, n));
        }
        (aus, marke)
    }

    /// Zeichen im Kasten auf das Raster bringen (nur Pixel der Flächen `teile`); senkrecht bezogen auf die Zeile.
    fn glyph(&self, k: &Kasten, teile: &[u32], marke: &[u32], zeile: &Kasten) -> Glyph {
        let zh = zeile.hoehe().max(1) as f32;
        let mut raster = vec![0.0f32; RB * RH];
        for (ry, zeile_r) in raster.chunks_mut(RB).enumerate() {
            let y0 = zeile.y0 as f32 + ry as f32 * zh / RH as f32;
            let y1 = zeile.y0 as f32 + (ry + 1) as f32 * zh / RH as f32;
            for (rx, zelle) in zeile_r.iter_mut().enumerate() {
                let x0 = k.x0 as f32 + rx as f32 * k.breite() as f32 / RB as f32;
                let x1 = k.x0 as f32 + (rx + 1) as f32 * k.breite() as f32 / RB as f32;
                let (mut an, mut alle) = (0, 0);
                for y in y0.floor() as usize..(y1.ceil() as usize).min(self.h) {
                    for x in x0.floor() as usize..(x1.ceil() as usize).min(k.x1) {
                        if y >= k.y0 && y < k.y1 && self.an(x, y) {
                            an += usize::from(teile.contains(&marke[y * self.b + x]));
                        }
                        alle += 1;
                    }
                }
                *zelle = if alle > 0 { an as f32 / alle as f32 } else { 0.0 };
            }
        }
        Glyph {
            raster,
            breite: k.breite() as f32 / zh,
            oben: (k.y0 as f32 - zeile.y0 as f32) / zh,
            unten: (k.y1 as f32 - zeile.y0 as f32) / zh,
        }
    }
}

/// Textzeilen im Bild finden. `zeichenhoehe`: erwartete Höhe der Großbuchstaben in Pixeln (Bereich min..max).
pub fn zeilen_finden(
    rgba: &[u8],
    breite: usize,
    hoehe: usize,
    art: Aufbereitung,
    zeichenhoehe: (usize, usize),
) -> Vec<Zeile> {
    let m = Maske::aus_rgba(rgba, breite, hoehe, art);
    let (flaechen, marke) = m.flaechen();
    // Zeichen: plausible Höhe, nicht breiter als hoch × 1,5, nicht zu leer oder zu voll
    let gross: Vec<(Kasten, u32)> = flaechen
        .iter()
        .enumerate()
        .map(|(i, (k, n))| (k, n, i as u32 + 1))
        .filter(|(k, n, _)| {
            let fuellung = **n as f32 / (k.breite() * k.hoehe()) as f32;
            (zeichenhoehe.0..=zeichenhoehe.1).contains(&k.hoehe())
                && k.breite() <= k.hoehe() * 3 / 2
                && (0.08..0.95).contains(&fuellung)
        })
        .map(|(k, _, i)| (*k, i))
        .collect();
    // Zeilen: Zeichen mit überlappender Höhe
    let mut zeilen: Vec<(Kasten, Vec<(Kasten, u32)>)> = Vec::new();
    let mut sortiert = gross.clone();
    sortiert.sort_by_key(|(k, _)| (k.y0 + k.y1) / 2);
    for (k, i) in sortiert {
        let mitte = (k.y0 + k.y1) / 2;
        match zeilen.iter_mut().find(|(z, _)| mitte >= z.y0 && mitte < z.y1) {
            Some((z, ks)) => {
                *z = z.vereinen(&k);
                ks.push((k, i));
            }
            None => zeilen.push((k, vec![(k, i)])),
        }
    }
    // Zeilen mit nur einem Zeichen sind meist Störungen
    zeilen.retain(|(_, ks)| ks.len() >= 2);
    // Kleine Teile (Punkte, Doppelpunkt, i-Punkt) der Zeile zuordnen
    for (z, ks) in &mut zeilen {
        let zh = z.hoehe();
        let grosse = ks.clone();
        // Löcher in Buchstaben (z. B. heller Himmel im „8“) liegen ganz im Zeichen – nicht dazunehmen
        let im_zeichen =
            |k: &Kasten| grosse.iter().any(|(g, _)| k.x0 >= g.x0 && k.x1 <= g.x1 && k.y0 >= g.y0 && k.y1 <= g.y1);
        for (i, (k, _)) in flaechen.iter().enumerate() {
            if !im_zeichen(k)
                && k.hoehe() < zeichenhoehe.0
                && k.hoehe() * 2 <= zh
                && k.breite() <= zh
                && k.y0 >= z.y0
                && k.y1 <= z.y1
                && k.x0 + zh >= z.x0
                && k.x1 <= z.x1 + zh
            {
                ks.push((*k, i as u32 + 1));
            }
        }
    }
    let mut aus = Vec::new();
    for (z, mut ks) in zeilen {
        ks.sort_by_key(|(k, _)| k.x0);
        // Teile, die sich waagerecht überlappen, gehören zu einem Zeichen (z. B. „:“ oder „i“)
        let mut zeichen: Vec<(Kasten, Vec<u32>)> = Vec::new();
        for (k, i) in ks {
            match zeichen.last_mut() {
                Some((l, teile)) if k.x0 < l.x1 => {
                    *l = l.vereinen(&k);
                    teile.push(i);
                }
                _ => zeichen.push((k, vec![i])),
            }
        }
        let zeile = zeichen.iter().fold(z, |a, (k, _)| a.vereinen(k));
        let zh = zeile.hoehe() as f32;
        // Leerzeichen: Lücke deutlich größer als üblich
        let mut abstaende: Vec<usize> = zeichen.windows(2).map(|w| w[1].0.x0.saturating_sub(w[0].0.x1)).collect();
        abstaende.sort_unstable();
        let ueblich = abstaende.get(abstaende.len() / 2).copied().unwrap_or(0) as f32;
        let mut leer_vor = vec![false];
        leer_vor.extend(
            zeichen
                .windows(2)
                .map(|w| w[1].0.x0.saturating_sub(w[0].0.x1) as f32 > (ueblich + 0.35 * zh).max(0.5 * zh)),
        );
        let glyphen = zeichen.iter().map(|(k, teile)| m.glyph(k, teile, &marke, &zeile)).collect();
        aus.push(Zeile { kasten: zeile, glyphen, leer_vor });
    }
    aus.sort_by_key(|z| z.kasten.y0);
    aus
}

/// Eine gelernte Schrift: Muster je Zeichen.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Schrift {
    pub muster: BTreeMap<char, Vec<Glyph>>,
}

fn abstand(a: &Glyph, b: &Glyph) -> f32 {
    let raster: f32 = a.raster.iter().zip(&b.raster).map(|(x, y)| (x - y).abs()).sum::<f32>() / (RB * RH) as f32;
    raster + 0.5 * (a.breite - b.breite).abs() + 0.5 * ((a.oben - b.oben).abs() + (a.unten - b.unten).abs())
}

/// Bis zu diesem Abstand gilt ein Zeichen als erkannt.
const ERKANNT_BIS: f32 = 0.22;

impl Schrift {
    /// Zeile lesen; Unbekanntes wird `?`.
    pub fn erkennen(&self, z: &Zeile) -> String {
        let mut s = String::new();
        for (g, leer) in z.glyphen.iter().zip(&z.leer_vor) {
            if *leer && !s.is_empty() {
                s.push(' ');
            }
            let bestes = self
                .muster
                .iter()
                .flat_map(|(c, ms)| ms.iter().map(move |m| (*c, abstand(g, m))))
                .min_by(|a, b| a.1.total_cmp(&b.1));
            s.push(match bestes {
                Some((c, d)) if d <= ERKANNT_BIS => c,
                _ => '?',
            });
        }
        s
    }

    /// Aus einer Zeile mit bekanntem Text lernen. Leerzeichen im Text werden übergangen; die Zahl der übrigen
    /// Zeichen muss zur Zeile passen. Liefert die Zahl neu gelernter Muster.
    pub fn lernen(&mut self, z: &Zeile, text: &str) -> Result<usize, String> {
        let zeichen: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
        if zeichen.len() != z.glyphen.len() {
            return Err(format!("{} Zeichen im Text, {} im Bild", zeichen.len(), z.glyphen.len()));
        }
        let mut neu = 0;
        for (c, g) in zeichen.into_iter().zip(&z.glyphen) {
            let ms = self.muster.entry(c).or_default();
            // nur, wenn es sich von den vorhandenen Mustern unterscheidet
            if ms.iter().all(|m| abstand(g, m) > 0.03) && ms.len() < MUSTER_JE_ZEICHEN {
                ms.push(g.clone());
                neu += 1;
            }
        }
        Ok(neu)
    }
}

#[cfg(test)]
mod tests {
    use super::tests_hilfe::*;
    use super::*;

    #[test]
    fn lernen_und_wiedererkennen() {
        let lern = ["08/01/2022 16:38:13", "N48200222E009579422 073KM/H"];
        let z = lesen(&lern, 1);
        assert_eq!(z.len(), 2, "zwei Zeilen, der helle Himmel zählt nicht");
        assert_eq!(z[0].glyphen.len(), 18);
        let mut s = Schrift::default();
        for (zeile, text) in z.iter().zip(lern) {
            s.lernen(zeile, text).unwrap();
        }
        assert_eq!(s.erkennen(&z[0]), "08/01/2022 16:38:13");
        // anderer Text, anderer Grund
        let neu = ["12/12/2021 09:45:57", "N51234567E007654321 120KM/H"];
        let z2 = lesen(&neu, 7);
        assert_eq!(z2.len(), 2);
        assert_eq!(s.erkennen(&z2[0]), neu[0]);
        assert_eq!(s.erkennen(&z2[1]), neu[1]);
        // in die Textauswertung: Tempo und Koordinaten
        let l = crate::auswerten(&s.erkennen(&z2[1]), &crate::OCR_REGION);
        assert_eq!(l.kmh, Some(120.0));
    }

    #[test]
    fn unbekannt_und_falsche_laenge() {
        let z = lesen(&["0123"], 3);
        let mut s = Schrift::default();
        assert!(s.lernen(&z[0], "012").is_err());
        s.lernen(&z[0], "0123").unwrap();
        let z2 = lesen(&["4501"], 4);
        assert_eq!(s.erkennen(&z2[0]), "??01");
        // Schrift lässt sich speichern
        let json = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<Schrift>(&json).unwrap(), s);
    }
}

#[cfg(test)]
mod tests_hilfe {
    use super::*;

    /// 5×7-Pixelschrift für die Tests (wie viele Dashcams, nur selbst gezeichnet).
    pub fn zeichen_5x7(c: char) -> [&'static str; 7] {
        match c {
            '0' => [".###.", "#...#", "#..##", "#.#.#", "##..#", "#...#", ".###."],
            '1' => ["..#..", ".##..", "..#..", "..#..", "..#..", "..#..", ".###."],
            '2' => [".###.", "#...#", "....#", "...#.", "..#..", ".#...", "#####"],
            '3' => ["####.", "....#", "....#", ".###.", "....#", "....#", "####."],
            '4' => ["...#.", "..##.", ".#.#.", "#..#.", "#####", "...#.", "...#."],
            '5' => ["#####", "#....", "####.", "....#", "....#", "#...#", ".###."],
            '6' => ["..##.", ".#...", "#....", "####.", "#...#", "#...#", ".###."],
            '7' => ["#####", "....#", "...#.", "..#..", ".#...", ".#...", ".#..."],
            '8' => [".###.", "#...#", "#...#", ".###.", "#...#", "#...#", ".###."],
            '9' => [".###.", "#...#", "#...#", ".####", "....#", "...#.", ".##.."],
            '/' => ["....#", "....#", "...#.", "..#..", ".#...", "#....", "#...."],
            ':' => [".....", "..#..", "..#..", ".....", "..#..", "..#..", "....."],
            'N' => ["#...#", "##..#", "#.#.#", "#..##", "#...#", "#...#", "#...#"],
            'E' => ["#####", "#....", "#....", "####.", "#....", "#....", "#####"],
            'K' => ["#...#", "#..#.", "#.#..", "##...", "#.#..", "#..#.", "#...#"],
            'M' => ["#...#", "##.##", "#.#.#", "#.#.#", "#...#", "#...#", "#...#"],
            'H' => ["#...#", "#...#", "#...#", "#####", "#...#", "#...#", "#...#"],
            _ => [".....", ".....", ".....", ".....", ".....", ".....", "....."],
        }
    }

    /// Bild mit Zeilen weißer Schrift (Maßstab 3, schwarzer Rand) über unruhigem Grund und einem großen hellen
    /// „Himmel“ – RGBA.
    pub fn bild(zeilen: &[&str], b: usize, h: usize, saat: u32) -> Vec<u8> {
        let mut px = vec![0u8; b * h * 4];
        let mut z = saat;
        for (i, p) in px.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            z = z.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let (x, y) = (i % b, i / b);
            let himmel = y < h / 3 && x > b / 2;
            let g = if himmel { 250 } else { 60 + (z >> 24) as u8 % 90 };
            *p = [g, g, g.saturating_add(10), 255];
        }
        let s = 3;
        for (zi, text) in zeilen.iter().enumerate() {
            let (x0, y0) = (6, 6 + zi * 40);
            for (ci, c) in text.chars().enumerate() {
                let muster = zeichen_5x7(c);
                for (ry, reihe) in muster.iter().enumerate() {
                    for (rx, v) in reihe.bytes().enumerate() {
                        if v != b'#' {
                            continue;
                        }
                        let (bx, by) = (x0 + ci * 6 * s + rx * s, y0 + ry * s);
                        // schwarzer Rand, dann weiße Füllung
                        for dy in 0..s + 2 {
                            for dx in 0..s + 2 {
                                let (x, y) = (bx + dx - 1, by + dy - 1);
                                let p = &mut px[(y * b + x) * 4..][..3];
                                if p[0] != 255 {
                                    p.copy_from_slice(&[0, 0, 0]);
                                }
                            }
                        }
                        for dy in 0..s {
                            for dx in 0..s {
                                px[((by + dy) * b + bx + dx) * 4..][..3].copy_from_slice(&[255, 255, 255]);
                            }
                        }
                    }
                }
            }
        }
        px
    }

    pub fn lesen(zeilen: &[&str], saat: u32) -> Vec<Zeile> {
        let (b, h) = (560, 120);
        zeilen_finden(&bild(zeilen, b, h, saat), b, h, Aufbereitung::WeissHell, (12, 30))
    }
}
