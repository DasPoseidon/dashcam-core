//! Heuristiken rund um Dashcam-Dateien und Ortsangaben.
//!
//! - [`dateiname`]: Aufnahme-Schlüssel (14-stelliger Zeitstempel verbindet die Perspektiven einer Aufnahme),
//!   Perspektive aus dem Namen, geteilte Dateien („Teil 1“, „(2)“, „_03“), Ortsvermutung.
//! - [`ort`]: Regel „Straße; Ort“ – zerlegen, zusammensetzen, Straßenschild.
//! - [`teile`]: Rollen wie „Heck 2“ und Perspektiven-Spuren.
//! - [`natuerlich`]: natürliche Sortierung von Dateinamen.

pub mod dateiname;
pub mod natuerlich;
pub mod ort;
pub mod teile;

pub use dateiname::{
    Cluster, Perspektive, Rolle, Teil, aufnahme_schluessel, aufnahme_zeit, basis_name, cluster, eine_aufnahme,
    erkenne_rolle, ort_vermuten, teil_schluessel,
};
