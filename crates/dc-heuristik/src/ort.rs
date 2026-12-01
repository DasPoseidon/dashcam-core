//! Regel „Straße; Ort“: `B64; Paderborn`, `Hauptstraße; Aschaffenburg`, `A3` (nur Straße), `Köln` (nur Ort).

use regex::{Captures, Regex};
use serde::Serialize;
use std::sync::LazyLock;

// Die Vorbilder nutzen Lookaheads (`(?=$|[…])`), die `regex` nicht kennt. Hier wird das folgende Zeichen
// mitgegriffen; das Ende des Treffers bestimmt die jeweils letzte Gruppe.
static NUMMER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|[\s,;(/-])([ABLKE])\s?-?([0-9]{1,4})(?:$|[\s,;)/-])").unwrap());
static NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?:^|[\s,;(/-])([A-ZÄÖÜ][A-Za-zÄÖÜäöüß-]*(?:straße|strasse|weg|allee|platz|ring|damm|gasse|ufer|chaussee))(?:$|[\s,;.)/-])",
    )
    .unwrap()
});
static ABKUERZUNG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|[\s,;(/-])([A-ZÄÖÜ][A-Za-zÄÖÜäöüß-]+)\s?[Ss]tr(\.?)(?:$|[\s,;)/-])").unwrap());
static SCHILD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^\s*([ABLKE])\s?-?([0-9]{1,4})\s*$").unwrap());
static RAND: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[\s,;/-]+|[\s,;/-]+$").unwrap());
static LEER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s{2,}").unwrap());

/// Gefundene Straßenangabe mit Byte-Bereich im Text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Strasse {
    pub strasse: String,
    pub start: usize,
    pub ende: usize,
}

/// Sucht eine Straßenangabe in freiem Text (Nummer vor Name vor Abkürzung).
pub fn finde_strasse(text: &str) -> Option<Strasse> {
    type Norm = fn(&Captures) -> String;
    let regeln: [(&Regex, Norm, usize); 3] = [
        (&NUMMER, |c| format!("{}{}", c[1].to_uppercase(), &c[2]), 2),
        (
            &NAME,
            |c| match c[1].strip_suffix("strasse") {
                Some(stamm) => format!("{stamm}straße"),
                None => c[1].to_owned(),
            },
            1,
        ),
        (&ABKUERZUNG, |c| format!("{}straße", &c[1]), 2),
    ];
    for (re, norm, letzte) in regeln {
        if let Some(c) = re.captures(text) {
            return Some(Strasse { strasse: norm(&c), start: c.get(1)?.start(), ende: c.get(letzte)?.end() });
        }
    }
    None
}

fn saeubern(s: &str) -> Option<String> {
    let t = RAND.replace_all(s, "");
    let t = LEER.replace_all(&t, " ");
    (!t.is_empty()).then(|| t.into_owned())
}

/// Ortsangabe in Straße und Ort zerlegt.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct Ortsangabe {
    pub strasse: Option<String>,
    pub ort: Option<String>,
}

/// `B64; Paderborn` → Straße `B64`, Ort `Paderborn`. Ohne Semikolon wird eine Straßenangabe im Text gesucht.
pub fn zerlegen(angabe: Option<&str>) -> Ortsangabe {
    let s = angabe.unwrap_or("").trim();
    if s.is_empty() {
        return Ortsangabe::default();
    }
    if let Some(i) = s.find(';') {
        return Ortsangabe { strasse: saeubern(&s[..i]), ort: saeubern(s[i + 1..].trim()) };
    }
    match finde_strasse(s) {
        None => Ortsangabe { strasse: None, ort: saeubern(s) },
        Some(f) => {
            Ortsangabe { strasse: Some(f.strasse), ort: saeubern(&format!("{} {}", &s[..f.start], &s[f.ende..])) }
        }
    }
}

/// Straße und Ort → `B64; Paderborn` (fehlende Teile entfallen).
pub fn zusammensetzen(strasse: Option<&str>, ort: Option<&str>) -> String {
    match (strasse.and_then(saeubern), ort.and_then(saeubern)) {
        (Some(s), Some(o)) => format!("{s}; {o}"),
        (Some(s), None) => s,
        (None, Some(o)) => o,
        (None, None) => String::new(),
    }
}

/// Dateiname (ohne Endung) des Straßenschilds: `A 3` → `A3`; `None`, wenn keine Straßennummer.
pub fn schild_name(strasse: Option<&str>) -> Option<String> {
    let c = SCHILD.captures(strasse?)?;
    Some(format!("{}{}", c[1].to_uppercase(), &c[2]))
}
