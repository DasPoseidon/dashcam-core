//! Interessante Stellen aus dem Ton (Lastenheft L-12): **Hupen bzw. Signaltöne** und der **Piepton der Dashcam**
//! (kurz, hoch, schmalbandig und so laut, dass er übersteuert – meist beim Sichern per Knopf oder G-Sensor; genauer
//! Zeitpunkt der Sicherung). Laute Stellen (Knall, Schlag) werden nicht mehr gesucht – das traf in echten Fahrten
//! kaum.
//!
//! Zweistufig, damit Schwellen ohne neue Auswertung änderbar sind:
//! 1. [`ProfilBauer`] macht aus den Proben (mono) ein kleines [`TonProfil`] – je 0,1 s Pegel, Spitze und
//!    Tonhaltigkeit.
//!    Das Profil wird zwischengespeichert (≈ 10 KB je Stunde).
//! 2. [`ereignisse`] findet darin mit [`TonSchwellen`] die Stellen.
//!
//! **Tonhaltigkeit:** Das Spektrum im Band 250–4000 Hz wird „weiß gemacht“ (jede Frequenz geteilt durch den Median
//! ihrer Nachbarn); gemessen wird der Anteil, der in schmalen Spitzen mindestens 10 dB über diesem Median liegt.
//! Fahrgeräusch (Rauschen jeder Färbung) hat fast keine solchen Spitzen, eine Hupe (Grundton 300–500 Hz mit
//! Obertönen) fast nur. Für Pieptöne dasselbe noch einmal im Band 1–7,5 kHz.
//!
//! **Piepton:** Der Signalton einer Dashcam ist ein Grundton (meist 1–4 kHz) mit Oberton beim Doppelten und ohne
//! tieferen Grundton darunter; oft mehrere kurze Pulse (40–60 ms) gleicher Höhe. Musik und Stimmen haben ihren
//! Grundton fast immer tiefer – ihr stärkster Ton im hohen Band ist ein Oberton, unter dem bei der Hälfte bis einem
//! Fünftel ein kaum schwächerer liegt. Für kurze Pulse wird jedes Fenster (samt Ende des vorigen) in sich
//! überlappenden Stücken untersucht. Ein Piepton zählt, wenn er übersteuert, oder als gleichmäßige Folge aus
//! mindestens drei kurzen Pulsen gleicher Höhe mit Oberton – so auch in lauter Musik.

use serde::{Deserialize, Serialize};

/// Fenster je Sekunde im Profil.
pub const FENSTER_JE_S: f64 = 10.0;

/// Pegel und Tonhaltigkeit je Fenster von 0,1 s.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TonProfil {
    /// Pegel (RMS) in dBFS.
    pub pegel_db: Vec<f32>,
    /// Tonhaltigkeit 0–1 (0 = Rauschen, 1 = nur Töne).
    pub tonal: Vec<f32>,
    /// Stärkster Ton im Band (Hz) – eine Hupe hält ihre Tonhöhe, eine Stimme gleitet. Leer in älteren Profilen.
    #[serde(default)]
    pub hz: Vec<f32>,
    /// Tonhaltigkeit im hohen Band (1–7,5 kHz, für Pieptöne). Leer in älteren Profilen.
    #[serde(default)]
    pub piep: Vec<f32>,
    /// Stärkster Ton im hohen Band (Hz).
    #[serde(default)]
    pub piep_hz: Vec<f32>,
    /// Höchster Betrag einer Probe in dBFS (0 = Vollaussteuerung). Leer in älteren Profilen.
    #[serde(default)]
    pub spitze_db: Vec<f32>,
    /// Wie weit der stärkste hohe Ton (`piep_hz`) über seiner Umgebung im Spektrum liegt (dB). Leer in älteren
    /// Profilen.
    #[serde(default)]
    pub piep_hervor_db: Vec<f32>,
    /// Dasselbe beim Doppelten von `piep_hz` (Oberton; 0, wenn außerhalb des Bands).
    #[serde(default)]
    pub piep_oberton_db: Vec<f32>,
    /// Stärkste Linie bei der Hälfte, einem Drittel, Viertel oder Fünftel von `piep_hz` relativ zum Ton selbst (dB,
    /// Leistung; −60, wenn dort keine Linie hervortritt) – ein tieferer Grundton, wie bei Obertönen von Musik.
    #[serde(default)]
    pub piep_unterton_db: Vec<f32>,
}

impl TonProfil {
    /// Hat das Profil alle Werte dieser Fassung (sonst neu berechnen)? Ein leeres Profil (Datei ohne Ton) auch.
    pub fn vollstaendig(&self) -> bool {
        let n = self.tonal.len();
        [
            self.hz.len(),
            self.piep.len(),
            self.piep_hz.len(),
            self.spitze_db.len(),
            self.piep_hervor_db.len(),
            self.piep_oberton_db.len(),
            self.piep_unterton_db.len(),
        ]
        .iter()
        .all(|l| *l == n)
    }
}

