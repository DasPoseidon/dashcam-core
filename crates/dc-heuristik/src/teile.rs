//! Rollen mit Teilenummer („Heck 2“) und die Verteilung von Clips auf Perspektiven-Spuren.

use crate::dateiname::{Rolle, erkenne_rolle};
use crate::natuerlich::vergleichen;
use regex::Regex;
use serde::Serialize;
use std::sync::LazyLock;

/// Zerlegte Rolle: „Heck 2“ → Basis `heck`, Nummer 2.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RollenTeil {
    /// Kleingeschrieben; leer, wenn unbenannt.
    pub basis: String,
    pub nr: Option<u32>,
}

static ROLLE_NR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(.*?)\s*([0-9]+)$").unwrap());

/// „Heck 2“ → (`heck`, 2); „Front“ → (`front`, –); leer bzw. „#2“ → Basis leer.
pub fn rolle_teilen(rolle: &str) -> RollenTeil {
    let r = rolle.trim();
    let (basis, nr) = match ROLLE_NR.captures(r) {
        Some(c) => (c.get(1).map_or("", |m| m.as_str()).to_owned(), c[2].parse().ok()),
        None => (r.to_owned(), None),
    };
    let basis = basis.trim();
    let basis = if basis == "#" { "" } else { basis };
    RollenTeil { basis: basis.to_lowercase(), nr }
}

const REIHENFOLGE: [&str; 4] = ["front", "heck", "innen", "tele"];

/// Gruppe mit nummerierten Teilen je Perspektive („Front 1“, „Front 2“, „Heck 1“, „Heck 2“) → Abschnitte, die
/// nacheinander laufen; innerhalb eines Abschnitts laufen Perspektiven gleicher Nummer synchron.
/// Ergebnis: Indizes in `rollen`, oder `None`, wenn die Gruppe nicht so benannt ist.
pub fn abschnitte(rollen: &[&str]) -> Option<Vec<Vec<usize>>> {
    if rollen.len() < 3 {
        return None;
    }
    let geteilt: Vec<RollenTeil> = rollen.iter().map(|r| rolle_teilen(r)).collect();
    if geteilt.iter().any(|g| g.basis.is_empty()) {
        return None;
    }
    let mut basen: Vec<&str> = geteilt.iter().map(|g| g.basis.as_str()).collect();
    basen.sort_unstable();
    basen.dedup();
    if basen.len() < 2 {
        return None;
    }
    let mut nummern: Vec<u32> = geteilt.iter().map(|g| g.nr.unwrap_or(1)).collect();
    nummern.sort_unstable();
    nummern.dedup();
    if nummern.len() < 2 {
        return None;
    }
    let rang = |b: &str| REIHENFOLGE.iter().position(|x| *x == b).unwrap_or(REIHENFOLGE.len());
    let aus: Vec<Vec<usize>> = nummern
        .iter()
        .map(|&n| {
            let mut idx: Vec<usize> = (0..geteilt.len()).filter(|&i| geteilt[i].nr.unwrap_or(1) == n).collect();
            idx.sort_by_key(|&i| rang(&geteilt[i].basis)); // stabil: gleiche Basis behält Reihenfolge
            idx
        })
        .collect();
    aus.iter().any(|a| a.len() > 1).then_some(aus)
}

/// Eine Perspektiven-Spur mit Clip-Indizes in Abspielreihenfolge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Spur {
    pub rolle: Rolle,
    pub clips: Vec<usize>,
}

/// Clips (Name, gesetzte Rolle) auf Perspektiven-Spuren verteilen: Rolle aus der gesetzten Gruppenrolle, sonst aus
/// dem Dateinamen, unbekannt → erste Spur. In jeder Spur natürlich nach Dateiname sortiert. Front und Heck gibt es
/// immer (Heck evtl. leer), Innen und Tele nur mit Inhalt.
pub fn spuren_anordnen(clips: &[(&str, Option<&str>)]) -> Vec<Spur> {
    let mut idx: Vec<usize> = (0..clips.len()).collect();
    idx.sort_by(|&a, &b| vergleichen(clips[a].0, clips[b].0));
    let mut spuren: Vec<Spur> = Rolle::ALLE.into_iter().map(|rolle| Spur { rolle, clips: vec![] }).collect();
    for i in idx {
        let (name, gesetzt) = clips[i];
        let basis = gesetzt.map(rolle_teilen).map(|r| r.basis).unwrap_or_default();
        let rolle = Rolle::ALLE
            .into_iter()
            .find(|r| r.name().to_lowercase() == basis)
            .or_else(|| erkenne_rolle(name))
            .unwrap_or(Rolle::Front);
        spuren.iter_mut().find(|s| s.rolle == rolle).expect("alle Rollen angelegt").clips.push(i);
    }
    spuren.into_iter().enumerate().filter(|(i, s)| *i < 2 || !s.clips.is_empty()).map(|(_, s)| s).collect()
}
