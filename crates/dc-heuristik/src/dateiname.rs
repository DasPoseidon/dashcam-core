use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::LazyLock;

/// Perspektive einer Dashcam-Datei.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Rolle {
    Front,
    Heck,
    Innen,
    /// Teleobjektiv – blickt ebenfalls nach vorn.
    Tele,
    /// Seitenkamera links (Tesla: Repeater im Kotflügel, blickt nach hinten).
    Links,
    /// Seitenkamera rechts.
    Rechts,
    /// Tesla: B-Säule links (blickt nach vorn-seitlich).
    SaeuleLinks,
    /// Tesla: B-Säule rechts.
    SaeuleRechts,
}

impl Rolle {
    pub const ALLE: [Rolle; 8] = [
        Rolle::Front,
        Rolle::Heck,
        Rolle::Innen,
        Rolle::Tele,
        Rolle::Links,
        Rolle::Rechts,
        Rolle::SaeuleLinks,
        Rolle::SaeuleRechts,
    ];

    /// Deutscher Bezeichner (wie in Begleitdateien und Gruppenrollen).
    pub fn name(self) -> &'static str {
        match self {
            Rolle::Front => "Front",
            Rolle::Heck => "Heck",
            Rolle::Innen => "Innen",
            Rolle::Tele => "Tele",
            Rolle::Links => "Links",
            Rolle::Rechts => "Rechts",
            Rolle::SaeuleLinks => "Säule links",
            Rolle::SaeuleRechts => "Säule rechts",
        }
    }

    pub fn aus_name(s: &str) -> Option<Rolle> {
        Rolle::ALLE.into_iter().find(|r| r.name().eq_ignore_ascii_case(s.trim()))
    }
}

static ENDUNG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\.[^./\\]+$").unwrap());

/// Dateiname ohne (letzte) Endung.
pub fn basis_name(name: &str) -> &str {
    ENDUNG.find(name).map(|m| &name[..m.start()]).unwrap_or(name)
}

// `\b` in JavaScript-Regex kennt nur ASCII-Wortzeichen – Umlaute gelten dort als Nicht-Wortzeichen. Für gleiche
// Ergebnisse auf allen Plattformen wird das hier mit `(?-u:\b)` nachgebildet.
static STRASSE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?-u:\b)([A-ZÄÖÜ][A-Za-zÄÖÜäöüß]*(?:straße|strasse|weg|allee|platz|ring|damm|gasse|ufer|chaussee))(?-u:\b)",
    )
    .unwrap()
});
static STRASSE_ABK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?-u:\b)([A-ZÄÖÜ][A-Za-zÄÖÜäöüß]+)\s?Str\.?(?-u:\b)").unwrap());
static FERNSTRASSE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?-u:\b)([AB])[\s-]?([0-9]{1,3})(?-u:\b)").unwrap());

/// Versucht, einen Orts-/Straßennamen aus freiem Text (Dateiname, Anmerkung) zu erkennen.
/// Leerer Text, wenn nichts Plausibles gefunden wird.
pub fn ort_vermuten(text: &str) -> String {
    let sauber = text.replace('_', " ");
    if let Some(c) = STRASSE.captures(&sauber) {
        let s = &c[1];
        return match s.strip_suffix("strasse") {
            Some(stamm) => format!("{stamm}straße"),
            None => s.to_owned(),
        };
    }
    if let Some(c) = STRASSE_ABK.captures(&sauber) {
        return format!("{}straße", &c[1]);
    }
    if let Some(c) = FERNSTRASSE.captures(&sauber) {
        return format!("{}{}", &c[1], &c[2]);
    }
    String::new()
}

/// Aufnahme-Schlüssel: 14-stelliger Zeitstempel (JJJJMMTThhmmss) am Namensanfang – mehrere Perspektiven einer
/// Aufnahme teilen ihn (z. B. `2025_1107_183328_34064F.MP4` und `…R.MP4`).
pub fn aufnahme_schluessel(name: &str) -> Option<String> {
    let ziffern: String = basis_name(name).chars().filter(char::is_ascii_digit).collect();
    let ts = ziffern.get(..14)?;
    (ts.starts_with("19") || ts.starts_with("20")).then(|| ts.to_owned())
}