/// Baut ein Profil aus nach und nach gelieferten Proben (mono, −1…1).
pub struct ProfilBauer {
    rate: u32,
    fenster: usize,
    fft: usize,
    puffer: Vec<f32>,
    /// Ende des vorigen Fensters (halbe FFT-Länge): ein Puls über der Fenstergrenze liegt so ganz in einem Stück
    vorher: Vec<f32>,
    profil: TonProfil,
}

impl ProfilBauer {
    /// `rate`: Abtastrate der Proben (z. B. 16 000 Hz; mindestens 8 000 Hz für das Band bis 4 kHz).
    pub fn neu(rate: u32) -> Self {
        let fenster = (f64::from(rate) / FENSTER_JE_S).round().max(16.0) as usize;
        // größte Zweierpotenz, die ins Fenster passt
        let fft = 1usize << (usize::BITS - 1 - fenster.leading_zeros());
        Self {
            rate,
            fenster,
            fft,
            puffer: Vec::with_capacity(fenster),
            vorher: Vec::new(),
            profil: TonProfil::default(),
        }
    }

    pub fn hinzufuegen(&mut self, mut proben: &[f32]) {
        while !proben.is_empty() {
            let n = (self.fenster - self.puffer.len()).min(proben.len());
            self.puffer.extend_from_slice(&proben[..n]);
            proben = &proben[n..];
            if self.puffer.len() == self.fenster {
                self.fenster_auswerten();
                self.puffer.clear();
            }
        }
    }

    /// Profil (ein angefangenes letztes Fenster zählt mit, wenn es mindestens halb voll ist).
    pub fn fertig(mut self) -> TonProfil {
        if self.puffer.len() * 2 >= self.fenster {
            self.puffer.resize(self.fenster, 0.0);
            self.fenster_auswerten();
        }
        self.profil
    }

    fn fenster_auswerten(&mut self) {
        let x = &self.puffer;
        let leistung = x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len() as f64;
        self.profil.pegel_db.push((10.0 * (leistung + 1e-12).log10()) as f32);
        let spitze = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        self.profil.spitze_db.push(20.0 * (spitze + 1e-9).log10());
        let (p, hz_je_bin) = spektrum(&x[..self.fft], self.rate);
        let (tonal, hz) = tonhaltigkeit(&p, hz_je_bin, 250.0, 4000.0);
        self.profil.tonal.push(tonal);
        self.profil.hz.push(hz);
        // hohes Band: überlappende Stücke über das Fenster (samt Ende des vorigen), das mit dem stärksten Ton – ein
        // kurzer Puls liegt so in einem Stück ganz und mittig
        let oben = (0.47 * f64::from(self.rate)).min(7500.0);
        let staerke = |q: &[f64]| {
            let (von, bis) = ((1000.0 / hz_je_bin) as usize, ((oben / hz_je_bin) as usize).min(q.len()));
            q.get(von..bis).unwrap_or(&[]).iter().copied().fold(0.0, f64::max)
        };
        let erweitert: Vec<f32> = self.vorher.iter().chain(x.iter()).copied().collect();
        let schritt = (self.fft / 4).max(1);
        let letzter = erweitert.len() - self.fft;
        let mut q = p.clone();
        let mut beste = staerke(&q);
        for start in (0..letzter).step_by(schritt).chain([letzter]) {
            let s = spektrum(&erweitert[start..start + self.fft], self.rate).0;
            let st = staerke(&s);
            if st > beste {
                (q, beste) = (s, st);
            }
        }
        let q = &q;
        let (tonal, hz) = tonhaltigkeit(q, hz_je_bin, 1000.0, oben);
        self.profil.piep.push(tonal);
        self.profil.piep_hz.push(hz);
        let bei = |f: f64| hervor_db(q, (f / hz_je_bin).round() as usize);
        let f = f64::from(hz);
        self.profil.piep_hervor_db.push(if hz > 0.0 { bei(f) } else { 0.0 });
        self.profil.piep_oberton_db.push(if hz > 0.0 && 2.0 * f <= oben { bei(2.0 * f) } else { 0.0 });
        let unterton = (2..=5)
            .map(|k| f / f64::from(k))
            .filter(|u| bei(*u) >= PIEP_UNTERTON_DB)
            .map(|u| linie_db(q, (u / hz_je_bin).round() as usize) - linie_db(q, (f / hz_je_bin).round() as usize))
            .fold(-60.0f32, f32::max);
        self.profil.piep_unterton_db.push(if hz > 0.0 { unterton } else { -60.0 });
        self.vorher = x[x.len() - self.fft / 2..].to_vec();
    }
}

