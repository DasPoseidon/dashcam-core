//! Spur: Messpunkte eines Clips auf seiner Zeitachse (ms ab Clipanfang).

use crate::einheit::{self, Einheit};
use crate::geo::{distanz_m, koordinate_gueltig, kurs_grad};
use crate::runden;
use crate::tempo::glaetten;
use dc_begleit::Begleitdatei;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Ein Messpunkt. Zeit relativ zum (ggf. zugeschnittenen) Clip.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Punkt {
    pub t_ms: i64,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub kmh: Option<f64>,
    pub kurs: Option<f64>,
}

impl Punkt {
    pub fn hat_position(&self) -> bool {
        self.lat.is_some() && self.lon.is_some()
    }
}

/// Hinweis zur Entstehung der Spur – als Code, damit die Oberfläche ihn übersetzen kann.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "code")]
pub enum Hinweis {
    /// Einheit des Tempos und woher sie stammt.
    Einheit {
        einheit: Einheit,
        herkunft: EinheitHerkunft,
        datei: Option<Einheit>,
    },
    EinheitVonHand {
        neu: Einheit,
        alt: Einheit,
    },
    VonHandSkaliert {
        faktor: f64,
    },
    VonHandKorrigiert,
    Versatz {
        ms: i64,
    },
    PositionenImMeer {
        anzahl: usize,
    },
    PositionenGesprungen {
        anzahl: usize,
    },
    /// Positionen in Bereichen von Hand verworfen (Tempo bleibt).
    PositionenVonHandVerworfen {
        anzahl: usize,
    },
    /// Tesla: Werte gehören bildgenau zum Bild, kein Kamera-Versatz.
    TeslaBildgenau,
}

/// Woher die Tempo-Einheit stammt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EinheitHerkunft {
    /// Aus den Positionen erkannt (passt die Angabe der Datei nicht, steht sie in `datei`).
    Erkannt,
    LautDatei,
    Standard,
}

/// GPS-Spur eines Clips.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spur {
    /// Herkunft, z. B. `embedded`, `ocr`, `manual`.
    pub quelle: String,
    pub punkte: Vec<Punkt>,
    pub hinweise: Vec<Hinweis>,
    /// Einheit des Roh-Tempos.
    pub einheit: Einheit,
    /// Entfernte einzelne Tempo-Sprünge `(t_ms, km/h)`.
    pub spruenge: Vec<(i64, f64)>,
}

impl Spur {
    pub fn neu(quelle: &str) -> Self {
        Self { quelle: quelle.into(), punkte: vec![], hinweise: vec![], einheit: Einheit::Kmh, spruenge: vec![] }
    }

    pub fn hat_tempo(&self) -> bool {
        self.punkte.iter().filter(|p| p.kmh.is_some()).count() >= 2
    }

    pub fn hat_position(&self) -> bool {
        self.punkte.iter().any(Punkt::hat_position)
    }

    /// Position zur Zeit `t_ms` (linear zwischen den Nachbarn; ohne Zeit: Mitte der Spur).
    pub fn position(&self, t_ms: Option<i64>) -> Option<(f64, f64)> {
        let pos: Vec<&Punkt> = self.punkte.iter().filter(|p| p.hat_position()).collect();
        let (erster, letzter) = (pos.first()?, pos.last()?);
        let t = t_ms.unwrap_or((erster.t_ms + letzter.t_ms) / 2);
        let a = pos.iter().rev().find(|p| p.t_ms <= t).unwrap_or(erster);
        let b = pos.iter().find(|p| p.t_ms >= t).unwrap_or(letzter);
        let (la, lo, lb, ob) = (a.lat?, a.lon?, b.lat?, b.lon?);
        if a.t_ms == b.t_ms {
            return Some((la, lo));
        }
        let f = (t - a.t_ms) as f64 / (b.t_ms - a.t_ms) as f64;
        Some((la + (lb - la) * f, lo + (ob - lo) * f))
    }

    /// GPS-Werte um `ms` nach vorn ziehen (ein bei t+ms gemeldeter Wert gilt für das Bild bei t).
    pub fn versatz_anwenden(&mut self, ms: i64) {
        if ms == 0 {
            return;
        }
        for p in &mut self.punkte {
            p.t_ms -= ms;
        }
        self.hinweise.push(Hinweis::Versatz { ms });
    }

