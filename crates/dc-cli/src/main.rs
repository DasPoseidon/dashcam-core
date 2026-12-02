//! `dashcam` – Kommandozeile zu dashcam-core. Jede Ausgabe ist JSON (stdout), Fehler stehen auf stderr.

use clap::{Parser, Subcommand};
use dc_analyse::{ereignisse, fahrten};
use dc_begleit::Begleitdatei;
use dc_format::{ereignis, novatek, tesla};
use dc_heuristik::{aufnahme_schluessel, aufnahme_zeit, erkenne_rolle};
use dc_io::Datei;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Parser)]
#[command(name = "dashcam", version, about = "Dashcam-Dateien auswerten (dashcam-core). Ausgabe als JSON.")]
struct Cli {
    #[command(subcommand)]
    befehl: Befehl,
}

#[derive(Subcommand)]
enum Befehl {
    /// Datei untersuchen: Spuren, Dauer, Perspektive, gesichert?, welche Telemetrie.
    Probe { datei: PathBuf },
    /// Telemetrie auslesen → Begleitdatei (.gps.json).
    Extract {
        datei: PathBuf,
        /// Tesla: nur jedes n-te Bild lesen (7 ≈ 5 Punkte je Sekunde).
        #[arg(long, default_value_t = 1)]
        schritt: usize,
        /// Novatek: ohne Index nicht durchsuchen (liest sonst die ganze Datei).
        #[arg(long)]
        ohne_suche: bool,
        /// Neben das Video schreiben (<datei>.gps.json) statt auf stdout.
        #[arg(long)]
        schreiben: bool,
        /// Vorhandene Begleitdatei überschreiben.
        #[arg(long)]
        ueberschreiben: bool,
    },
    /// Bereinigte GPS-Spur aus Video oder Begleitdatei.
    Spur {
        /// Video oder .gps.json
        quelle: PathBuf,
        /// Zuschnitt-Versatz in ms (Spur beginnt dort).
        #[arg(long, default_value_t = 0)]
        trim_ms: i64,
        /// GPS-Versatz in ms (Kamera meldet so viel zu spät).
        #[arg(long, default_value_t = 0)]
        versatz_ms: i64,
    },
    /// Ereignisse: gesichert (mit Grund), G-Kraft-Spitzen, starkes Bremsen.
    Ereignisse {
        datei: PathBuf,
        #[arg(long, default_value_t = 0.4)]
        g_schwelle: f64,
        #[arg(long, default_value_t = 0.45)]
        brems_schwelle: f64,
    },
    /// Ordner durchgehen: Dateien, Aufnahmen (Perspektiven), Fahrten.
    Ordner {
        ordner: PathBuf,
        /// Größte Lücke innerhalb einer Fahrt (s).
        #[arg(long, default_value_t = fahrten::STANDARD_LUECKE_S)]
        luecke_s: f64,
    },
    /// Verlustfreien Zuschnitt planen (Zeiten und ffmpeg-Argumente).
    Schnitt {
        #[arg(long = "in")]
        in_s: f64,
        #[arg(long = "out")]
        out_s: f64,
        #[arg(long)]
        dauer: Option<f64>,
        #[arg(long, default_value = "mp4")]
        ext: String,
    },
    /// OCR-Text einer Einblendung auswerten.
    Ocr { text: String },
    /// Von Hand eingefügte Koordinaten oder Kartenlinks lesen.
    Koordinaten { text: String },
}

type Ergebnis = Result<Value, String>;

fn main() -> ExitCode {
    let cli = Cli::parse();
    let r = match cli.befehl {
        Befehl::Probe { datei } => probe(&datei),
        Befehl::Extract { datei, schritt, ohne_suche, schreiben, ueberschreiben } => {
            extract(&datei, schritt, ohne_suche, schreiben, ueberschreiben)
        }
        Befehl::Spur { quelle, trim_ms, versatz_ms } => spur(&quelle, trim_ms, versatz_ms),
        Befehl::Ereignisse { datei, g_schwelle, brems_schwelle } => ereignisse_cmd(&datei, g_schwelle, brems_schwelle),
        Befehl::Ordner { ordner, luecke_s } => ordner_cmd(&ordner, luecke_s),
        Befehl::Schnitt { in_s, out_s, dauer, ext } => Ok(json!({
            "zeiten": dc_schnitt::schnitt_zeiten(in_s, out_s, dauer, &ext),
            "ffmpeg": dc_schnitt::schnitt_args(in_s, out_s, dauer, &ext),
        })),
        Befehl::Ocr { text } => Ok(json!(dc_ocr::auswerten(&text, &dc_ocr::OCR_REGION))),
        Befehl::Koordinaten { text } => {
            Ok(dc_ocr::koordinaten_lesen(&text).map_or(Value::Null, |(lat, lon)| json!({"lat": lat, "lon": lon})))
        }
    };
    match r {
        Ok(v) => {
            println!("{}", serde_json::to_string_pretty(&v).expect("JSON"));
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("Fehler: {e}");
            ExitCode::FAILURE
        }
    }
}