/// Leistungsspektrum eines Abschnitts (Länge: Zweierpotenz, Hann-Fenster) bis zur halben Abtastrate und die Breite
/// eines Bins (Hz).
fn spektrum(x: &[f32], rate: u32) -> (Vec<f64>, f64) {
    let n = x.len();
    let mut re: Vec<f64> = x
        .iter()
        .enumerate()
        .map(|(i, v)| {
            // Hann-Fenster
            let w = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / n as f64).cos();
            f64::from(*v) * w
        })
        .collect();
    let mut im = vec![0.0; n];
    fft(&mut re, &mut im);
    ((0..=n / 2).map(|k| re[k] * re[k] + im[k] * im[k]).collect(), f64::from(rate) / n as f64)
}

/// Tonhaltigkeit im Band `von_hz`–`bis_hz` eines Leistungsspektrums und Frequenz des stärksten Tons (Hz).
fn tonhaltigkeit(spektrum: &[f64], hz_je_bin: f64, von_hz: f64, bis_hz: f64) -> (f32, f32) {
    let von = (von_hz / hz_je_bin).ceil() as usize;
    let bis = ((bis_hz / hz_je_bin).floor() as usize).min(spektrum.len().saturating_sub(1));
    if bis <= von + 8 {
        return (0.0, 0.0);
    }
    let p = &spektrum[von..=bis];
    if p.iter().sum::<f64>() <= 1e-12 {
        return (0.0, 0.0);
    }
    let staerkster = (0..p.len()).max_by(|a, b| p[*a].total_cmp(&p[*b])).unwrap_or(0);
    let hz = ((von + staerkster) as f64 * hz_je_bin) as f32;
    // weiß machen: jede Frequenz relativ zum örtlichen Median (±15 Bins) – so zählt die Färbung des Rauschens nicht
    let mut spitzen = 0.0;
    let mut summe = 0.0;
    let mut nachbarn = Vec::with_capacity(31);
    for i in 0..p.len() {
        nachbarn.clear();
        nachbarn.extend_from_slice(&p[i.saturating_sub(15)..(i + 16).min(p.len())]);
        let m = nachbarn.len() / 2;
        let median = nachbarn.select_nth_unstable_by(m, f64::total_cmp).1.max(1e-30);
        let q = p[i] / median;
        summe += q;
        if q >= 10.0 {
            spitzen += q;
        }
    }
    ((spitzen / summe) as f32, hz)
}

/// Wie weit das Spektrum um Bin `bin` (±2 Bins) über dem Median seiner Umgebung (±15 Bins) liegt, in dB (mindestens
/// 0).
fn hervor_db(spektrum: &[f64], bin: usize) -> f32 {
    if bin < 3 || bin + 3 >= spektrum.len() {
        return 0.0;
    }
    let spitze = spektrum[bin - 2..=bin + 2].iter().copied().fold(0.0, f64::max);
    let mut umgebung: Vec<f64> = spektrum[bin.saturating_sub(15)..(bin + 16).min(spektrum.len())].to_vec();
    let m = umgebung.len() / 2;
    let median = umgebung.select_nth_unstable_by(m, f64::total_cmp).1.max(1e-30);
    (10.0 * (spitze / median).log10()).max(0.0) as f32
}

/// Leistung der stärksten Linie um `bin` (±2 Bins) in dB.
fn linie_db(spektrum: &[f64], bin: usize) -> f32 {
    let p = spektrum.get(bin.saturating_sub(2)..(bin + 3).min(spektrum.len())).unwrap_or(&[]);
    (10.0 * (p.iter().copied().fold(0.0, f64::max) + 1e-30).log10()) as f32
}

/// Radix-2-FFT an Ort und Stelle (Länge: Zweierpotenz).
fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut laenge = 2;
    while laenge <= n {
        let winkel = -2.0 * std::f64::consts::PI / laenge as f64;
        for start in (0..n).step_by(laenge) {
            for k in 0..laenge / 2 {
                let (s, c) = (winkel * k as f64).sin_cos();
                let (a, b) = (start + k, start + k + laenge / 2);
                let tr = re[b] * c - im[b] * s;
                let ti = re[b] * s + im[b] * c;
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
            }
        }
        laenge <<= 1;
    }
}

