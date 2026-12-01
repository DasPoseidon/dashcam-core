use crate::r3;
use serde::Serialize;

/// Nachlauf am Ende eines Schnitts mitten im Clip (s).
pub const NACHLAUF_S: f64 = 0.5;
/// Endet der Schnitt höchstens so knapp vor dem Clipende, wird bis zum echten Dateiende kopiert (s). Die von
/// Playern gemeldete Dauer kann kürzer sein als die Datei.
pub const ENDE_TOLERANZ_S: f64 = 1.0;
/// Container ohne Index (TS, M2TS, MPG …): Beim Suchen landet ffmpeg auf dem Schlüsselbild *nach* dem Ziel –
/// deshalb so viel früher suchen (s). MP4/MOV/MKV landen ohnehin auf dem Schlüsselbild davor.
pub const VORLAUF_OHNE_INDEX_S: f64 = 3.0;
/// Wie weit vor dem gewünschten Ende ein Ergebnis enden darf, ohne als zu kurz zu gelten – Schnitt mitten im Clip
/// (eine Bildlänge) bzw. bis zum Clipende (großzügig, gemeldete Dauern weichen ab).
pub const FEHLT_TOLERANZ_S: f64 = 0.15;
pub const FEHLT_TOLERANZ_ENDE_S: f64 = 2.0;

const OHNE_INDEX: &[&str] = &["ts", "m2ts", "mts", "mpg", "mpeg", "vob", "flv", "m2t"];

/// Hat ein Container dieser Endung keinen Index (Suchen landet hinter dem Ziel)?
pub fn ohne_index(ext: &str) -> bool {
    let e = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    OHNE_INDEX.contains(&e.as_str())
}

/// Suchposition und Länge für einen verlustfreien Schnitt.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct SchnittZeiten {
    /// Suchposition in s (0 = ohne Suche, ab Dateianfang).
    pub ss: f64,
    /// Länge in s; `None` = bis zum Dateiende kopieren.
    pub t: Option<f64>,
}

/// Zeiten für den Schnitt `[in_s, out_s]` einer Quelle mit Dauer `dauer_s` (falls bekannt) und Endung `ext`.
pub fn schnitt_zeiten(in_s: f64, out_s: f64, dauer_s: Option<f64>, ext: &str) -> SchnittZeiten {
    let vorlauf = if ohne_index(ext) { VORLAUF_OHNE_INDEX_S } else { 0.0 };
    let start = endlich(in_s).max(0.0);
    let ss = if start <= 0.05 { 0.0 } else { (start - vorlauf).max(0.0) };
    let dauer = dauer_s.map(endlich).unwrap_or(0.0);
    let bis_ende = dauer > 0.0 && out_s >= dauer - ENDE_TOLERANZ_S;
    let t = if bis_ende { None } else { Some(r3((endlich(out_s) - ss + NACHLAUF_S).max(0.05))) };
    SchnittZeiten { ss: r3(ss), t }
}

fn endlich(x: f64) -> f64 {
    if x.is_finite() { x } else { 0.0 }
}

/// ffmpeg-Argumente vor und nach `-i` für [`schnitt_zeiten`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SchnittArgs {
    pub vor: Vec<String>,
    pub nach: Vec<String>,
}

pub fn schnitt_args(in_s: f64, out_s: f64, dauer_s: Option<f64>, ext: &str) -> SchnittArgs {
    let z = schnitt_zeiten(in_s, out_s, dauer_s, ext);
    SchnittArgs {
        vor: if z.ss > 0.0 { vec!["-ss".into(), zahl(z.ss)] } else { vec![] },
        nach: z.t.map(|t| vec!["-t".into(), zahl(t)]).unwrap_or_default(),
    }
}

/// Zahl wie `String(x)` in JavaScript für die hier vorkommenden Werte (keine unnötigen Nachkommastellen).
fn zahl(x: f64) -> String {
    let s = format!("{x}");
    s.strip_suffix(".0").map(str::to_owned).unwrap_or(s)
}

/// Ein Ergebnis, das vor dem gewünschten Ende aufhört.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Fehlt {
    /// Wo das Ergebnis im Original endet (s).
    pub bis: f64,
    /// Wo es enden müsste (s).
    pub soll: f64,
}

/// Reicht ein Schnitt bis zum gewünschten Ende? ffmpeg meldet **keinen** Fehler, wenn die Quelle nicht vollständig
/// lesbar ist (noch nicht ganz aus einem Cloud-Speicher geladen, über USB vom Handy, beschädigt) – es liefert dann
/// einfach ein kürzeres Video.
///
/// `start` = tatsächlicher Schnittbeginn im Original (s), `laenge` = Videolänge des Ergebnisses (s);
/// `laenge = None` heißt „nicht messbar“ → keine Aussage.
pub fn zu_kurz(
    in_s: f64,
    out_s: f64,
    dauer_s: Option<f64>,
    ext: &str,
    start: f64,
    laenge: Option<f64>,
) -> Option<Fehlt> {
    let laenge = laenge.filter(|l| l.is_finite())?;
    let z = schnitt_zeiten(in_s, out_s, dauer_s, ext);
    let bis = r3(endlich(start) + laenge);
    let dauer = dauer_s.map(endlich).unwrap_or(0.0);
    let soll = match z.t {
        None => dauer - FEHLT_TOLERANZ_ENDE_S,
        Some(_) => out_s - FEHLT_TOLERANZ_S,
    };
    (bis < soll).then(|| Fehlt { bis, soll: r3(if z.t.is_none() { dauer } else { out_s }) })
}