fn oeffnen(datei: &Path) -> Result<(Datei, dc_mp4::Film), String> {
    let r = Datei::oeffnen(datei).map_err(|e| format!("{}: {e}", datei.display()))?;
    let film = dc_mp4::lesen(&r).map_err(|e| format!("{}: {e}", datei.display()))?;
    Ok((r, film))
}

fn schreibgeschuetzt(datei: &Path) -> bool {
    std::fs::metadata(datei).map(|m| m.permissions().readonly()).unwrap_or(false)
}

fn name(datei: &Path) -> String {
    datei.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn probe(datei: &Path) -> Ergebnis {
    let n = name(datei);
    let einordnung = ereignis::einordnen(datei, schreibgeschuetzt(datei));
    let mut aus = json!({
        "datei": datei, "aufnahme": aufnahme_schluessel(&n), "rolle": erkenne_rolle(&n).map(|r| r.name()),
        "einordnung": einordnung,
    });
    match oeffnen(datei) {
        Err(e) => aus["fehler"] = json!(e),
        Ok((r, film)) => {
            aus["dauer_s"] = json!(film.dauer_s());
            aus["spuren"] = film
                .spuren
                .iter()
                .map(|s| {
                    json!({"art": format!("{:?}", s.art), "codec": s.codec_text(), "breite": s.breite, "hoehe": s.hoehe,
                           "proben": s.proben.len(), "dauer_s": s.dauer_s(),
                           "schluesselbilder": s.schluessel.as_ref().map(Vec::len)})
                })
                .collect();
            let tesla = tesla::telemetrie(&r, &film, tesla::Optionen { max_bilder: Some(40), ..Default::default() })
                .map(|b| !b.is_empty())
                .unwrap_or(false);
            let novatek_index = novatek::index_lesen(&r, &film).ok().flatten().is_some_and(|b| !b.is_empty());
            aus["telemetrie"] = json!({"tesla_sei": tesla, "novatek_index": novatek_index});
        }
    }
    Ok(aus)
}

/// Telemetrie in der Reihenfolge Tesla → Novatek. `None`, wenn nichts gefunden.
fn begleitdatei_aus(datei: &Path, schritt: usize, suchen: bool) -> Result<Option<Begleitdatei>, String> {
    let (r, film) = oeffnen(datei)?;
    let n = Some(name(datei));
    let bilder =
        tesla::telemetrie(&r, &film, tesla::Optionen { schritt, ..Default::default() }).map_err(|e| e.to_string())?;
    if !bilder.is_empty() {
        return Ok(Some(tesla::begleitdatei(&bilder, n)));
    }
    let punkte = novatek::lesen(&r, &film, novatek::Optionen { suchen }).map_err(|e| e.to_string())?;
    if !punkte.is_empty() {
        return Ok(Some(novatek::begleitdatei(&punkte, n)));
    }
    Ok(None)
}

fn extract(datei: &Path, schritt: usize, ohne_suche: bool, schreiben: bool, ueberschreiben: bool) -> Ergebnis {
    let Some(b) = begleitdatei_aus(datei, schritt, !ohne_suche)? else {
        return Err(format!("{}: keine eingebettete Telemetrie gefunden (Tesla-SEI, Novatek)", datei.display()));
    };
    if !schreiben {
        return serde_json::to_value(&b).map_err(|e| e.to_string());
    }
    let ziel = dc_begleit::pfad_fuer(datei);
    if ziel.exists() && !ueberschreiben {
        return Err(format!("{} gibt es schon (--ueberschreiben)", ziel.display()));
    }
    std::fs::write(&ziel, b.schreiben()).map_err(|e| format!("{}: {e}", ziel.display()))?;
    Ok(json!({"geschrieben": ziel, "punkte": b.points.len(), "quelle": b.quelle}))
}

fn spur(quelle: &Path, trim_ms: i64, versatz_ms: i64) -> Ergebnis {
    let b = if quelle.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) {
        let text = std::fs::read_to_string(quelle).map_err(|e| format!("{}: {e}", quelle.display()))?;
        Begleitdatei::lesen(&text).map_err(|e| format!("{}: {e}", quelle.display()))?
    } else {
        begleitdatei_aus(quelle, 1, true)?.ok_or_else(|| format!("{}: keine Telemetrie", quelle.display()))?
    };
    let Some(mut s) = dc_spur::aus_begleitdatei(&b, trim_ms, false) else { return Ok(Value::Null) };
    s.versatz_anwenden(versatz_ms);
    dc_spur::position::im_meer_verwerfen(&mut s);
    dc_spur::position::spruenge_verwerfen(&mut s, 2);
    serde_json::to_value(&s).map_err(|e| e.to_string())
}