/// Ab wann eine Stelle im Ton als Ereignis gilt.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TonSchwellen {
    /// Hupe: Tonhaltigkeit ab …
    pub hupe_tonal: f32,
    /// … über mindestens so lange (s) …
    pub hupe_ab_s: f32,
    /// … und so viel dB über dem Grundpegel.
    pub hupe_ueber_db: f32,
    /// Piepton: Tonhaltigkeit im hohen Band ab …
    pub piep_tonal: f32,
    /// … höchstens so lange (s) …
    pub piep_bis_s: f32,
    /// … und so viel dB über dem Grundpegel (Median über ±15 s) …
    pub piep_ueber_db: f32,
    /// … und mit einer Spitze ab so viel dBFS: Der Piepton der Kamera ist so laut, dass er übersteuert – Blinker,
    /// Scheibenwischer und andere Geräusche im Auto nicht.
    pub piep_spitze_dbfs: f32,
}

impl Default for TonSchwellen {
    fn default() -> Self {
        Self {
            hupe_tonal: 0.5,
            hupe_ab_s: 0.3,
            hupe_ueber_db: 6.0,
            piep_tonal: 0.5,
            piep_bis_s: 0.5,
            piep_ueber_db: 8.0,
            piep_spitze_dbfs: -2.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum TonArt {
    /// Hupe oder anderer anhaltender Signalton.
    Hupe { dauer_s: f32 },
    /// Kurzer hoher Piepton (bzw. mehrere kurz hintereinander) – meist die Dashcam beim Sichern.
    Piep { anzahl: u8, hz: f32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TonEreignis {
    /// Beginn (s ab Anfang des Profils).
    pub t_s: f64,
    pub art: TonArt,
}

/// Grundpegel je Fenster: Median über ±15 s.
fn grundpegel(pegel: &[f32]) -> Vec<f32> {
    let r = (15.0 * FENSTER_JE_S) as usize;
    let mut v = Vec::with_capacity(2 * r + 1);
    (0..pegel.len())
        .map(|i| {
            v.clear();
            v.extend_from_slice(&pegel[i.saturating_sub(r)..(i + r + 1).min(pegel.len())]);
            let m = v.len() / 2;
            *v.select_nth_unstable_by(m, f32::total_cmp).1
        })
        .collect()
}

/// Ein Piepton liegt mindestens so viel dB über seiner Umgebung im Spektrum (schmal) …
const PIEP_HERVOR_DB: f32 = 15.0;
/// … ohne tieferen Grundton (bei der Hälfte bis einem Fünftel; zählt ab so viel dB über seiner Umgebung) …
const PIEP_UNTERTON_DB: f32 = 8.0;
/// … der höchstens so viel dB schwächer ist als der Ton (Musik: der Grundton ist meist stärker als sein Oberton) …
const PIEP_UNTERTON_ABSTAND_DB: f32 = 10.0;
/// … und hat oft einen Oberton beim Doppelten ab so viel dB.
const PIEP_OBERTON_DB: f32 = 10.0;
/// Ab so vielen Pulsen gleicher Höhe zählt eine Folge mit Oberton als Piepton, auch ohne Übersteuern – wenn die
/// Pulse kurz sind (höchstens so viele Fenster) und gleichmäßig aufeinander folgen.
pub const PIEP_PULSFOLGE: usize = 3;
const PIEP_PULS_FENSTER: usize = 2;

/// Folgen die Töne (Beginn, Ende, …) im gleichen Takt aufeinander (±1 Fenster)?
fn gleichmaessig(toene: &[(usize, usize, f32, bool, bool)]) -> bool {
    let abstaende: Vec<usize> = toene.windows(2).map(|w| w[1].0 - w[0].0).collect();
    let (min, max) = (abstaende.iter().min(), abstaende.iter().max());
    matches!((min, max), (Some(a), Some(b)) if b - a <= 1)
}

/// So viele Fenster am Anfang und Ende eines Profils zählen nicht für Hupen.
const RAND_FENSTER: usize = 2;

/// Hält der stärkste Ton in den Fenstern `a..b` seine Höhe? Bei den meisten Fenstern kam dieselbe Tonhöhe (±
/// [`TONHOEHE_SPIEL`]) in einem der [`TONHOEHE_RUECKBLICK`] Fenster davor schon vor – auch bei einer Zweiklang-Hupe,
/// deren stärkster Ton zwischen beiden Klängen wechselt. Eine Stimme gleitet und wiederholt ihre Tonhöhe kaum. Ohne
/// Tonhöhen (älteres Profil) immer `true`.
fn tonhoehe_steht(hz: &[f32], a: usize, b: usize) -> bool {
    let Some(h) = hz.get(a..b) else { return true };
    let gleich = |x: f32, y: f32| x > 0.0 && y > 0.0 && (x / y - 1.0).abs() <= TONHOEHE_SPIEL;
    let pruefbar = (1..h.len()).filter(|k| h[*k] > 0.0).count();
    let wieder =
        (1..h.len()).filter(|&k| h[k.saturating_sub(TONHOEHE_RUECKBLICK)..k].iter().any(|v| gleich(h[k], *v))).count();
    pruefbar == 0 || wieder * 10 >= pruefbar * 6
}

/// So viele Fenster zurück darf dieselbe Tonhöhe vorgekommen sein.
const TONHOEHE_RUECKBLICK: usize = 4;

/// Erlaubte Änderung der Tonhöhe zwischen zwei Fenstern (Anteil).
const TONHOEHE_SPIEL: f32 = 0.03;

/// Pieptöne und Hupen, zeitlich sortiert.
pub fn ereignisse(p: &TonProfil, s: &TonSchwellen) -> Vec<TonEreignis> {
    let n = p.pegel_db.len().min(p.tonal.len());
    let grund = grundpegel(&p.pegel_db[..n]);
    let dt = 1.0 / FENSTER_JE_S;
    let mut aus = Vec::new();
    // Pieptöne zuerst: kurze tonhaltige, übersteuerte Abschnitte im hohen Band; sie zählen nicht als Hupe
    let mut in_piep = vec![false; n];
    if p.piep.len() >= n && p.piep_hz.len() >= n {
        // neuere Profile: Grundton mit Oberton, ohne tieferen Grundton (sonst nur Tonhaltigkeit und Pegel)
        let merkmale = p.piep_hervor_db.len() >= n && p.piep_oberton_db.len() >= n && p.piep_unterton_db.len() >= n;
        let reiner_ton = |i: usize| {
            !merkmale || (p.piep_hervor_db[i] >= PIEP_HERVOR_DB && p.piep_unterton_db[i] < -PIEP_UNTERTON_ABSTAND_DB)
        };
        let oberton = |i: usize| merkmale && p.piep_oberton_db[i] >= PIEP_OBERTON_DB;
        let lauter = |i: usize| p.pegel_db[i] >= grund[i] + s.piep_ueber_db;
        let hoch: Vec<bool> = (0..n)
            .map(|i| p.piep[i] >= s.piep_tonal && p.piep_hz[i] >= 1000.0 && reiner_ton(i) && (lauter(i) || oberton(i)))
            .collect();
        let max = (f64::from(s.piep_bis_s) * FENSTER_JE_S).round().max(1.0) as usize;
        // je Piepton: Beginn, Ende, Tonhöhe, laut (übersteuert und lauter als der Grund), mit Oberton
        let mut toene: Vec<(usize, usize, f32, bool, bool)> = Vec::new();
        let mut i = 0;
        while i < n {
            if !hoch[i] {
                i += 1;
                continue;
            }
            // ein Ton endet auch, wo die Tonhöhe springt (Musik gleich daneben)
            let a = i;
            while i < n && hoch[i] && (p.piep_hz[i] / p.piep_hz[a] - 1.0).abs() <= 0.03 {
                i += 1;
            }
            let am_rand = a < RAND_FENSTER || i + RAND_FENSTER > n;
            // gleiche Tonhöhe über den Ton (±3 %)
            let h = &p.piep_hz[a..i];
            let mitte = h[h.len() / 2];
            let steht = h.iter().all(|x| (x / mitte - 1.0).abs() <= 0.03);
            // übersteuert (±1 Fenster, weil der Ton das Fenster nicht ganz füllen muss); ältere Profile ohne Spitzen
            // gelten als nicht übersteuert
            let spitze = p.spitze_db.get(a.saturating_sub(1)..(i + 1).min(n)).unwrap_or(&[]);
            let laut = spitze.iter().any(|d| *d >= s.piep_spitze_dbfs) && (a..i).any(lauter);
            let mit_oberton = (a..i).any(oberton);
            if i - a <= max && !am_rand && steht {
                toene.push((a, i, mitte, laut, mit_oberton));
            }
        }
        // Töne gleicher Höhe (±2 %) mit weniger als 1,5 s Abstand gehören zusammen (Doppelpiep, Pulsfolge). Ein
        // Piepton ist laut genug, um zu übersteuern – oder eine Folge aus mindestens drei Pulsen mit Oberton (so
        // auch in lauter Musik zu erkennen).
        // Töne anderer Höhe dazwischen (Musik) unterbrechen eine Folge nicht.
        let gleich_hoch = |x: f32, y: f32| (x / y - 1.0).abs() <= 0.02;
        let mut vergeben = vec![false; toene.len()];
        for k in 0..toene.len() {
            if vergeben[k] {
                continue;
            }
            let mut gruppe = vec![toene[k]];
            for (m, t) in toene.iter().enumerate().skip(k + 1) {
                let letzter = gruppe[gruppe.len() - 1];
                if t.0 > letzter.1 + 15 {
                    break;
                }
                if !vergeben[m] && gleich_hoch(t.2, toene[k].2) {
                    vergeben[m] = true;
                    gruppe.push(*t);
                }
            }
            let pulsfolge = gruppe.len() >= PIEP_PULSFOLGE
                && gruppe.iter().filter(|t| t.4).count() * 2 > gruppe.len()
                && gruppe.iter().all(|t| t.1 - t.0 <= PIEP_PULS_FENSTER)
                && gleichmaessig(&gruppe);
            if gruppe.iter().any(|t| t.3) || pulsfolge {
                let (a, e) = (gruppe[0].0, gruppe[gruppe.len() - 1].1);
                aus.push(TonEreignis {
                    t_s: a as f64 * dt,
                    art: TonArt::Piep { anzahl: gruppe.len().min(255) as u8, hz: toene[k].2 },
                });
                in_piep[a.saturating_sub(2)..(e + 2).min(n)].fill(true);
            }
        }
    }
    // Hupen: zusammenhängende tonhaltige, hörbar lautere Fenster
    let tonal: Vec<bool> = (0..n)
        .map(|i| !in_piep[i] && p.tonal[i] >= s.hupe_tonal && p.pegel_db[i] >= grund[i] + s.hupe_ueber_db)
        .collect();
    let mut i = 0;
    while i < n {
        if !tonal[i] {
            i += 1;
            continue;
        }
        let a = i;
        // einzelne Aussetzer (ein Fenster) überbrücken
        while i < n && (tonal[i] || (i + 1 < n && tonal[i + 1])) {
            i += 1;
        }
        let dauer = (i - a) as f64 * dt;
        // direkt am Anfang oder Ende der Datei (Einschwingen des Dekoders) nicht
        let am_rand = a < RAND_FENSTER || i + RAND_FENSTER > n;
        if dauer + 1e-9 >= f64::from(s.hupe_ab_s) && !am_rand && tonhoehe_steht(&p.hz, a, i) {
            aus.push(TonEreignis { t_s: a as f64 * dt, art: TonArt::Hupe { dauer_s: dauer as f32 } });
        }
    }
    aus.sort_by(|a, b| a.t_s.total_cmp(&b.t_s));
    aus
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Einfacher Zufall (reproduzierbar).
    struct Zufall(u64);
    impl Zufall {
        fn naechster(&mut self) -> f32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 40) as f32 / (1u64 << 24) as f32 * 2.0 - 1.0
        }
    }

    const RATE: u32 = 16_000;

    /// 30 s Fahrgeräusch (rotes Rauschen, ≈ −35 dBFS), bei 10 s ein Knall (0,15 s breitbandig laut), bei 20 s eine
    /// Hupe (0,8 s, Grundtöne 420 und 500 Hz mit Obertönen).
    fn fahrt() -> Vec<f32> {
        let mut z = Zufall(0x2545_f491_4f6c_dd1d);
        let mut braun = 0.0f32;
        (0..30 * RATE)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                braun = 0.98 * braun + 0.02 * z.naechster();
                let mut x = braun * 0.4;
                if (10.0..10.15).contains(&t) {
                    x += z.naechster() * 0.5 * (1.0 - (t - 10.0) / 0.15);
                }
                if (20.0..20.8).contains(&t) {
                    for f in [420.0, 500.0] {
                        for h in 1..=6 {
                            x += 0.05 / h as f32 * (2.0 * std::f32::consts::PI * f * h as f32 * t).sin();
                        }
                    }
                }
                x
            })
            .collect()
    }

    fn profil(proben: &[f32]) -> TonProfil {
        let mut b = ProfilBauer::neu(RATE);
        // in krummen Stücken, wie sie vom Dekoder kommen
        for stueck in proben.chunks(1024 + 37) {
            b.hinzufuegen(stueck);
        }
        b.fertig()
    }

    /// 20 s laute Musik: alle 0,25 s ein neuer Dreiklang (Grundtöne 200–900 Hz, je acht Obertöne), dazu
    /// Schlagzeug (kurze Rauschstöße); Spitzen bis an die Vollaussteuerung.
    fn musik(saat: u64) -> Vec<f32> {
        let mut z = Zufall(saat);
        let tonleiter =
            [220.0f32, 247.0, 262.0, 294.0, 330.0, 349.0, 392.0, 440.0, 494.0, 523.0, 587.0, 659.0, 784.0, 880.0];
        let mut akkord = [0.0f32; 3];
        (0..20 * RATE)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                if i % (RATE / 4) == 0 {
                    for f in akkord.iter_mut() {
                        *f = tonleiter[((z.naechster() + 1.0) * 7.0) as usize % tonleiter.len()];
                    }
                }
                let mut x = 0.0;
                for f in akkord {
                    for h in 1..=8 {
                        x += 0.12 / h as f32 * (2.0 * std::f32::consts::PI * f * h as f32 * t).sin();
                    }
                }
                // Schlag auf jede Viertel: 30 ms Rauschen
                if t % 0.5 < 0.03 {
                    x += z.naechster() * 0.6;
                }
                x.clamp(-1.0, 1.0)
            })
            .collect()
    }

    #[test]
    fn pulsfolge_in_musik() {
        // Musik allein: kein Piepton (Obertöne der Noten haben ihren Grundton darunter)
        for saat in [0x1234_5678_9abc_def1, 0x0bad_cafe_f00d_1234, 0x7777_1111_3333_5555] {
            let e = ereignisse(&profil(&musik(saat)), &TonSchwellen::default());
            assert!(!e.iter().any(|e| matches!(e.art, TonArt::Piep { .. })), "{saat:x}: {e:?}");
        }
        let m = musik(0x9e37_79b9_7f4a_7c15);
        let e = ereignisse(&profil(&m), &TonSchwellen::default());
        assert!(!e.iter().any(|e| matches!(e.art, TonArt::Piep { .. })), "{e:?}");
        // dazu die Pulsfolge der Dashcam: 5 × 50 ms, alle 0,5 s, 2030 Hz mit Oberton 4060 Hz, ab 10,2 s
        let mut x = m.clone();
        for (i, v) in x.iter_mut().enumerate() {
            let t = i as f32 / RATE as f32;
            let k = (t - 10.2) / 0.5;
            if (0.0..5.0).contains(&k) && (t - 10.2) % 0.5 < 0.05 {
                let w = 2.0 * std::f32::consts::PI * 2030.0 * t;
                *v = (*v * 0.5 + 0.35 * w.sin() + 0.12 * (2.0 * w).sin()).clamp(-1.0, 1.0);
            }
        }
        let p = profil(&x);
        let e = ereignisse(&p, &TonSchwellen::default());
        let piep: Vec<_> = e.iter().filter(|e| matches!(e.art, TonArt::Piep { .. })).collect();
        assert_eq!(piep.len(), 1, "{e:?}");
        assert!((piep[0].t_s - 10.2).abs() <= 0.11, "{e:?}");
        assert!(
            matches!(piep[0].art, TonArt::Piep { anzahl, hz } if anzahl >= 3 && (hz - 2030.0).abs() < 40.0),
            "{e:?}"
        );
    }

    #[test]
    fn hupe_finden_knall_nicht() {
        let p = profil(&fahrt());
        assert_eq!(p.pegel_db.len(), 300);
        assert_eq!(p.spitze_db.len(), 300);
        // nur die Hupe; der Knall ist kein Ereignis
        let e = ereignisse(&p, &TonSchwellen::default());
        assert_eq!(e.len(), 1, "{e:?}");
        assert!((e[0].t_s - 20.0).abs() <= 0.11, "{e:?}");
        assert!(matches!(e[0].art, TonArt::Hupe { dauer_s } if (dauer_s - 0.8).abs() <= 0.21), "{e:?}");
        // Rauschen gilt nicht als tonhaltig
        let max_rauschen = p.tonal[..95].iter().copied().fold(0.0, f32::max);
        assert!(max_rauschen < 0.2, "{max_rauschen}");
        assert!(p.tonal[203] > 0.7, "{}", p.tonal[203]);
    }

    #[test]
    fn stimme_ist_keine_hupe() {
        // wie fahrt(), aber statt der Hupe ein gleitender Ton mit Obertönen (Stimme: 220 → 330 Hz in 0,8 s)
        let mut x = fahrt();
        for (i, v) in x.iter_mut().enumerate() {
            let t = i as f32 / RATE as f32;
            if (20.0..20.8).contains(&t) {
                *v = 0.0;
            }
        }
        let mut phase = 0.0f32;
        let anfang = 20 * RATE as usize;
        for (i, v) in x[anfang..anfang + 4 * RATE as usize / 5].iter_mut().enumerate() {
            let t = i as f32 / RATE as f32;
            let f = 220.0 + 110.0 * t / 0.8;
            phase += 2.0 * std::f32::consts::PI * f / RATE as f32;
            for h in 1..=6 {
                *v += 0.1 / h as f32 * (phase * h as f32).sin();
            }
        }
        let p = profil(&x);
        let e = ereignisse(&p, &TonSchwellen::default());
        assert!(!e.iter().any(|e| matches!(e.art, TonArt::Hupe { .. })), "{e:?}");
        // die Hupe aus fahrt() hält ihre Tonhöhe
        let p = profil(&fahrt());
        assert!(tonhoehe_steht(&p.hz, 201, 207), "{:?}", &p.hz[200..208]);
    }

    /// Fahrgeräusch mit einem Doppelton bei 15 s (2 × `laenge_s`, 0,25 s Abstand). Mit `amplitude` über 1 übersteuert
    /// er wie der Piepton der Dashcam (abgeschnitten bei ±1), leiser ist er wie ein Blinker oder Gong im Auto.
    fn mit_piep(hz: f32, laenge_s: f32, amplitude: f32) -> Vec<f32> {
        let mut x = fahrt();
        for (i, v) in x.iter_mut().enumerate() {
            let t = i as f32 / RATE as f32;
            if (15.0..15.0 + laenge_s).contains(&t) || (15.25 + laenge_s..15.25 + 2.0 * laenge_s).contains(&t) {
                *v = (*v + amplitude * (2.0 * std::f32::consts::PI * hz * t).sin()).clamp(-1.0, 1.0);
            }
        }
        x
    }

    #[test]
    fn piepton_der_dashcam() {
        let p = profil(&mit_piep(2700.0, 0.12, 1.5));
        let e = ereignisse(&p, &TonSchwellen::default());
        let piep: Vec<_> = e.iter().filter(|e| matches!(e.art, TonArt::Piep { .. })).collect();
        assert_eq!(piep.len(), 1, "{e:?}");
        assert!((piep[0].t_s - 15.0).abs() <= 0.11, "{e:?}");
        assert!(matches!(piep[0].art, TonArt::Piep { anzahl: 2, hz } if (hz - 2700.0).abs() < 50.0), "{e:?}");
        // die Hupe weiter gefunden
        assert_eq!(e.len(), 2, "{e:?}");
        // derselbe Ton, deutlich hörbar, aber nicht übersteuert (Blinker, Gong): kein Piep
        let p = profil(&mit_piep(2700.0, 0.12, 0.2));
        let e = ereignisse(&p, &TonSchwellen::default());
        assert!(!e.iter().any(|e| matches!(e.art, TonArt::Piep { .. })), "{e:?}");
        // mit großzügiger Schwelle für die Spitze wieder einer
        let s = TonSchwellen { piep_spitze_dbfs: -20.0, ..Default::default() };
        assert!(ereignisse(&p, &s).iter().any(|e| matches!(e.art, TonArt::Piep { anzahl: 2, .. })));
        // ein langer Ton ist kein Piep
        let p = profil(&mit_piep(2700.0, 1.5, 1.5));
        let e = ereignisse(&p, &TonSchwellen::default());
        assert!(!e.iter().any(|e| matches!(e.art, TonArt::Piep { .. })), "{e:?}");
        // drei laute, übersteuerte Stöße (Tür, Anlasser) sind breitbandig und kein Piep
        let mut z = Zufall(0x5555_aaaa_1234_9876);
        let mut x = fahrt();
        for (i, v) in x.iter_mut().enumerate() {
            let t = i as f32 / RATE as f32;
            if (5.0..6.5).contains(&t) && (t - 5.0) % 0.5 < 0.06 {
                *v = (z.naechster() * 1.5).clamp(-1.0, 1.0);
            }
        }
        let e = ereignisse(&profil(&x), &TonSchwellen::default());
        assert!(!e.iter().any(|e| matches!(e.art, TonArt::Piep { .. })), "{e:?}");
        // Hupe und Rauschen sind kein Piep
        let p = profil(&fahrt());
        assert!(!ereignisse(&p, &TonSchwellen::default()).iter().any(|e| matches!(e.art, TonArt::Piep { .. })));
    }

    #[test]
    fn schwellen_wirken() {
        let p = profil(&fahrt());
        // strenger: die Hupe muss länger dauern
        let s = TonSchwellen { hupe_ab_s: 2.0, ..Default::default() };
        assert!(ereignisse(&p, &s).is_empty());
        // Stille: nichts
        let leise = profil(&vec![0.0; 5 * RATE as usize]);
        assert!(ereignisse(&leise, &TonSchwellen::default()).is_empty());
    }

    #[test]
    fn fft_eines_tons() {
        let n = 256;
        let mut re: Vec<f64> = (0..n).map(|i| (2.0 * std::f64::consts::PI * 8.0 * i as f64 / n as f64).cos()).collect();
        let mut im = vec![0.0; n];
        fft(&mut re, &mut im);
        let betrag = |k: usize| (re[k] * re[k] + im[k] * im[k]).sqrt();
        assert!((betrag(8) - n as f64 / 2.0).abs() < 1e-6);
        assert!(betrag(7) < 1e-6 && betrag(9) < 1e-6);
    }
}