/// Teil einer geteilten Datei: gleicher Basisname mit fortlaufender Nummer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Teil {
    pub basis: String,
    pub nr: u32,
}

static TEIL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(.*[^0-9])[ _.\-]?\(?([0-9]{1,4})\)?$").unwrap());
static TEIL_REST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ _.\-]+$").unwrap());

/// Geteilte Datei (`Fahrt_01`, `Überholer Teil 2`, `Clip (3)`) → Basis und Teilenummer.
/// Dashcam-Namen mit Aufnahme-Schlüssel sind keine Teile (ihre Nummern sind Zähler der Kamera).
pub fn teil_schluessel(name: &str) -> Option<Teil> {
    if aufnahme_schluessel(name).is_some() {
        return None;
    }
    let c = TEIL.captures(basis_name(name))?;
    if c[1].trim().is_empty() {
        return None;
    }
    Some(Teil { basis: TEIL_REST.replace(&c[1], "").to_lowercase(), nr: c[2].parse().ok()? })
}

static TELE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(^|[^a-z])tele([^a-z]|objektiv|$)").unwrap());
static FRONT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"front|vorne").unwrap());
static HECK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"rear|heck|hinten").unwrap());
static INNEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"innen|interior|cabin").unwrap());
static ENDBUCHSTABE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(?:[\s_-]|[0-9])P?([FRABICT])$").unwrap());

/// Perspektive aus dem Dateinamen: per Wort (Front/Heck/Rear/Innen/Tele …) oder – bei Dashcam-Namen mit
/// Zeitstempel – per Endbuchstabe (F/A = Front, R/B = Heck, I/C = Innen, T = Tele; 70mai-Parkmodus mit `P` davor:
/// `…000123PF`).
pub fn erkenne_rolle(name: &str) -> Option<Rolle> {
    let b = basis_name(name);
    let klein = b.to_lowercase();
    if let Some(r) = tesla_rolle(&klein) {
        return Some(r);
    }
    if TELE.is_match(&klein) {
        return Some(Rolle::Tele);
    }
    if FRONT.is_match(&klein) {
        return Some(Rolle::Front);
    }
    if HECK.is_match(&klein) {
        return Some(Rolle::Heck);
    }
    if INNEN.is_match(&klein) {
        return Some(Rolle::Innen);
    }
    if aufnahme_schluessel(name).is_some() {
        let c = ENDBUCHSTABE.captures(b)?;
        return match c[1].to_ascii_uppercase().as_str() {
            "F" | "A" => Some(Rolle::Front),
            "R" | "B" => Some(Rolle::Heck),
            "I" | "C" => Some(Rolle::Innen),
            "T" => Some(Rolle::Tele),
            _ => None,
        };
    }
    None
}

/// Mitglied einer Perspektiven-Gruppe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Perspektive<Id> {
    pub id: Id,
    pub rolle: Rolle,
}

/// Ergebnis von [`cluster`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Cluster<Id> {
    /// Perspektiven derselben Aufnahme (gemeinsamer Zeitstempel + erkannte Rolle), je Gruppe ≥ 2.
    pub perspektiven: Vec<Vec<Perspektive<Id>>>,
    /// Geteilte Dateien, je Gruppe ≥ 2, nach Teilenummer sortiert.
    pub teile: Vec<Vec<(Id, u32)>>,
}

