//! Zuschnitt ohne Neukodierung (`ffmpeg -c copy` bzw. Remux) – Zeiten, Prüfung, Zeitleiste.
//!
//! Grundsatz **„im Zweifel länger“**: Ein verlustfreier Schnitt beginnt am Schlüsselbild vor dem In-Punkt; am Ende
//! kommt ein kleiner Nachlauf dazu. Ein Ergebnis wird nie kürzer als gewünscht – und wenn doch (Quelle nicht
//! vollständig lesbar), meldet [`zu_kurz`] das, statt es still hinzunehmen.

mod framecrc;
mod sequenz;
mod zeiten;

pub use framecrc::{laenge_aus_framecrc, start_aus_framecrc};
pub use sequenz::{Ausschnitt, Stelle, ausschnitte, laenge, stelle, versatz};
pub use zeiten::{
    ENDE_TOLERANZ_S, FEHLT_TOLERANZ_ENDE_S, FEHLT_TOLERANZ_S, Fehlt, NACHLAUF_S, SchnittArgs, SchnittZeiten,
    VORLAUF_OHNE_INDEX_S, ohne_index, schnitt_args, schnitt_zeiten, zu_kurz,
};

/// Rundet auf Millisekunden wie `Math.round(x * 1000) / 1000` in JavaScript (halbe Werte nach oben).
pub(crate) fn r3(x: f64) -> f64 {
    (x * 1000.0 + 0.5).floor() / 1000.0
}
