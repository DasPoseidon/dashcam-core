//! Auswertungen über mehrere Clips und über die Telemetrie.
//!
//! - [`fahrten`]: Clips zu Fahrten zusammenfassen, Lücken darin erkennen.
//! - [`ereignisse`]: G-Kraft-Spitzen und starkes Bremsen als Kandidaten für „interessante Stellen“.

pub mod ereignisse;
pub mod fahrten;