/// Gruppiert Dateien nach Namen: erst Perspektiven einer Aufnahme, dann geteilte Dateien (aus den übrigen).
/// Reihenfolge der Gruppen = erstes Auftreten.
pub fn cluster<Id: Clone + Eq + std::hash::Hash>(dateien: &[(Id, &str)]) -> Cluster<Id> {
    let mut gruppen: Vec<(String, Vec<Perspektive<Id>>)> = Vec::new();
    for (id, name) in dateien {
        let (Some(schluessel), Some(rolle)) = (aufnahme_schluessel(name), erkenne_rolle(name)) else { continue };
        let p = Perspektive { id: id.clone(), rolle };
        match gruppen.iter_mut().find(|(k, _)| *k == schluessel) {
            Some((_, g)) => g.push(p),
            None => gruppen.push((schluessel, vec![p])),
        }
    }
    let perspektiven: Vec<_> = gruppen.into_iter().map(|(_, g)| g).filter(|g| g.len() >= 2).collect();

    let vergeben: HashSet<Id> = perspektiven.iter().flatten().map(|p| p.id.clone()).collect();
    let mut nach_basis: Vec<(String, Vec<(Id, u32)>)> = Vec::new();
    for (id, name) in dateien {
        if vergeben.contains(id) {
            continue;
        }
        let Some(t) = teil_schluessel(name) else { continue };
        match nach_basis.iter_mut().find(|(b, _)| *b == t.basis) {
            Some((_, g)) => g.push((id.clone(), t.nr)),
            None => nach_basis.push((t.basis, vec![(id.clone(), t.nr)])),
        }
    }
    let teile = nach_basis
        .into_iter()
        .map(|(_, mut g)| {
            g.sort_by_key(|(_, nr)| *nr);
            g
        })
        .filter(|g| g.len() >= 2)
        .collect();
    Cluster { perspektiven, teile }
}

/// Gehören diese Dateien sichtbar zu **einer** Aufnahme? Gleicher Aufnahme-Schlüssel, gleicher Basisname mit
/// Teilenummer oder lauter verschiedene Perspektiven im Namen.
pub fn eine_aufnahme(namen: &[&str]) -> bool {
    if namen.len() < 2 {
        return true;
    }
    let schluessel: Option<HashSet<String>> = namen.iter().map(|n| aufnahme_schluessel(n)).collect();
    if schluessel.is_some_and(|s| s.len() == 1) {
        return true;
    }
    let basen: Option<HashSet<String>> = namen.iter().map(|n| teil_schluessel(n).map(|t| t.basis)).collect();
    if basen.is_some_and(|b| b.len() == 1) {
        return true;
    }
    let rollen: Option<Vec<Rolle>> = namen.iter().map(|n| erkenne_rolle(n)).collect();
    rollen.is_some_and(|r| r.iter().collect::<HashSet<_>>().len() == r.len())
}

/// Tesla-Dateinamen enden auf die Kamera: `2026-11-28_17-41-03-front.mp4`, `…-back`, `…-left_repeater`,
/// `…-right_repeater`, `…-left_pillar`, `…-right_pillar`.
fn tesla_rolle(klein: &str) -> Option<Rolle> {
    let (_, kamera) = klein.rsplit_once('-')?;
    Some(match kamera {
        "front" => Rolle::Front,
        "back" => Rolle::Heck,
        "left_repeater" => Rolle::Links,
        "right_repeater" => Rolle::Rechts,
        "left_pillar" => Rolle::SaeuleLinks,
        "right_pillar" => Rolle::SaeuleRechts,
        _ => return None,
    })
}

/// Aufnahmezeit aus dem Aufnahme-Schlüssel als Sekunden seit 1970 – **Ortszeit der Kamera**, als wäre sie UTC
/// (Dashcams kennen meist keine Zeitzone). Für Abstände und Sortierung genügt das.
pub fn aufnahme_zeit(name: &str) -> Option<i64> {
    let k = aufnahme_schluessel(name)?;
    let z = |a: usize, b: usize| k[a..b].parse::<i64>().ok();
    let (j, m, t, h, mi, s) = (z(0, 4)?, z(4, 6)?, z(6, 8)?, z(8, 10)?, z(10, 12)?, z(12, 14)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&t) || h > 23 || mi > 59 || s > 60 {
        return None;
    }
    let (y, mm) = if m <= 2 { (j - 1, m + 9) } else { (j, m - 3) };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + (153 * mm + 2) / 5 + t - 1;
    Some((era * 146_097 + doe - 719_468) * 86_400 + h * 3600 + mi * 60 + s)
}