    /// Einzelne Tempo-Sprünge entfernen und in [`Spur::spruenge`] vermerken. → neu entfernte.
    pub fn spruenge_entfernen(&mut self) -> Vec<(i64, f64)> {
        let werte: Vec<Option<f64>> = self.punkte.iter().map(|p| p.kmh).collect();
        let neu: Vec<(i64, f64)> = crate::tempo::sprung_stellen(&werte)
            .into_iter()
            .map(|i| {
                let p = &mut self.punkte[i];
                let alt = p.kmh.take().expect("gültig");
                (p.t_ms, alt)
            })
            .collect();
        self.spruenge.extend(&neu);
        neu
    }
}

/// Sekunden seit 1970 (UTC) aus den Zeitformaten der Begleitdateien: `2026:05:04 17:00:00[.123]` (EXIF) oder
/// `2026-05-04T17:00:00[.123]` (ISO), optional mit `Z`.
pub fn zeit_s(text: &str) -> Option<f64> {
    let t: String = text.trim().replace('Z', "").chars().take(26).collect();
    let (datum, zeit) = t.split_once([' ', 'T'])?;
    let trenner = if datum.contains(':') { ':' } else { '-' };
    let mut d = datum.splitn(3, trenner).map(|x| x.parse::<i64>().ok());
    let (j, m, tag) = (d.next()??, d.next()??, d.next()??);
    let (hms, bruch) = match zeit.split_once('.') {
        Some((a, b)) if !b.is_empty() && b.len() <= 6 && b.bytes().all(|c| c.is_ascii_digit()) => (a, Some(b)),
        Some(_) => return None,
        None => (zeit, None),
    };
    let mut z = hms.splitn(3, ':').map(|x| x.parse::<i64>().ok());
    let (h, mi, s) = (z.next()??, z.next()??, z.next()??);
    if !(1..=12).contains(&m) || !(1..=31).contains(&tag) || h > 23 || mi > 59 || s > 59 {
        return None;
    }
    // Tage seit 1970-01-01 (proleptischer gregorianischer Kalender)
    let (y, mm) = if m <= 2 { (j - 1, m + 9) } else { (j, m - 3) };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * mm + 2) / 5 + tag - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let tage = era * 146_097 + doe - 719_468;
    let bruch = bruch.map_or(0.0, |b| format!("0.{b}").parse::<f64>().unwrap_or(0.0));
    Some((tage * 86_400 + h * 3600 + mi * 60 + s) as f64 + bruch)
}

/// Roh-Punkt: Zeit (s), Breite, Länge, Tempo roh, Kurs.
type Roh = (f64, f64, f64, Option<f64>, Option<f64>);

/// Anfang der Clipzeit in Begleitdateien (`2000-01-01T00:00:00`).
const CLIP_BASIS_S: f64 = 946_684_800.0;

