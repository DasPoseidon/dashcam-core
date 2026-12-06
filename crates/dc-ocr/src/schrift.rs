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
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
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
    fn verschoben(&self, dx: usize, dy: usize) -> Kasten {
        Kasten { x0: self.x0 + dx, y0: self.y0 + dy, x1: self.x1 + dx, y1: self.y1 + dy }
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
    /// Kasten jedes Zeichens im Bild.
    pub zeichen: Vec<Kasten>,
    /// Flächen (Nummern im Ausschnitt), aus denen jedes Zeichen besteht.
    teile: Vec<Vec<u32>>,
    ausschnitt: Ausschnitt,
}

/// Flächennummern im Kasten einer Zeile (0 = keine Schrift): Damit lassen sich Bruchstücke eines Zeichens – die
/// Punkte eines „:“, ein abgerissener Strich – auch nachträglich zu einem Zeichen vereinen.
#[derive(Debug, Clone, PartialEq, Default)]
struct Ausschnitt {
    kasten: Kasten,
    marke: Vec<u32>,
}

impl Ausschnitt {
    fn aus(marke: &[u32], b: usize, k: Kasten) -> Self {
        let mut m = Vec::with_capacity(k.breite() * k.hoehe());
        for y in k.y0..k.y1 {
            m.extend_from_slice(&marke[y * b + k.x0..y * b + k.x1]);
        }
        Self { kasten: k, marke: m }
    }

    fn marke(&self, x: usize, y: usize) -> u32 {
        let k = &self.kasten;
        if x < k.x0 || x >= k.x1 || y < k.y0 || y >= k.y1 {
            return 0;
        }
        self.marke[(y - k.y0) * k.breite() + x - k.x0]
    }