fn ereignisse_cmd(datei: &Path, g_schwelle: f64, brems_schwelle: f64) -> Ergebnis {
    let einordnung = ereignis::einordnen(datei, schreibgeschuetzt(datei));
    // Tesla legt je Ereignisordner eine event.json ab
    let tesla_event = datei
        .parent()
        .map(|o| o.join("event.json"))
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| ereignis::tesla_event_lesen(&t));
    let (r, film) = oeffnen(datei)?;
    let mut liste = Vec::new();
    let bilder = tesla::telemetrie(&r, &film, tesla::Optionen::default()).map_err(|e| e.to_string())?;
    if !bilder.is_empty() {
        let g: Vec<(f64, [f64; 3])> = bilder.iter().map(|b| (b.zeit_s, b.daten.beschleunigung)).collect();
        liste.extend(ereignisse::g_spitzen(&g, g_schwelle));
        let v: Vec<(f64, f64)> = bilder.iter().map(|b| (b.zeit_s, b.daten.tempo_kmh())).collect();
        liste.extend(ereignisse::starkes_bremsen(&v, brems_schwelle, 1.0));
    } else {
        let p = novatek::lesen(&r, &film, novatek::Optionen::default()).map_err(|e| e.to_string())?;
        if let Some(erster) = p.first() {
            let t0 = zeit_s(&erster.zeit);
            let v: Vec<(f64, f64)> = p.iter().map(|x| (zeit_s(&x.zeit) - t0, x.kmh)).collect();
            liste.extend(ereignisse::starkes_bremsen(&v, brems_schwelle, 1.0));
        }
    }
    liste.sort_by(|a, b| a.t_s.total_cmp(&b.t_s));
    Ok(json!({"einordnung": einordnung, "tesla_event": tesla_event, "ereignisse": liste}))
}

fn zeit_s(z: &novatek::Zeit) -> f64 {
    f64::from(z.stunde * 3600 + z.minute * 60 + z.sekunde) + f64::from(z.tag) * 86_400.0
}

fn ist_video(p: &Path) -> bool {
    p.extension().is_some_and(|e| {
        matches!(
            e.to_string_lossy().to_lowercase().as_str(),
            "mp4" | "mov" | "m4v" | "ts" | "mts" | "m2ts" | "mkv" | "avi"
        )
    })
}

fn dateien(ordner: &Path, aus: &mut Vec<PathBuf>) -> Result<(), String> {
    let mut eintraege: Vec<_> = std::fs::read_dir(ordner)
        .map_err(|e| format!("{}: {e}", ordner.display()))?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .collect();
    eintraege.sort();
    for p in eintraege {
        if p.is_dir() {
            dateien(&p, aus)?;
        } else if ist_video(&p) {
            aus.push(p);
        }
    }
    Ok(())
}

fn ordner_cmd(ordner: &Path, luecke_s: f64) -> Ergebnis {
    let mut liste = Vec::new();
    dateien(ordner, &mut liste)?;
    let mut infos = Vec::new();
    let mut clips = Vec::new();
    for (i, p) in liste.iter().enumerate() {
        let n = name(p);
        let dauer = Datei::oeffnen(p).ok().and_then(|r| dc_mp4::lesen(&r).ok()).map(|f| f.dauer_s());
        let start = aufnahme_zeit(&n);
        if let (Some(s), Some(d)) = (start, dauer) {
            clips.push(fahrten::Clip { id: i, start_s: s as f64, dauer_s: d });
        }
        infos.push(json!({
            "datei": p.strip_prefix(ordner).unwrap_or(p), "aufnahme": aufnahme_schluessel(&n),
            "rolle": erkenne_rolle(&n).map(|r| r.name()), "dauer_s": dauer,
            "einordnung": ereignis::einordnen(p, schreibgeschuetzt(p)),
        }));
    }
    let namen: Vec<(usize, String)> = liste.iter().enumerate().map(|(i, p)| (i, name(p))).collect();
    let refs: Vec<(usize, &str)> = namen.iter().map(|(i, n)| (*i, n.as_str())).collect();
    let gruppen = dc_heuristik::cluster(&refs);
    let f = fahrten::bilden(&clips, luecke_s);
    Ok(json!({
        "dateien": infos,
        "aufnahmen": gruppen.perspektiven,
        "teile": gruppen.teile,
        "fahrten": f,
    }))
}