/// Punkte im Format der Begleitdatei → Spur. Ohne Tempo-Angabe bleibt das Tempo leer, außer `aus_positionen`
/// (dann aus dem Abstand zweier Positionen). Die Tempo-Einheit ist km/h, außer die Positionen belegen eindeutig eine
/// andere (die Angabe der Datei allein reicht nicht).
pub fn aus_punkten(
    roh_punkte: &[dc_begleit::Punkt],
    quelle: &str,
    trim_offset_ms: i64,
    aus_positionen: bool,
    zeit_ab_clipanfang: bool,
) -> Option<Spur> {
    let mut roh: Vec<Roh> = roh_punkte
        .iter()
        .enumerate()
        .filter(|(_, p)| koordinate_gueltig(p.lat, p.lon))
        .map(|(i, p)| {
            (p.time.as_deref().and_then(zeit_s).unwrap_or(i as f64), p.lat.unwrap(), p.lon.unwrap(), p.speed, p.track)
        })
        .collect();
    if roh.is_empty() {
        return None;
    }
    let mut refs: Vec<char> = roh_punkte
        .iter()
        .filter_map(|p| p.speed_ref.as_deref()?.trim().chars().next().map(|c| c.to_ascii_uppercase()))
        .collect();
    refs.sort_unstable();
    refs.dedup();
    let mut zeiten: Vec<u64> = roh.iter().map(|r| r.0.to_bits()).collect();
    zeiten.sort_unstable();
    zeiten.dedup();
    if (zeiten.len() as f64) < roh.len() as f64 * 0.8 {
        for (i, r) in roh.iter_mut().enumerate() {
            r.0 = i as f64; // Zeiten unbrauchbar (alle gleich) → Reihenfolge
        }
    }
    let t0 = if zeit_ab_clipanfang { CLIP_BASIS_S } else { roh[0].0 };
    let s = einheit::schaetzen(&roh.iter().map(|r| (r.0, r.1, r.2, r.3)).collect::<Vec<_>>());
    let datei = if refs.len() == 1 { Einheit::aus_speed_ref(&refs[0].to_string()) } else { None };
    let (einheit, faktor, herkunft) = if s.sicher && !(s.einheit == Einheit::Kmh && datei == Some(Einheit::Kmh)) {
        (s.einheit, s.faktor, EinheitHerkunft::Erkannt)
    } else if datei == Some(Einheit::Kmh) {
        (Einheit::Kmh, 1.0, EinheitHerkunft::LautDatei)
    } else {
        (Einheit::Kmh, 1.0, EinheitHerkunft::Standard)
    };
    let mut spur = Spur::neu(quelle);
    spur.einheit = einheit;
    spur.hinweise.push(Hinweis::Einheit { einheit, herkunft, datei: datei.filter(|d| *d != einheit) });
    for i in 0..roh.len() {
        let (t, lat, lon, tempo, kurs) = roh[i];
        let mut kmh = tempo.map(|v| v * faktor);
        if kmh.is_none() && i > 0 && aus_positionen {
            let a = roh[i - 1];
            let dt = t - a.0;
            kmh = (dt > 0.0).then(|| distanz_m(a.1, a.2, lat, lon) / dt * 3.6);
        }
        let kurs = kurs.or_else(|| (i > 0).then(|| kurs_grad(roh[i - 1].1, roh[i - 1].2, lat, lon)));
        let t_ms = ((t - t0) * 1000.0).round_ties_even() as i64 - trim_offset_ms;
        spur.punkte.push(Punkt { t_ms, lat: Some(lat), lon: Some(lon), kmh, kurs });
    }
    let geglaettet = glaetten(&spur.punkte.iter().map(|p| p.kmh).collect::<Vec<_>>(), 3);
    for (p, v) in spur.punkte.iter_mut().zip(geglaettet) {
        p.kmh = v;
    }
    spur.punkte.retain(|p| p.t_ms >= -1000);
    (!spur.punkte.is_empty()).then_some(spur)
}

/// Begleitdatei → Spur. Bei `zeitbezug: clip` (Tesla) gelten die Zeiten ab Anfang der beim Erzeugen vorliegenden
/// Datei; deren Versatz zum Kamera-Original (`clip_offset_ms`) wird vom `trim_offset_ms` abgezogen.
pub fn aus_begleitdatei(d: &Begleitdatei, trim_offset_ms: i64, aus_positionen: bool) -> Option<Spur> {
    let mut punkte = d.points.clone();
    if let Some(r) = &d.speed_ref
        && punkte.iter().all(|p| p.speed_ref.is_none())
    {
        punkte.iter_mut().for_each(|p| p.speed_ref = Some(r.clone()));
    }
    if d.zeitbezug.as_deref() == Some("clip") {
        let mut s = aus_punkten(&punkte, "embedded", trim_offset_ms - d.clip_offset_ms.unwrap_or(0), false, true)?;
        s.hinweise.insert(0, Hinweis::TeslaBildgenau);
        return Some(s);
    }
    aus_punkten(&punkte, "embedded", trim_offset_ms, aus_positionen, false)
}

/// Tempo-Korrektur von Hand. Zeiten in ms im Clip (wie die Spur); `None` als Wert = löschen (Verleser).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Korrektur {
    #[serde(default)]
    pub punkte: BTreeMap<i64, Option<f64>>,
    /// `(von, bis, km/h)` – setzt alle Punkte im Bereich; mit Wert entstehen auch in Lücken Punkte (alle 500 ms).
    #[serde(default)]
    pub bereiche: Vec<(i64, i64, Option<f64>)>,
    /// Einheit des Roh-Tempos von Hand.
    #[serde(default)]
    pub einheit: Option<String>,
    /// Alle Werte damit multiplizieren („der Wert hier ist eigentlich …“).
    #[serde(default)]
    pub faktor: Option<f64>,
    /// Zeitversatz der GPS-Werte zum Bild, wie [`Spur::versatz_anwenden`].
    #[serde(default)]
    pub versatz_ms: Option<i64>,
    /// `(von, bis)` – Positionen in diesen Bereichen verwerfen (falsche Orte); das Tempo bleibt.
    #[serde(default)]
    pub positionen_verwerfen: Vec<(i64, i64)>,
}