    /// Zeichen im Kasten auf das Raster bringen (nur Pixel der Flächen `teile`); senkrecht bezogen auf die Zeile.
    fn glyph(&self, k: &Kasten, teile: &[u32], zeile: &Kasten) -> Glyph {
        let zh = zeile.hoehe().max(1) as f32;
        let mut raster = vec![0.0f32; RB * RH];
        for (ry, zeile_r) in raster.chunks_mut(RB).enumerate() {
            let y0 = zeile.y0 as f32 + ry as f32 * zh / RH as f32;
            let y1 = zeile.y0 as f32 + (ry + 1) as f32 * zh / RH as f32;
            for (rx, zelle) in zeile_r.iter_mut().enumerate() {
                let x0 = k.x0 as f32 + rx as f32 * k.breite() as f32 / RB as f32;
                let x1 = k.x0 as f32 + (rx + 1) as f32 * k.breite() as f32 / RB as f32;
                let (mut an, mut alle) = (0, 0);
                for y in y0.floor() as usize..(y1.ceil() as usize).min(self.kasten.y1) {
                    for x in x0.floor() as usize..(x1.ceil() as usize).min(k.x1) {
                        if y >= k.y0 && y < k.y1 {
                            an += usize::from(teile.contains(&self.marke(x, y)));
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

/// So viele Bruchstücke werden höchstens zu einem Zeichen vereint.
const HOECHSTENS_TEILE: usize = 3;
/// Vereinte Bruchstücke sind höchstens so breit (Anteil der Zeilenhöhe) – breiter sind es zwei Zeichen.
const VEREINT_BREIT_BIS: f32 = 1.35;
/// So breit (Anteil der Zeilenhöhe) dürfen vereinte Bruchstücke immer werden – auch wenn die übrigen Zeichen schmal
/// sind (ein „M“ zerfällt in zwei Hälften).
const BREITE_BUCHSTABEN: f32 = 1.3;

impl Zeile {
    /// Die Zeichen `i..i + n` als ein Zeichen: Kasten, Flächen und Merkmale.
    fn lauf(&self, i: usize, n: usize) -> (Kasten, Vec<u32>, Glyph) {
        if n == 1 {
            return (self.zeichen[i], self.teile[i].clone(), self.glyphen[i].clone());
        }
        let k = self.zeichen[i + 1..i + n].iter().fold(self.zeichen[i], |a, k| a.vereinen(k));
        let mut teile: Vec<u32> = self.teile[i..i + n].concat();
        teile.sort_unstable();
        teile.dedup();
        let g = self.ausschnitt.glyph(&k, &teile, &self.kasten);
        (k, teile, g)
    }

    /// So breit dürfen vereinte Bruchstücke höchstens werden: etwas mehr als die breiteren großen Zeichen der
    /// Zeile, mindestens [`BREITE_BUCHSTABEN`], höchstens [`VEREINT_BREIT_BIS`] der Zeilenhöhe.
    fn breit_bis(&self) -> f32 {
        let zh = self.kasten.hoehe() as f32;
        let mut b: Vec<usize> =
            self.zeichen.iter().filter(|k| k.hoehe() as f32 >= zh * 0.75).map(|k| k.breite()).collect();
        b.sort_unstable();
        let typisch = b.get(b.len() * 3 / 4).map_or(f32::INFINITY, |b| *b as f32 * 1.2);
        // breite Buchstaben (M, W) einer Proportionalschrift sind fast so breit wie die Zeile hoch
        typisch.max(zh * BREITE_BUCHSTABEN).min(zh * VEREINT_BREIT_BIS)
    }

    /// Dürfen die Zeichen `i..i + n` ein Zeichen sein? Nicht über ein Leerzeichen hinweg, nicht breiter als
    /// `breit_bis` ([`Zeile::breit_bis`]).
    fn vereinbar(&self, i: usize, n: usize, breit_bis: f32) -> bool {
        if n == 1 {
            return true;
        }
        let breite = self.zeichen[i + n - 1].x1.max(self.zeichen[i].x1) - self.zeichen[i].x0;
        !self.leer_vor[i + 1..i + n].iter().any(|l| *l) && breite as f32 <= breit_bis
    }

    /// Dieselbe Zeile, aber je `laeufe[j]` aufeinanderfolgende Zeichen zu einem vereint (Summe = Zahl der Zeichen).
    pub fn vereint(&self, laeufe: &[usize]) -> Option<Zeile> {
        if laeufe.contains(&0) || laeufe.iter().sum::<usize>() != self.glyphen.len() {
            return None;
        }
        let mut z = Zeile {
            kasten: self.kasten,
            glyphen: Vec::with_capacity(laeufe.len()),
            leer_vor: Vec::with_capacity(laeufe.len()),
            zeichen: Vec::with_capacity(laeufe.len()),
            teile: Vec::with_capacity(laeufe.len()),
            ausschnitt: self.ausschnitt.clone(),
        };
        let mut i = 0;
        for &n in laeufe {
            let (k, t, g) = self.lauf(i, n);
            z.zeichen.push(k);
            z.teile.push(t);
            z.glyphen.push(g);
            z.leer_vor.push(self.leer_vor[i]);
            i += n;
        }
        Some(z)
    }

    /// Nur die Teile `von..bis` der Zeile (z. B. Datum und Uhrzeit am Anfang einer längeren Zeile).
    pub fn teil(&self, von: usize, bis: usize) -> Option<Zeile> {
        if von >= bis || bis > self.glyphen.len() {
            return None;
        }
        let k = self.zeichen[von + 1..bis].iter().fold(self.zeichen[von], |a, k| a.vereinen(k));
        let kasten = Kasten { x0: k.x0, x1: k.x1, ..self.kasten };
        let mut leer_vor = self.leer_vor[von..bis].to_vec();
        leer_vor[0] = false;
        Some(Zeile {
            kasten,
            glyphen: self.glyphen[von..bis].to_vec(),
            leer_vor,
            zeichen: self.zeichen[von..bis].to_vec(),
            teile: self.teile[von..bis].to_vec(),
            ausschnitt: self.ausschnitt.clone(),
        })
    }

    /// Wie gut passt `text` zur Zeile, gemessen nur an ihr selbst: Gleiche Zeichen sollen gleich aussehen, verschiedene
    /// verschieden. Liefert (Bestätigungen, Widersprüche) – je Zeichen, ob sein ähnlichstes anderes Zeichen der Zeile
    /// (bei fast gleichem Aussehen) dasselbe Zeichen ist. `None`, wenn sich der Text nicht zuordnen lässt.
    pub fn stimmigkeit(&self, text: &str) -> Option<(usize, usize)> {
        let leer = Schrift::default();
        let laeufe = leer.zuordnen(self, text)?;
        let v = self.vereint(&laeufe)?;
        let zeichen: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
        if zeichen.len() != v.glyphen.len() {
            return None;
        }
        let (mut ja, mut nein) = (0, 0);
        for (i, g) in v.glyphen.iter().enumerate() {
            let naechstes = v
                .glyphen
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .map(|(j, h)| (j, abstand(g, h)))
                .min_by(|a, b| a.1.total_cmp(&b.1));
            match naechstes {
                Some((j, d)) if d <= GLEICH_BIS && zeichen[j] == zeichen[i] => ja += 1,
                Some((j, d)) if d <= GLEICH_BIS && zeichen[j] != zeichen[i] => nein += 1,
                _ => {}
            }
        }
        Some((ja, nein))
    }

    fn verschoben(mut self, dx: usize, dy: usize) -> Zeile {
        self.kasten = self.kasten.verschoben(dx, dy);
        self.zeichen = self.zeichen.iter().map(|k| k.verschoben(dx, dy)).collect();
        self.ausschnitt.kasten = self.ausschnitt.kasten.verschoben(dx, dy);
        self
    }
}

/// Schwarzweiß-Maske: `true` = Schrift.
struct Maske {
    b: usize,
    h: usize,
    px: Vec<bool>,
    /// Helligkeit des Originals (für den Rand der Schrift).
    hell: Vec<u8>,
}

/// Unterhalb dieser Helligkeit gilt ein Pixel als dunkler Rand (Kennzahl je Fläche; an echten, skalierten Bildern
/// ist der Rand oft nur grau – als alleiniges Merkmal taugt er nicht).
const DUNKEL: u8 = 140;

impl Maske {
    fn aus_rgba(rgba: &[u8], b: usize, h: usize, art: Aufbereitung) -> Self {
        let mut kopie = rgba.to_vec();
        vorbereiten(&mut kopie, art); // dunkle Schrift auf hellem Grund
        let px = kopie.as_chunks::<4>().0.iter().map(|p| p[0] < 128).collect();
        let hell = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| ((u32::from(p[0]) * 299 + u32::from(p[1]) * 587 + u32::from(p[2]) * 114) / 1000) as u8)
            .collect();
        Self { b, h, px, hell }
    }

    /// Lange, dünne, etwa waagrechte Linien entfernen – Spiegelungen auf der Scheibe oder Kanten der Motorhaube, die
    /// durch die Einblendung laufen, verbinden sonst alle Zeichen zu einer Fläche. Die Länge eines Pixels ist der
    /// längste Weg durch Schrift, der je Spalte höchstens eine Zeile steigt oder fällt (auch schräge Linien); entfernt
    /// wird, was länger als zwei Zeichenhöhen (`zh`: kleinste plausible) und nicht dicker als die Linie ist.
    /// Senkrechte Striche der Zeichen, die die Linie kreuzt, bleiben stehen.
    fn linien_entfernen(&mut self, zh: usize) {
        let (lang, duenn) = (2 * zh, (zh / 3).max(2));
        let (b, h) = (self.b, self.h);
        // Weglänge bis hierher von links bzw. von rechts
        let mut links = vec![0u32; self.px.len()];
        let mut rechts = vec![0u32; self.px.len()];
        let nachbar = |weg: &[u32], x: usize, y: usize| {
            (y.saturating_sub(1)..(y + 2).min(h)).map(|ny| weg[ny * b + x]).max().unwrap_or(0)
        };
        for x in 0..b {
            for y in 0..h {
                if self.px[y * b + x] {
                    links[y * b + x] = 1 + if x > 0 { nachbar(&links, x - 1, y) } else { 0 };
                }
            }
        }
        for x in (0..b).rev() {
            for y in 0..h {
                if self.px[y * b + x] {
                    rechts[y * b + x] = 1 + if x + 1 < b { nachbar(&rechts, x + 1, y) } else { 0 };
                }
            }
        }
        let lang_i = |i: usize| (links[i] + rechts[i]) as usize > lang + 1;
        // senkrechte Dicke je Pixel
        let mut senk = vec![0usize; self.px.len()];
        for x in 0..b {
            let mut y = 0;
            while y < h {
                let e = (y..h).find(|&e| !self.px[e * b + x]).unwrap_or(h);
                for yy in y..e {
                    senk[yy * b + x] = e - y;
                }
                y = e + 1;
            }
        }
        // Dicke der Linie: wie dick die langen, dünnen Stücke meist sind (zwischen den Zeichen liegt sie frei). Nur
        // so dicke Stellen entfernen – ein waagrechter Strich eines Zeichens, den sie überdeckt, ist meist dicker.
        let mut dicken: Vec<usize> =
            (0..self.px.len()).filter(|&i| self.px[i] && senk[i] <= duenn && lang_i(i)).map(|i| senk[i]).collect();
        if dicken.is_empty() {
            return;
        }
        dicken.sort_unstable();
        let dicke = dicken[dicken.len() / 2];
        for i in 0..self.px.len() {
            if self.px[i] && senk[i] <= dicke && lang_i(i) {
                self.px[i] = false;
            }
        }
    }

    /// Zusammenhängende Flächen (8er-Nachbarschaft): Kasten, Pixelzahl und Anteil dunkler Pixel im Umfeld; dazu je
    /// Pixel die Nummer seiner Fläche (+1, 0 = keine).
    fn flaechen(&self) -> (Vec<(Kasten, usize, f32)>, Vec<u32>) {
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
            let (mut umfeld, mut dunkel) = (0usize, 0usize);
            while let Some(i) = stapel.pop() {
                n += 1;
                // Umfeld: die vier Nachbarn, die nicht zur Schrift gehören
                let (x, y) = (i % self.b, i / self.b);
                for (nx, ny) in [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] {
                    if nx < self.b && ny < self.h && !self.px[ny * self.b + nx] {
                        umfeld += 1;
                        dunkel += usize::from(self.hell[ny * self.b + nx] < DUNKEL);
                    }
                }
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
            aus.push((k, n, if umfeld == 0 { 1.0 } else { dunkel as f32 / umfeld as f32 }));
        }
        (aus, marke)
    }
}

/// Teile, die deutlich breiter als ein typisches Zeichen sind (zusammengelaufen, z. B. durch Unschärfe), in gleich
/// breite Stücke teilen. Typisch ist die Breite der breiteren großen Zeichen (oberes Viertel): Schmale Zeichen
/// („1“, „I“, „:“, Bruchstücke) sind in Proportionalschriften häufig – am Median gemessen würde jede „0“ geteilt.
fn breite_teilen(zeichen: Vec<(Kasten, Vec<u32>)>) -> Vec<(Kasten, Vec<u32>)> {
    let hoch = zeichen.iter().map(|(k, _)| k.hoehe()).max().unwrap_or(0);
    let mut b: Vec<usize> =
        zeichen.iter().filter(|(k, _)| k.hoehe() * 4 >= hoch * 3).map(|(k, _)| k.breite()).collect();
    b.sort_unstable();
    let Some(&typisch) = b.get(b.len() * 3 / 4) else { return zeichen };
    let mut aus = Vec::with_capacity(zeichen.len());
    for (k, teile) in zeichen {
        let n = (k.breite() as f32 / typisch as f32).round() as usize;
        if typisch > 0 && n >= 2 && k.breite() * 10 >= typisch * 16 {
            let w = k.breite() as f32 / n as f32;
            for i in 0..n {
                let (x0, x1) = (k.x0 + (w * i as f32) as usize, k.x0 + (w * (i + 1) as f32) as usize);
                aus.push((Kasten { x0, x1: x1.min(k.x1), ..k }, teile.clone()));
            }
        } else {
            aus.push((k, teile));
        }
    }
    aus
}

/// Eine Zeile kann aus mehreren Feldern mit eigenem Raster bestehen (links Tempo, rechts Kameraname): an großen
/// Lücken trennen, jedes Feld für sich rastern, dazwischen ein Leerzeichen. `None`, wenn ein Feld nicht passt.
#[allow(clippy::type_complexity)]
fn felder_rastern(zeichen: &[(Kasten, Vec<u32>)], zh: f32) -> Option<(Vec<(Kasten, Vec<u32>)>, Vec<bool>)> {
    let mut felder: Vec<&[(Kasten, Vec<u32>)]> = Vec::new();
    let mut anfang = 0;
    for i in 1..zeichen.len() {
        if zeichen[i].0.x0.saturating_sub(zeichen[i - 1].0.x1) as f32 > zh * 2.5 {
            felder.push(&zeichen[anfang..i]);
            anfang = i;
        }
    }
    felder.push(&zeichen[anfang..]);
    let (mut aus, mut leer) = (Vec::new(), Vec::new());
    for f in felder {
        let (z, l) = if f.len() >= 4 { raster(f, zh)? } else { (f.to_vec(), vec![false; f.len()]) };
        let erstes = leer.len();
        aus.extend(z);
        leer.extend(l);
        if erstes > 0 && erstes < leer.len() {
            leer[erstes] = true;
        }
    }
    Some((aus, leer))
}

/// Zeichen auf ein Raster gleicher Zellbreite legen (dicktengleiche Schrift). `None`, wenn die Zeichen nicht in ein
/// Raster passen (zu wenige, oder weniger als 80 % der großen Zeichen sitzen auf dem Raster).
#[allow(clippy::type_complexity)]
fn raster(zeichen: &[(Kasten, Vec<u32>)], zh: f32) -> Option<(Vec<(Kasten, Vec<u32>)>, Vec<bool>)> {
    let mitte = |k: &Kasten| (k.x0 + k.x1) as f32 / 2.0;
    // große Zeichen (fast volle Zeilenhöhe) bestimmen den Abstand der Zellen
    let gross: Vec<f32> =
        zeichen.iter().filter(|(k, _)| k.hoehe() as f32 >= zh * 0.75).map(|(k, _)| mitte(k)).collect();
    if gross.len() < 4 {
        return None;
    }
    // Zellbreite: kleiner häufiger Abstand der Zeichenmitten (unteres Viertel – Leerzeichen und fehlende Zeichen
    // machen größere Abstände); zu breite, zusammengelaufene Teile zählen nicht mit
    let breiten: Vec<usize> = zeichen.iter().map(|(k, _)| k.breite()).collect();
    let mut b_sort = breiten.clone();
    b_sort.sort_unstable();
    let wmed = b_sort[b_sort.len() / 2] as f32;
    let normale: Vec<f32> = zeichen
        .iter()
        .filter(|(k, _)| k.hoehe() as f32 >= zh * 0.75 && k.breite() as f32 <= wmed * 1.3)
        .map(|(k, _)| mitte(k))
        .collect();
    let mut schritte: Vec<f32> = normale.windows(2).map(|w| w[1] - w[0]).filter(|d| *d > zh * 0.3).collect();
    schritte.sort_by(f32::total_cmp);
    let mut p = schritte.get(schritte.len() / 4).copied()?;
    if p <= 0.0 {
        return None;
    }
    let passt = |c: f32, o: f32, p: f32| {
        let z = (c - o) / p;
        (z - z.round()).abs() <= 0.3
    };
    // Ursprung: das große Zeichen, zu dem die meisten anderen auf das Raster passen
    let mut ursprung = gross.iter().copied().max_by_key(|o| gross.iter().filter(|c| passt(**c, *o, p)).count())?;
    // verfeinern: Ausgleichsgerade Mitte = Ursprung + Zelle · Breite über die passenden Zeichen
    for _ in 0..2 {
        let punkte: Vec<(f32, f32)> =
            gross.iter().filter(|c| passt(**c, ursprung, p)).map(|c| (((c - ursprung) / p).round(), *c)).collect();
        if punkte.len() < 3 {
            break;
        }
        let n = punkte.len() as f32;
        let (sx, sy) = (punkte.iter().map(|q| q.0).sum::<f32>(), punkte.iter().map(|q| q.1).sum::<f32>());
        let sxx = punkte.iter().map(|q| q.0 * q.0).sum::<f32>();
        let sxy = punkte.iter().map(|q| q.0 * q.1).sum::<f32>();
        let nenner = n * sxx - sx * sx;
        if nenner.abs() < 1e-6 {
            break;
        }
        p = (n * sxy - sx * sy) / nenner;
        ursprung = (sy - p * sx) / n;
    }
    if (gross.iter().filter(|c| passt(**c, ursprung, p)).count() as f32) < gross.len() as f32 * 0.8 {
        return None;
    }
    // zu breite Teile (zusammengelaufene Zeichen, z. B. durch Unschärfe) an den Zellgrenzen teilen
    let mut getrennt: Vec<(Kasten, Vec<u32>)> = Vec::new();
    for (k, teile) in zeichen {
        let zellen_breit = (k.breite() as f32 / p).round() as i64;
        if zellen_breit >= 2 && k.breite() as f32 > p * 1.5 {
            let erste = ((mitte(k) - ursprung) / p - (zellen_breit - 1) as f32 / 2.0).round() as i64;
            for z in erste..erste + zellen_breit {
                let (a, b) = (ursprung + (z as f32 - 0.5) * p, ursprung + (z as f32 + 0.5) * p);
                let (x0, x1) = ((a.max(k.x0 as f32)) as usize, (b.min(k.x1 as f32)) as usize);
                if x1 > x0 {
                    getrennt.push((Kasten { x0, x1, ..*k }, teile.clone()));
                }
            }
        } else {
            getrennt.push((*k, teile.clone()));
        }
    }
    // Teile in Zellen sammeln
    let mut zellen: std::collections::BTreeMap<i64, (Kasten, Vec<u32>)> = std::collections::BTreeMap::new();
    for (k, teile) in &getrennt {
        let z = (mitte(k) - ursprung) / p;
        if (z - z.round()).abs() > 0.35 {
            continue; // neben dem Raster: Störung
        }
        zellen
            .entry(z.round() as i64)
            .and_modify(|(a, t)| {
                *a = a.vereinen(k);
                t.extend(teile);
            })
            .or_insert((*k, teile.clone()));
    }
    // Zellen nur mit winzigen Teilen am Rand sind Störungen; im Inneren können es Punkte/Doppelpunkte sein
    let mut aus: Vec<(i64, (Kasten, Vec<u32>))> = zellen.into_iter().collect();
    while aus.last().is_some_and(|(_, (k, _))| (k.hoehe() as f32) < zh * 0.3) {
        aus.pop();
    }
    while aus.first().is_some_and(|(_, (k, _))| (k.hoehe() as f32) < zh * 0.3) {
        aus.remove(0);
    }
    if aus.is_empty() {
        return None;
    }
    let mut leer = vec![false];
    leer.extend(aus.windows(2).map(|w| w[1].0 - w[0].0 > 1));
    Some((aus.into_iter().map(|(_, z)| z).collect(), leer))
}

/// Textzeilen im Bild finden. `zeichenhoehe`: erwartete Höhe der Großbuchstaben in Pixeln (Bereich min..max).
pub fn zeilen_finden(
    rgba: &[u8],
    breite: usize,
    hoehe: usize,
    art: Aufbereitung,
    zeichenhoehe: (usize, usize),
) -> Vec<Zeile> {
    let mut m = Maske::aus_rgba(rgba, breite, hoehe, art);
    m.linien_entfernen(zeichenhoehe.0);
    let (flaechen, marke) = m.flaechen();
    // Zeichen: plausible Höhe, nicht breiter als hoch × 1,5, nicht zu leer oder zu voll
    let gross: Vec<(Kasten, u32)> = flaechen
        .iter()
        .enumerate()
        .map(|(i, (k, n, rand))| (k, n, rand, i as u32 + 1))
        .filter(|(k, n, rand, _)| {
            let fuellung = **n as f32 / (k.breite() * k.hoehe()) as f32;
            let _ = rand;
            (zeichenhoehe.0..=zeichenhoehe.1).contains(&k.hoehe())
                && k.breite() <= k.hoehe() * 3 / 2
                // fast ganz gefüllt nur bei schmalen Zeichen (die „1“ ist in Pixelschriften oft ein Strich)
                && (0.08..=1.0).contains(&fuellung)
                && (fuellung < 0.95 || k.breite() * 4 <= k.hoehe())
        })
        .map(|(k, _, _, i)| (*k, i))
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
    // Eine Pixelschrift hat einheitliche Ober- und Unterkanten: Ausreißer (Störungen, die die Zeile nur streifen)
    // verwerfen, die Zeile danach neu begrenzen
    for (z, ks) in &mut zeilen {
        let median = |mut v: Vec<usize>| {
            v.sort_unstable();
            v[v.len() / 2]
        };
        let (oben, unten) =
            (median(ks.iter().map(|(k, _)| k.y0).collect()), median(ks.iter().map(|(k, _)| k.y1).collect()));
        let spiel = ((unten - oben) / 5).max(2);
        let nah = |a: usize, b: usize| a + spiel >= b && a <= b + spiel;
        // Ober- und Unterkante wie die übrigen Zeichen. (Kleinbuchstaben fallen so heraus – für Tempo, Datum und
        // Koordinaten zählen Ziffern und Großbuchstaben; ein lockerer Filter ließ an echten Bildern Äste durch.)
        ks.retain(|(k, _)| nah(k.y1, unten) && nah(k.y0, oben));
        if let Some(neu) = ks.iter().map(|(k, _)| *k).reduce(|a, k| a.vereinen(&k)) {
            *z = neu;
        }
    }
    // Zeilen mit nur einem Zeichen sind meist Störungen
    zeilen.retain(|(_, ks)| ks.len() >= 2);
    // Zeichen, die eine Störung berühren (Ast, Leitplanke, heller Himmel), bilden mit ihr eine Fläche, die zu groß
    // für ein Zeichen ist: ihren Teil innerhalb der Zeile nach Spalten zerlegen und schmale, volle Stücke als
    // Zeichen nehmen – sonst fehlt das Zeichen, und die Lücke wird zum Leerzeichen
    for (z, ks) in &mut zeilen {
        let zh = z.hoehe();
        let mut breiten: Vec<usize> = ks.iter().map(|(k, _)| k.breite()).collect();
        breiten.sort_unstable();
        let typisch = breiten[breiten.len() * 3 / 4];
        let genommen: Vec<u32> = ks.iter().map(|(_, i)| *i).collect();
        let mut dazu = Vec::new();
        for (i, (k, _, _)) in flaechen.iter().enumerate() {
            let id = i as u32 + 1;
            // die Zeile ganz überdeckend, aber deutlich höher oder breiter als ein Zeichen
            if genommen.contains(&id)
                || k.y0 > z.y0
                || k.y1 < z.y1
                || (k.hoehe() <= zh + zh / 5 && k.breite() <= typisch * 3 / 2)
                || k.x1 + zh < z.x0
                || k.x0 > z.x1 + zh
            {
                continue;
            }
            let spalte = |x: usize| (z.y0..z.y1).filter(|&y| marke[y * breite + x] == id).collect::<Vec<_>>();
            let mut x = k.x0;
            while x < k.x1 {
                if spalte(x).is_empty() {
                    x += 1;
                    continue;
                }
                let x0 = x;
                let (mut y0, mut y1, mut n) = (usize::MAX, 0, 0);
                while x < k.x1 {
                    let ys = spalte(x);
                    let Some((a, b)) = ys.first().zip(ys.last()) else { break };
                    (y0, y1, n) = (y0.min(*a), y1.max(*b + 1), n + ys.len());
                    x += 1;
                }
                let stueck = Kasten { x0, y0, x1: x, y1 };
                let fuellung = n as f32 / (stueck.breite() * stueck.hoehe()) as f32;
                let frei = ks.iter().all(|(g, _)| stueck.x1 <= g.x0 || stueck.x0 >= g.x1);
                if stueck.hoehe() * 4 >= zh * 3
                    && stueck.breite() * 2 >= typisch
                    && stueck.breite() <= typisch + typisch / 4
                    && (0.15..0.9).contains(&fuellung)
                    && frei
                {
                    dazu.push((stueck, id));
                }
            }
        }
        ks.extend(dazu);
    }
    // Kleine Teile (Punkte, Doppelpunkt, i-Punkt) der Zeile zuordnen
    for (z, ks) in &mut zeilen {
        let zh = z.hoehe();
        let grosse = ks.clone();
        // Löcher in Buchstaben (z. B. heller Himmel im „8“) liegen ganz im Zeichen – nicht dazunehmen
        let im_zeichen =
            |k: &Kasten| grosse.iter().any(|(g, _)| k.x0 >= g.x0 && k.x1 <= g.x1 && k.y0 >= g.y0 && k.y1 <= g.y1);
        for (i, (k, _, rand)) in flaechen.iter().enumerate() {
            let _ = rand;
            if !im_zeichen(k)
                && k.hoehe() * 4 <= zh * 3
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
        let zh_alle = z.hoehe();
        ks.sort_by_key(|(k, _)| k.x0);
        // Teile, die sich waagerecht überlappen, gehören zu einem Zeichen (z. B. „:“ oder „i“)
        let mut zeichen: Vec<(Kasten, Vec<u32>)> = Vec::new();
        for (k, i) in ks {
            match zeichen.last_mut() {
                // überlappend oder berührend (ein „N“ zerfällt in skalierten Bildern oft in zwei Hälften); kleine
                // Teile auch mit 2 Pixeln Abstand (die Punkte eines „:“ stehen nicht immer exakt übereinander)
                Some((l, teile))
                    if k.x0 <= l.x1
                        || (k.hoehe() * 4 <= zh_alle * 3 && l.hoehe() * 4 <= zh_alle * 3 && k.x0 <= l.x1 + 2) =>
                {
                    *l = l.vereinen(&k);
                    teile.push(i);
                }
                _ => zeichen.push((k, vec![i])),
            }
        }
        let zeile = zeichen.iter().fold(z, |a, (k, _)| a.vereinen(k));
        let zh = zeile.hoehe() as f32;
        // Dashcam-Schriften sind fast immer dicktengleich (jedes Zeichen gleich breit, auch die „1“): passen die
        // Zeichen in ein Raster, werden Teile derselben Zelle vereint („/“, „:“ in Bruchstücken), Teile neben dem
        // Raster verworfen (Äste, Himmel) und leere Zellen zu Leerzeichen.
        let (zeichen, leer_vor) = match felder_rastern(&zeichen, zh) {
            Some(r) => r,
            None => {
                // sonst (Proportionalschrift): zusammengelaufene Zeichen nach der typischen Breite teilen,
                // Leerzeichen, wo Lücke und Abstand der Zeichenmitten beide deutlich größer als üblich sind (schmale
                // Zeichen wie „1“ oder „/“ haben eine große Lücke, aber einen kleinen Mittenabstand)
                let zeichen = breite_teilen(zeichen);
                let mitte = |k: &Kasten| (k.x0 + k.x1) as f32 / 2.0;
                let schritt = |w: &[(Kasten, Vec<u32>)]| mitte(&w[1].0) - mitte(&w[0].0);
                let luecke = |w: &[(Kasten, Vec<u32>)]| w[1].0.x0 as f32 - w[0].0.x1 as f32;
                let median = |mut v: Vec<f32>, sonst: f32| {
                    v.sort_by(f32::total_cmp);
                    v.get(v.len() / 2).copied().unwrap_or(sonst)
                };
                let ueblich = median(zeichen.windows(2).map(schritt).collect(), zh);
                let ueblich_luecke = median(zeichen.windows(2).map(luecke).collect(), 0.0).max(zh * 0.1);
                let mut leer = vec![false];
                leer.extend(zeichen.windows(2).map(|w| {
                    schritt(w) > ueblich * 1.5 || (schritt(w) > ueblich * 1.2 && luecke(w) > ueblich_luecke * 1.8)
                }));
                (zeichen, leer)
            }
        };
        let zeile = zeichen.iter().fold(zeichen[0].0, |a, (k, _)| a.vereinen(k));
        let ausschnitt = Ausschnitt::aus(&marke, breite, zeile);
        let glyphen = zeichen.iter().map(|(k, teile)| ausschnitt.glyph(k, teile, &zeile)).collect();
        aus.push(Zeile {
            kasten: zeile,
            glyphen,
            leer_vor,
            zeichen: zeichen.iter().map(|(k, _)| *k).collect(),
            teile: zeichen.into_iter().map(|(_, t)| t).collect(),
            ausschnitt,
        });
    }
    aus.sort_by_key(|z| z.kasten.y0);
    aus
}

/// Diese Aufbereitungen probiert [`einblendung`] (weiße Schrift in drei Schwellen, farbige Schrift).
pub const AUFBEREITUNGEN: [Aufbereitung; 4] =
    [Aufbereitung::WeissHell, Aufbereitung::Weiss, Aufbereitung::WeissMax, Aufbereitung::Farbig];

/// Textzeilen der Einblendung eines ganzen Videobildes (RGBA `b`×`h`): gesucht wird nur in den üblichen Bereichen
/// ([`crate::BEREICHE`], oberer und unterer Rand), mit der Aufbereitung `nur` oder – ohne Vorgabe – mit der, die die
/// meisten Zeichen findet. Die Kästen der Zeilen sind auf das ganze Bild bezogen.
pub fn einblendung(rgba: &[u8], b: usize, h: usize, nur: Option<Aufbereitung>) -> (Aufbereitung, Vec<Zeile>) {
    einblendung_in(rgba, b, h, nur, &crate::BEREICHE)
}

/// Wie [`einblendung`], aber nur in den angegebenen Bereichen (Anteile des Bildes) – z. B. einem von Hand
/// gewählten Lesebereich.
pub fn einblendung_in(
    rgba: &[u8],
    b: usize,
    h: usize,
    nur: Option<Aufbereitung>,
    bereiche: &[crate::Bereich],
) -> (Aufbereitung, Vec<Zeile>) {
    let zeichenhoehe = (((h as f64) * 0.012).max(6.0) as usize, ((h as f64) * 0.07).max(12.0) as usize);
    let arten: Vec<Aufbereitung> = nur.map_or_else(|| AUFBEREITUNGEN.to_vec(), |a| vec![a]);
    let mut beste: Option<(Aufbereitung, Vec<Zeile>, usize)> = None;
    for art in arten {
        let mut zeilen = Vec::new();
        for bereich in bereiche {
            let (x0, y0) = ((bereich.x * b as f64) as usize, (bereich.y * h as f64) as usize);
            let (x1, y1) = (
                ((bereich.x + bereich.b) * b as f64).min(b as f64) as usize,
                ((bereich.y + bereich.h) * h as f64).min(h as f64) as usize,
            );
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            let mut ausschnitt = Vec::with_capacity((x1 - x0) * (y1 - y0) * 4);
            for y in y0..y1 {
                ausschnitt.extend_from_slice(&rgba[(y * b + x0) * 4..(y * b + x1) * 4]);
            }
            for z in zeilen_finden(&ausschnitt, x1 - x0, y1 - y0, art, zeichenhoehe) {
                zeilen.push(z.verschoben(x0, y0));
            }
        }
        let n: usize = zeilen.iter().map(|z| z.glyphen.len()).sum();
        if beste.as_ref().is_none_or(|(_, _, m)| n > *m) {
            beste = Some((art, zeilen, n));
        }
    }
    beste.map_or((Aufbereitung::WeissHell, Vec::new()), |(a, z, _)| (a, z))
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

/// So nah sehen zwei Vorkommen desselben Zeichens im selben Bild aus ([`Zeile::stimmigkeit`]).
const GLEICH_BIS: f32 = 0.08;

/// Bis zu diesem Abstand gilt ein Zeichen als erkannt.
pub const ERKANNT_BIS: f32 = 0.22;

/// Kosten eines unbekannten Zeichens je Bruchstück beim Lesen (größer als [`ERKANNT_BIS`]: ein erkanntes Zeichen
/// geht immer vor).
const UNBEKANNT: f32 = 0.5;

/// Ab diesem Wert zählt ein Rasterpunkt fremder Muster als Schrift.
const FREMD_SCHRIFT_AB: f32 = 0.5;

/// Erste und letzte Zeile bzw. Spalte eines Rasters mit Schrift.
fn tinte(werte: &[f32], rb: usize, rh: usize) -> Option<((usize, usize), (usize, usize))> {
    let an = |x: usize, y: usize| werte[y * rb + x] >= FREMD_SCHRIFT_AB;
    let zeilen: Vec<usize> = (0..rh).filter(|&y| (0..rb).any(|x| an(x, y))).collect();
    let spalten: Vec<usize> = (0..rb).filter(|&x| (0..rh).any(|y| an(x, y))).collect();
    Some(((*zeilen.first()?, *zeilen.last()?), (*spalten.first()?, *spalten.last()?)))
}

/// Mittelwert eines Rasters über ein Rechteck mit Bruchteilen (x0..x1, y0..y1 in Rasterpunkten).
fn flaeche(werte: &[f32], rb: usize, rh: usize, (x0, x1): (f32, f32), (y0, y1): (f32, f32)) -> f32 {
    let (mut summe, mut gewicht) = (0.0, 0.0);
    for y in y0.floor().max(0.0) as usize..(y1.ceil() as usize).min(rh) {
        let wy = (y1.min(y as f32 + 1.0) - y0.max(y as f32)).max(0.0);
        for x in x0.floor().max(0.0) as usize..(x1.ceil() as usize).min(rb) {
            let wx = (x1.min(x as f32 + 1.0) - x0.max(x as f32)).max(0.0);
            summe += werte[y * rb + x] * wx * wy;
            gewicht += wx * wy;
        }
    }
    if gewicht > 0.0 { summe / gewicht } else { 0.0 }
}

impl Schrift {
    /// Eine Schrift aus den Mustern eines anderen Programms übernehmen: je Zeichen Raster mit `rb` × `rh` Werten
    /// (0…1, zeilenweise von oben; senkrecht die ganze Zeile, waagrecht die Zelle des Zeichens), danach das
    /// Seitenverhältnis der Zelle (Breite / Höhe). Die Höhe der Zeile ergibt sich aus den Ziffern und
    /// Großbuchstaben; je Zeichen werden höchstens so viele Muster übernommen, wie auch das Lernen behält.
    pub fn aus_rastern(vorlagen: &BTreeMap<char, Vec<Vec<f32>>>, rb: usize, rh: usize) -> Schrift {
        let brauchbar = |v: &Vec<f32>| v.len() == rb * rh + 1 && v[rb * rh] > 0.0;
        let mut oben = Vec::new();
        let mut unten = Vec::new();
        for (c, proben) in vorlagen {
            if !(c.is_ascii_digit() || c.is_uppercase()) {
                continue;
            }
            for ((r0, r1), _) in proben.iter().filter(|v| brauchbar(v)).filter_map(|v| tinte(v, rb, rh)) {
                oben.push(r0);
                unten.push(r1 + 1);
            }
        }
        oben.sort_unstable();
        unten.sort_unstable();
        let zo = oben.get(oben.len() * 3 / 4).copied().unwrap_or(0) as f32;
        let zu = unten.get(unten.len() / 4).copied().unwrap_or(rh) as f32;
        let zh = (zu - zo).max(1.0);
        let mut muster = BTreeMap::new();
        for (c, proben) in vorlagen {
            let glyphen: Vec<Glyph> = proben
                .iter()
                .filter(|v| brauchbar(v))
                .filter_map(|v| {
                    let ((r0, r1), (c0, c1)) = tinte(v, rb, rh)?;
                    let (x0, sb) = (c0 as f32, (c1 + 1 - c0) as f32);
                    let mut raster = Vec::with_capacity(RB * RH);
                    for ry in 0..RH {
                        let y = (zo + ry as f32 * zh / RH as f32, zo + (ry + 1) as f32 * zh / RH as f32);
                        for rx in 0..RB {
                            let x = (x0 + rx as f32 * sb / RB as f32, x0 + (rx + 1) as f32 * sb / RB as f32);
                            raster.push(flaeche(v, rb, rh, x, y));
                        }
                    }
                    Some(Glyph {
                        raster,
                        breite: v[rb * rh] * (sb / rb as f32) / (zh / rh as f32),
                        oben: (r0 as f32 - zo) / zh,
                        unten: ((r1 + 1) as f32 - zo) / zh,
                    })
                })
                .collect();
            // gleichmäßig verteilt auswählen
            let n = glyphen.len();
            let behalten: Vec<Glyph> = if n <= MUSTER_JE_ZEICHEN {
                glyphen
            } else {
                (0..MUSTER_JE_ZEICHEN).map(|i| glyphen[i * n / MUSTER_JE_ZEICHEN].clone()).collect()
            };
            if !behalten.is_empty() {
                muster.insert(*c, behalten);
            }
        }
        Schrift { muster }
    }

    /// Nächstes Muster: Zeichen und Abstand (bis [`ERKANNT_BIS`] gilt es als erkannt; dasselbe Zeichen im selben
    /// Bild liegt meist unter 0,05).
    pub fn bestes(&self, g: &Glyph) -> Option<(char, f32)> {
        self.muster
            .iter()
            .flat_map(|(c, ms)| ms.iter().map(move |m| (*c, abstand(g, m))))
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Ein einzelnes Zeichen erkennen (`None` = unbekannt).
    pub fn zeichen(&self, g: &Glyph) -> Option<char> {
        self.bestes(g).filter(|(_, d)| *d <= ERKANNT_BIS).map(|(c, _)| c)
    }

    /// Zeile lesen; Unbekanntes wird `?`.
    pub fn erkennen(&self, z: &Zeile) -> String {
        self.lesen(z).0
    }

    /// Zeile lesen und dabei Bruchstücke eines Zeichens vereinen, wenn sie zusammen ein bekanntes Zeichen ergeben
    /// (z. B. die zwei Punkte eines „:“, wenn die Kamera sie versetzt zeichnet). Liefert den Text und je gelesenem
    /// Zeichen die Zahl der Teile der Zeile, aus denen es besteht.
    pub fn lesen(&self, z: &Zeile) -> (String, Vec<usize>) {
        let n = z.glyphen.len();
        // kosten[j]: günstigste Lesung der ersten j Teile; davor: (Länge des letzten Laufs, Zeichen)
        let mut kosten = vec![f32::INFINITY; n + 1];
        let mut davor = vec![(0usize, '?'); n + 1];
        kosten[0] = 0.0;
        let teile_max = if self.muster.is_empty() { 1 } else { HOECHSTENS_TEILE };
        let breit_bis = z.breit_bis();
        for j in 1..=n {
            for l in 1..=teile_max.min(j) {
                let i = j - l;
                if !kosten[i].is_finite() || !z.vereinbar(i, l, breit_bis) {
                    continue;
                }
                let g = if l == 1 { None } else { Some(z.lauf(i, l).2) };
                let (c, k) = match self.bestes(g.as_ref().unwrap_or(&z.glyphen[i])) {
                    Some((c, d)) if d <= ERKANNT_BIS => (c, d + 0.02 * (l - 1) as f32),
                    _ => ('?', UNBEKANNT * l as f32),
                };
                if kosten[i] + k < kosten[j] {
                    kosten[j] = kosten[i] + k;
                    davor[j] = (l, c);
                }
            }
        }
        let mut laeufe = Vec::new();
        let mut j = n;
        while j > 0 {
            laeufe.push(davor[j]);
            j -= davor[j].0;
        }
        laeufe.reverse();
        let mut s = String::new();
        let mut i = 0;
        for (l, c) in &laeufe {
            if z.leer_vor[i] && !s.is_empty() {
                s.push(' ');
            }
            s.push(*c);
            i += l;
        }
        (s, laeufe.into_iter().map(|(l, _)| l).collect())
    }

    /// Den Text (Leerzeichen trennen nur Wörter) den Teilen der Zeile zuordnen: je Zeichen die Zahl der Teile.
    /// Bruchstücke eines Zeichens werden vereint, wo es am wenigsten kostet: dicht beieinander, Teile derselben
    /// Fläche, passend zu den Leerzeichen, zur Art des Zeichens (Ziffern und Großbuchstaben füllen die Zeilenhöhe,
    /// Punkte nicht) und – für schon gelernte oder mehrfach vorkommende Zeichen – zum Muster. `None`, wenn es nicht
    /// aufgeht (mehr Zeichen als Teile, oder die Teile lassen sich nicht so vereinen).
    pub fn zuordnen(&self, z: &Zeile, text: &str) -> Option<Vec<usize>> {
        let mut zeichen: Vec<(char, bool)> = Vec::new();
        let mut leer = false;
        for c in text.chars() {
            if c.is_whitespace() {
                leer = true;
            } else {
                zeichen.push((c, leer));
                leer = false;
            }
        }
        let (m, n) = (zeichen.len(), z.glyphen.len());
        if m == n {
            return Some(vec![1; n]);
        }
        if m > n || m == 0 {
            return None;
        }
        // Erst nach Lage und Form zuordnen, dann noch zweimal mit den so gefundenen Zeichen als Vorlage: Ein
        // Zeichen, das mehrmals vorkommt, sieht jedes Mal gleich aus (verglichen wird nur mit den anderen Stellen).
        let mut laeufe = self.zuordnen_mit(z, &zeichen, &[])?;
        for _ in 0..2 {
            let v = z.vereint(&laeufe)?;
            let vorlagen: Vec<(usize, char, Glyph)> = zeichen
                .iter()
                .zip(v.glyphen)
                .enumerate()
                .filter(|(_, ((c, _), _))| *c != '?')
                .map(|(k, ((c, _), g))| (k, *c, g))
                .collect();
            let neu = self.zuordnen_mit(z, &zeichen, &vorlagen)?;
            if neu == laeufe {
                break;
            }
            laeufe = neu;
        }
        // Vereinte Teile eines schon gelernten Zeichens müssen ihm auch ähneln – sonst passt der Text nicht zum
        // Bild (z. B. ein Zeichen zu wenig eingegeben)
        let mut i = 0;
        for ((c, _), l) in zeichen.iter().zip(&laeufe) {
            if *l > 1
                && let Some(ms) = self.muster.get(c)
            {
                let g = z.lauf(i, *l).2;
                if ms.iter().all(|m| abstand(&g, m) > 2.0 * ERKANNT_BIS) {
                    return None;
                }
            }
            i += l;
        }
        Some(laeufe)
    }

    /// Ein Durchgang von [`Schrift::zuordnen`]: `vorlagen` sind (Stelle im Text, Zeichen, Merkmale) aus dem
    /// vorigen Durchgang.
    fn zuordnen_mit(
        &self,
        z: &Zeile,
        zeichen: &[(char, bool)],
        vorlagen: &[(usize, char, Glyph)],
    ) -> Option<Vec<usize>> {
        let (m, n) = (zeichen.len(), z.glyphen.len());
        let zh = z.kasten.hoehe().max(1) as f32;
        let breit_bis = z.breit_bis();
        // kosten[k][j]: die ersten k Zeichen auf die ersten j Teile; davor[k][j]: Länge des letzten Laufs
        let mut kosten = vec![vec![f32::INFINITY; n + 1]; m + 1];
        let mut davor = vec![vec![0usize; n + 1]; m + 1];
        kosten[0][0] = 0.0;
        for k in 1..=m {
            let (c, leer) = zeichen[k - 1];
            for j in k..=n {
                for l in 1..=HOECHSTENS_TEILE.min(j) {
                    let i = j - l;
                    if !kosten[k - 1][i].is_finite() || !z.vereinbar(i, l, breit_bis) {
                        continue;
                    }
                    let mut kk = 0.0;
                    // Leerzeichen: im Text und im Bild an derselben Stelle?
                    if k > 1 && leer != z.leer_vor[i] {
                        kk += 0.3;
                    }
                    for t in i + 1..i + l {
                        let (a, b) = (&z.zeichen[t - 1], &z.zeichen[t]);
                        if z.teile[t - 1].iter().any(|x| z.teile[t].contains(x)) {
                            continue; // dieselbe Fläche, nur an einer Grenze getrennt
                        }
                        kk += 0.05 + b.x0.saturating_sub(a.x1) as f32 / zh;
                    }
                    // Art des Zeichens: Ziffern und Großbuchstaben reichen über die ganze Zeilenhöhe, Satzzeichen
                    // wie „.“ und „,“ nicht; ein „:“ besteht aus zwei Punkten
                    let (oben, unten) =
                        z.zeichen[i..j].iter().fold((usize::MAX, 0), |(o, u), k| (o.min(k.y0), u.max(k.y1)));
                    let hoehe = unten.saturating_sub(oben) as f32 / zh;
                    if (c.is_ascii_digit() || c.is_uppercase()) && hoehe < 0.75 {
                        kk += 0.5;
                    }
                    if matches!(c, '.' | ',' | '-' | '\'' | '_') && hoehe >= 0.75 {
                        kk += 0.5;
                    }
                    if matches!(c, ':' | ';' | '"' | '=') && l == 1 && hoehe < 0.4 {
                        kk += 0.3;
                    }
                    if c != '?' {
                        let gelernt = self.muster.get(&c).into_iter().flatten();
                        let andere = vorlagen.iter().filter(|(s, v, _)| *v == c && *s != k - 1).map(|(_, _, g)| g);
                        let mut vorbilder = gelernt.chain(andere).peekable();
                        if vorbilder.peek().is_some() {
                            let g = z.lauf(i, l).2;
                            kk += vorbilder.map(|mu| abstand(&g, mu)).fold(f32::INFINITY, f32::min).min(1.0);
                        }
                    }
                    if kosten[k - 1][i] + kk < kosten[k][j] {
                        kosten[k][j] = kosten[k - 1][i] + kk;
                        davor[k][j] = l;
                    }
                }
            }
        }
        if !kosten[m][n].is_finite() {
            return None;
        }
        let mut laeufe = vec![0; m];
        let mut j = n;
        for k in (1..=m).rev() {
            laeufe[k - 1] = davor[k][j];
            j -= davor[k][j];
        }
        Some(laeufe)
    }

    /// Aus einer Zeile mit bekanntem Text lernen. Leerzeichen im Text werden übergangen. Hat die Zeile mehr Teile
    /// als der Text Zeichen, werden Bruchstücke vereint ([`Schrift::zuordnen`]). `?` steht für ein Zeichen, das
    /// nicht gelernt werden soll (Störung, Bruchstück). Liefert die Zahl neu gelernter Muster.
    pub fn lernen(&mut self, z: &Zeile, text: &str) -> Result<usize, String> {
        let zeichen: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
        let laeufe = self
            .zuordnen(z, text)
            .ok_or_else(|| format!("{} Zeichen im Text, {} im Bild", zeichen.len(), z.glyphen.len()))?;
        let vereint;
        let z = if laeufe.iter().all(|l| *l == 1) {
            z
        } else {
            vereint = z.vereint(&laeufe).ok_or("Zuordnung passt nicht zur Zeile")?;
            &vereint
        };
        let mut neu = 0;
        for (c, g) in zeichen.into_iter().zip(&z.glyphen).filter(|(c, _)| *c != '?') {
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
    fn einblendung_im_ganzen_bild() {
        // Full-HD-Bild, Schrift im oberen Rand; „Himmel“ rechts oben
        let (b, h) = (1920, 1080);
        let px = super::beispiel::bild(&["08/01/2022 16:38:13", "N48200222E009579422 073KM/H"], b, h, 3);
        let (art, zeilen) = einblendung(&px, b, h, None);
        assert_eq!(zeilen.len(), 2, "{art:?}");
        let mut s = Schrift::default();
        s.lernen(&zeilen[0], "08/01/2022 16:38:13").unwrap();
        s.lernen(&zeilen[1], "N48200222E009579422 073KM/H").unwrap();
        let px2 = super::beispiel::bild(&["12/12/2021 09:45:57", "N51234567E007654321 120KM/H"], b, h, 9);
        let (_, z2) = einblendung(&px2, b, h, Some(art));
        let text: Vec<String> = z2.iter().map(|z| s.erkennen(z)).collect();
        assert_eq!(text, ["12/12/2021 09:45:57", "N51234567E007654321 120KM/H"]);
        assert!(z2[0].kasten.y0 < h / 10, "Kasten aufs ganze Bild bezogen");
    }

    #[test]
    fn linie_durch_die_einblendung() {
        // eine helle, leicht schräge Spiegelung quer durch die zweite Zeile verbindet sonst alle Zeichen
        let (b, h) = (1920, 1080);
        let zeilen = ["08/01/2022 16:38:13", "N48200222E009579422 073KM/H"];
        let px = super::beispiel::bild(&zeilen, b, h, 3);
        let (art, z) = einblendung(&px, b, h, None);
        let mut s = Schrift::default();
        s.lernen(&z[0], zeilen[0]).unwrap();
        s.lernen(&z[1], zeilen[1]).unwrap();
        let mut px2 = px.clone();
        for x in 150..b {
            let y = 50 + (x - 150) / 60;
            for dy in 0..2 {
                px2[((y + dy) * b + x) * 4..][..3].copy_from_slice(&[255, 255, 255]);
            }
        }
        let (_, z2) = einblendung(&px2, b, h, Some(art));
        let text: Vec<String> = z2.iter().map(|z| s.erkennen(z)).collect();
        assert_eq!(text, zeilen);
    }

    #[test]
    fn einblendung_im_lesebereich() {
        // Schrift oben; ein Lesebereich nur um die zweite Zeile findet nur sie, einer unten gar nichts
        let (b, h) = (1920, 1080);
        let px = super::beispiel::bild(&["08/01/2022 16:38:13", "N48200222E009579422 073KM/H"], b, h, 3);
        let (_, alle) = einblendung(&px, b, h, None);
        let k = alle[1].kasten;
        let rand = 4.0;
        let bereich = crate::Bereich {
            x: (k.x0 as f64 - rand) / b as f64,
            y: (k.y0 as f64 - rand) / h as f64,
            b: (k.x1 as f64 - k.x0 as f64 + 2.0 * rand) / b as f64,
            h: (k.y1 as f64 - k.y0 as f64 + 2.0 * rand) / h as f64,
        };
        let (_, z) = einblendung_in(&px, b, h, None, &[bereich]);
        assert_eq!(z.len(), 1);
        assert_eq!(z[0].kasten, k, "Kasten aufs ganze Bild bezogen");
        let unten = crate::Bereich { x: 0.0, y: 0.5, b: 1.0, h: 0.5 };
        assert!(einblendung_in(&px, b, h, None, &[unten]).1.is_empty());
    }

    #[test]
    fn stoerung_neben_dem_raster() {
        // Schrift im Maßstab 3: Zelle 18 px, Zeichen 15 px; zwischen „2022“ und „16“ ein Leerzeichen
        let (b, h) = (560, 120);
        let text = "08/01/2022 16:38:13";
        let mut px = super::beispiel::bild(&[text], b, h, 5);
        // weißer Fleck mit dunklem Rand auf Zeilenhöhe, eine halbe Zelle versetzt in der Leerzelle
        let (x0, y0) = (6 + 10 * 18 + 9, 6);
        for y in y0 - 1..y0 + 22 {
            for x in x0 - 1..x0 + 7 {
                let innen = y >= y0 && y < y0 + 21 && x >= x0 && x < x0 + 6;
                let w = if innen { 255 } else { 0 };
                px[(y * b + x) * 4..][..3].copy_from_slice(&[w, w, w]);
            }
        }
        let z = zeilen_finden(&px, b, h, Aufbereitung::WeissHell, (12, 30));
        assert_eq!(z.len(), 1);
        assert_eq!(z[0].glyphen.len(), 18, "Fleck verworfen");
        let mut s = Schrift::default();
        s.lernen(&z[0], text).unwrap();
        assert_eq!(s.erkennen(&z[0]), text, "Leerzeichen bleibt");
    }

    #[test]
    fn unbekannt_und_falsche_laenge() {
        let z = lesen(&["0123"], 3);
        let mut s = Schrift::default();
        assert!(s.lernen(&z[0], "012").is_err());
        s.lernen(&z[0], "0123").unwrap();
        let z2 = lesen(&["4501"], 4);
        assert_eq!(s.erkennen(&z2[0]), "??01");
        // „?“ überspringt ein Zeichen beim Lernen
        let mut t = Schrift::default();
        t.lernen(&z[0], "0?23").unwrap();
        assert!(!t.muster.contains_key(&'1') && !t.muster.contains_key(&'?') && t.muster.contains_key(&'3'));
        // Schrift lässt sich speichern
        let json = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<Schrift>(&json).unwrap(), s);
    }

    #[test]
    fn zeichen_an_einer_stoerung() {
        // Ein heller Strich im Hintergrund (Ast, Leitplanke) berührt die zweite „0“ und reicht weit über die Zeile:
        // Die Fläche ist zu hoch für ein Zeichen – ihr Teil in der Zeile ist es trotzdem
        let (b, h) = (560, 120);
        let text = "N 50006405";
        let mut px = super::beispiel::bild(&[text], b, h, 7);
        for y in 0..80 {
            for x in 73..76 {
                px[(y * b + x) * 4..][..3].copy_from_slice(&[255, 255, 255]);
            }
        }
        let z = &zeilen_finden(&px, b, h, Aufbereitung::WeissHell, (12, 30))[0];
        assert_eq!(z.glyphen.len(), 9, "{:?}", z.zeichen);
        assert_eq!(z.leer_vor[..4], [false, true, false, false]);
        // die gestörte „0“ sieht aus wie die übrigen
        let frei = &tests_hilfe::lesen(&[text], 7)[0];
        assert!(abstand(&z.glyphen[2], &frei.glyphen[2]) < ERKANNT_BIS, "{}", abstand(&z.glyphen[2], &frei.glyphen[2]));
    }

    #[test]
    fn stimmigkeit_und_teil() {
        let z = &tests_hilfe::lesen(&["08/01/2022 16:38:13 N48"], 5)[0];
        let (ja, nein) = z.stimmigkeit("08/01/2022 16:38:13 N48").unwrap();
        assert!(ja >= 10 && nein == 0, "{ja} {nein}");
        // eine Sekunde daneben: die „3“ am Ende sieht aus wie die „3“ davor, heißt aber anders
        let (_, nein) = z.stimmigkeit("08/01/2022 16:38:14 N48").unwrap();
        assert!(nein >= 1);
        assert!(z.stimmigkeit("08").is_none(), "zu wenig Zeichen");
        // Anfang der Zeile: nur Datum und Uhrzeit
        let n = z.glyphen.len();
        let t = z.teil(0, n - 3).unwrap();
        assert_eq!(t.glyphen.len(), n - 3);
        assert!(t.stimmigkeit("08/01/2022 16:38:13").is_some());
        assert!(z.teil(3, 3).is_none() && z.teil(0, n + 1).is_none());
    }

    #[test]
    fn muster_aus_fremden_rastern() {
        // Vorlagen wie aus einem anderen Programm: Zelle 10×16, Zeichen doppelt so groß, oben und unten ein Rand;
        // die Striche dünner als im Bild – passend wird es dann nicht genau, aber als Vorschlag
        let mut vorlagen = BTreeMap::new();
        for c in "0123456789NEKMH/".chars() {
            let m = super::beispiel::zeichen_5x7(c);
            let mut v = vec![0.0f32; 160];
            for (ry, reihe) in m.iter().enumerate() {
                for (rx, b) in reihe.bytes().enumerate() {
                    if b == b'#' {
                        for (dy, dx) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                            v[(1 + ry * 2 + dy) * 10 + rx * 2 + dx] = 1.0;
                        }
                    }
                }
            }
            v.push(10.0 / 16.0);
            // eine gestörte Probe (Punkt am Rand) zeigt, dass die Zeilenhöhe aus der Mehrheit kommt
            let mut gestoert = v.clone();
            gestoert[0] = 1.0;
            vorlagen.insert(c, vec![v, gestoert, vec![0.5; 3]]);
        }
        let s = Schrift::aus_rastern(&vorlagen, 10, 16);
        assert_eq!(s.muster.len(), 16);
        assert!(s.muster.values().all(|m| m.len() == 2), "kaputte Probe verworfen");
        let n = &s.muster[&'N'][0];
        assert!((n.oben - 0.0).abs() < 0.01 && (n.unten - 1.0).abs() < 0.01, "{n:?}");
        assert!((n.breite - 10.0 / 14.0).abs() < 0.02, "Breite der Schrift zur Zeilenhöhe: {}", n.breite);
        let text = "N48200222E009579422 073KM/H";
        let z = &tests_hilfe::lesen(&[text], 3)[0];
        let gelesen: String = z.glyphen.iter().map(|g| s.bestes(g).map_or('?', |x| x.0)).collect();
        assert_eq!(gelesen, text.replace(' ', ""));
    }

    #[test]
    fn bruchstuecke_vereinen() {
        // Proportionalschrift, in der „:“ (versetzte Punkte) und „K“ (Arme lösen sich vom Stamm) in je zwei Teile
        // zerfallen: Lernen ordnet den Text trotzdem zu, Lesen vereint die Teile wieder
        let lern = "10:21 KM 1K";
        let z = zerfallend(lern, 1);
        assert_eq!(z.len(), 1);
        assert_eq!(z[0].glyphen.len(), 12, "drei Zeichen zerfallen");
        let mut s = Schrift::default();
        assert_eq!(s.zuordnen(&z[0], lern), Some(vec![1, 1, 2, 1, 1, 2, 1, 1, 2]));
        s.lernen(&z[0], lern).unwrap();
        assert_eq!(s.erkennen(&z[0]), lern);
        let neu = "21:10 MK K1";
        let z2 = zerfallend(neu, 5);
        let (text, laeufe) = s.lesen(&z2[0]);
        assert_eq!(text, neu);
        assert_eq!(laeufe, [1, 1, 2, 1, 1, 1, 2, 2, 1]);
        // mit gelernter Schrift sitzt auch die Zuordnung eines anderen Textes
        assert_eq!(s.zuordnen(&z2[0], neu).as_ref(), Some(&laeufe));
        // einzelne Zeichen
        let v = z2[0].vereint(&laeufe).unwrap();
        assert_eq!(s.zeichen(&v.glyphen[2]), Some(':'));
        assert_eq!(Schrift::default().zeichen(&v.glyphen[2]), None);
        // zwei ganze Zeichen werden nicht vereint: zu wenig Text bleibt ein Fehler
        assert!(s.lernen(&z2[0], "21:10 MK K").is_err());
    }
}

/// Beispielbilder mit einer selbst gezeichneten 5×7-Pixelschrift – für Tests (auch in Programmen, die diese
/// Bibliothek nutzen), damit dort keine echten Dashcam-Bilder nötig sind.
pub mod beispiel {

    /// 5×7-Pixelschrift für die Tests (wie viele Dashcams, nur selbst gezeichnet).
    /// Muster eines Zeichens der Beispielschrift (`#` = Pixel); unbekannte Zeichen sind leer.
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

    /// Bild (RGBA, `b`×`h`) mit Zeilen weißer Schrift (Maßstab 3, schwarzer Rand) über unruhigem Grund und einem großen hellen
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
}

#[cfg(test)]
mod tests_hilfe {
    use super::beispiel::bild;
    use super::*;

    /// Zeile in einer Proportionalschrift, deren „:“ und „K“ in zwei Teile zerfallen (Maßstab 3, weiß mit Rand).
    pub fn zerfallend(text: &str, saat: u32) -> Vec<Zeile> {
        let muster = |c: char| -> Vec<&'static str> {
            match c {
                '1' => vec![".#.", "##.", ".#.", ".#.", ".#.", ".#.", "###"],
                ':' => vec!["...", "#..", "#..", "...", "..#", "..#", "..."],
                'K' => vec!["#...#", "#..#.", "#.#..", "#.#..", "#.#..", "#..#.", "#...#"],
                ' ' => vec!["....."; 7],
                c => super::beispiel::zeichen_5x7(c).to_vec(),
            }
        };
        let (b, h, s) = (560, 60, 3);
        let mut px = bild(&[], b, h, saat);
        let mut x0 = 6;
        for c in text.chars() {
            let m = muster(c);
            for (ry, reihe) in m.iter().enumerate() {
                for (rx, v) in reihe.bytes().enumerate() {
                    if v != b'#' {
                        continue;
                    }
                    let (bx, by) = (x0 + rx * s, 6 + ry * s);
                    for y in by - 1..by + s + 1 {
                        for x in bx - 1..bx + s + 1 {
                            let p = &mut px[(y * b + x) * 4..][..3];
                            if p[0] != 255 {
                                p.copy_from_slice(&[0, 0, 0]);
                            }
                        }
                    }
                    for y in by..by + s {
                        for x in bx..bx + s {
                            px[(y * b + x) * 4..][..3].copy_from_slice(&[255, 255, 255]);
                        }
                    }
                }
            }
            x0 += (m[0].len() + 1) * s;
        }
        zeilen_finden(&px, b, h, Aufbereitung::WeissHell, (12, 30))
    }

    pub fn lesen(zeilen: &[&str], saat: u32) -> Vec<Zeile> {
        let (b, h) = (560, 120);
        zeilen_finden(&bild(zeilen, b, h, saat), b, h, Aufbereitung::WeissHell, (12, 30))
    }
}