impl Korrektur {
    pub fn ist_leer(&self) -> bool {
        self.punkte.is_empty()
            && self.bereiche.is_empty()
            && self.einheit.is_none()
            && self.faktor.is_none()
            && self.versatz_ms.is_none_or(|v| v == 0)
            && self.positionen_verwerfen.is_empty()
    }
}

/// Korrektur auf eine Spur legen. Bereiche mit Wert erzeugen auch ohne Spur Tempo-Punkte (Tacho von Hand).
pub fn korrektur_anwenden(spur: Option<&Spur>, k: &Korrektur) -> Option<Spur> {
    if k.ist_leer() {
        return spur.cloned();
    }
    let mut neu = spur.cloned().unwrap_or_else(|| Spur::neu("manual"));
    if let (Some(alt), Some(e)) = (spur, k.einheit.as_deref().and_then(Einheit::aus_name))
        && e != alt.einheit
    {
        let f = e.faktor() / alt.einheit.faktor();
        neu.punkte.iter_mut().filter_map(|p| p.kmh.as_mut()).for_each(|v| *v = runden(*v * f, 1));
        neu.hinweise.push(Hinweis::EinheitVonHand { neu: e, alt: alt.einheit });
        neu.einheit = e;
    }
    if let Some(f) = k.faktor.filter(|f| (f - 1.0).abs() > 1e-6) {
        neu.punkte.iter_mut().filter_map(|p| p.kmh.as_mut()).for_each(|v| *v = runden(*v * f, 1));
        neu.hinweise.push(Hinweis::VonHandSkaliert { faktor: f });
    }
    for p in &mut neu.punkte {
        if let Some(v) = k.punkte.get(&p.t_ms) {
            p.kmh = *v;
        }
        for &(a, b, v) in &k.bereiche {
            if a <= p.t_ms && p.t_ms <= b {
                p.kmh = v;
            }
        }
    }
    for &(a, b, v) in &k.bereiche {
        let Some(v) = v else { continue };
        let vorhanden: Vec<i64> = neu.punkte.iter().map(|p| p.t_ms).filter(|t| a <= *t && *t <= b).collect();
        let mut t = a;
        while t <= b {
            if !vorhanden.iter().any(|x| (t - x).abs() < 250) {
                neu.punkte.push(Punkt { t_ms: t, kmh: Some(v), ..Default::default() });
            }
            t += 500;
        }
    }
    // Positionen verwerfen und Versatz zuletzt: Bereiche und Punkte beziehen sich auf die Zeiten der Spur
    let mut verworfen = 0;
    for p in &mut neu.punkte {
        if p.hat_position() && k.positionen_verwerfen.iter().any(|&(a, b)| a <= p.t_ms && p.t_ms <= b) {
            p.lat = None;
            p.lon = None;
            p.kurs = None;
            verworfen += 1;
        }
    }
    if verworfen > 0 {
        neu.hinweise.push(Hinweis::PositionenVonHandVerworfen { anzahl: verworfen });
    }
    neu.versatz_anwenden(k.versatz_ms.unwrap_or(0));
    neu.punkte.sort_by_key(|p| p.t_ms);
    neu.hinweise.push(Hinweis::VonHandKorrigiert);
    Some(neu)
}

/// km/h je Punkt aus dem Weg über ±`fenster_ms`/2 – über mehrere Sekunden gemittelt, damit springende Positionen
/// weniger stören. Nur auf Wunsch (Positionen sind oft ungenau). → `{t_ms: km/h}`
pub fn tempo_aus_positionen(punkte: &[Punkt], fenster_ms: i64) -> BTreeMap<i64, f64> {
    let pos: Vec<&Punkt> = punkte.iter().filter(|p| p.hat_position()).collect();
    let mut aus = BTreeMap::new();
    for p in &pos {
        let fenster: Vec<&&Punkt> =
            pos.iter().filter(|q| ((q.t_ms - p.t_ms) as f64).abs() <= fenster_ms as f64 / 2.0).collect();
        let (a, b) = (fenster[0], fenster[fenster.len() - 1]);
        let dt = (b.t_ms - a.t_ms) as f64 / 1000.0;
        if dt < 1.0 {
            continue;
        }
        let weg: f64 = fenster
            .windows(2)
            .map(|w| distanz_m(w[0].lat.unwrap(), w[0].lon.unwrap(), w[1].lat.unwrap(), w[1].lon.unwrap()))
            .sum();
        aus.insert(p.t_ms, (weg / dt * 3.6).round_ties_even());
    }
    aus
}
