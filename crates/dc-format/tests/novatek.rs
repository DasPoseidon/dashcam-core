use dc_format::novatek::{self, Optionen, Variante};
use dc_io::{Datei, Zaehler};
use serde_json::Value;
use std::path::PathBuf;

fn pfad(name: &str) -> PathBuf {
    PathBuf::from(format!("{}/../../testvektoren/{name}", env!("CARGO_MANIFEST_DIR")))
}

fn pruefen(variante: &str, art: Variante) {
    let alle: Value = serde_json::from_str(&std::fs::read_to_string(pfad("novatek_erwartet.json")).unwrap()).unwrap();
    let soll: Vec<&Value> = alle[variante].as_array().unwrap().iter().filter(|v| !v.is_null()).collect();
    let r = Datei::oeffnen(pfad(&format!("novatek_{variante}.mp4"))).unwrap();
    let film = dc_mp4::lesen(&r).unwrap();
    let ist = novatek::lesen(&r, &film, Optionen::default()).unwrap();
    assert_eq!(ist.len(), soll.len(), "{variante}: Anzahl");
    for (p, s) in ist.iter().zip(soll) {
        assert_eq!(p.variante, art);
        assert_eq!(p.zeit.iso(), s["zeit"].as_str().unwrap());
        for (a, b, was) in [
            (p.lat, &s["lat"], "lat"),
            (p.lon, &s["lon"], "lon"),
            (p.kmh, &s["kmh"], "kmh"),
            (p.kurs, &s["kurs"], "kurs"),
        ] {
            assert!((a - b.as_f64().unwrap()).abs() < 1e-9, "{variante} {was}: {a} ≠ {b}");
        }
        let b: Option<Vec<f64>> =
            s["beschleunigung"].as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap()).collect());
        assert_eq!(p.beschleunigung.map(|a| a.to_vec()), b);
    }
}

#[test]
fn a119s_mit_index() {
    pruefen("a119s", Variante::A119s);
}

#[test]
fn a129_ohne_index_durchsuchen() {
    pruefen("a129", Variante::A119v3);
}

#[test]
fn vantrue_e2_mit_index() {
    pruefen("e2", Variante::Vantrue);
}

#[test]
fn mit_index_wird_wenig_gelesen() {
    let r = Zaehler::neu(Datei::oeffnen(pfad("novatek_a119s.mp4")).unwrap());
    let film = dc_mp4::lesen(&r).unwrap();
    let vorher = r.bytes();
    let p = novatek::lesen(&r, &film, Optionen::default()).unwrap();
    assert_eq!(p.len(), 4);
    assert!(r.bytes() - vorher < 5 * 0x100 + 200, "{}", r.bytes() - vorher);
}

#[test]
fn ohne_suchen_ohne_index_nichts() {
    let r = Datei::oeffnen(pfad("novatek_a129.mp4")).unwrap();
    let film = dc_mp4::lesen(&r).unwrap();
    assert!(novatek::lesen(&r, &film, Optionen { suchen: false }).unwrap().is_empty());
}

#[test]
fn begleitdatei_wird_zur_spur() {
    let r = Datei::oeffnen(pfad("novatek_a129.mp4")).unwrap();
    let film = dc_mp4::lesen(&r).unwrap();
    let b = novatek::begleitdatei(&novatek::lesen(&r, &film, Optionen::default()).unwrap(), None);
    assert_eq!(b.points.len(), 4);
    assert_eq!(b.points[0].time.as_deref(), Some("2026-03-14T09:26:50Z"));
    assert!(b.points[0].weitere.contains_key("beschleunigung"));
    let text = b.schreiben();
    assert_eq!(dc_begleit::Begleitdatei::lesen(&text).unwrap(), dc_begleit::Begleitdatei::lesen(&text).unwrap());
}

#[test]
fn tesla_clip_hat_kein_novatek() {
    let r = Datei::oeffnen(pfad("tesla_h264.mp4")).unwrap();
    let film = dc_mp4::lesen(&r).unwrap();
    assert!(novatek::lesen(&r, &film, Optionen::default()).unwrap().is_empty());
}

/// Geschriebene Blöcke lesen sich wie die einer A119 V3 – UTC wie Ortszeit, Süd/West, Tempo und Kurs.
#[test]
fn block_schreiben_und_lesen() {
    use novatek::{NovatekPunkt, Zeit};
    for (ortszeit, lat, lon) in [(false, 48.137_154, 11.576_124), (true, -33.856_784, -70.651_234)] {
        let p = NovatekPunkt {
            zeit: Zeit { jahr: 2026, monat: 12, tag: 16, stunde: 9, minute: 5, sekunde: 7, ortszeit },
            lat,
            lon,
            kmh: 87.5,
            kurs: 271.25,
            beschleunigung: None,
            variante: Variante::A119v3,
        };
        let b = novatek::block_schreiben(&p);
        assert_eq!(b.len(), novatek::BLOCK_GROESSE);
        let q = novatek::block_lesen(&b).expect("lesbar");
        assert_eq!(q.zeit, p.zeit);
        assert_eq!(q.variante, Variante::A119v3);
        // GGMM.MMMM als f32: etwa 1 m genau
        assert!((q.lat - lat).abs() < 2e-5 && (q.lon - lon).abs() < 2e-5, "{q:?}");
        assert!((q.kmh - 87.5).abs() < 0.01 && (q.kurs - 271.25).abs() < 0.01);
        assert_eq!(q.beschleunigung, None);
    }
}

/// Eingebettete Blöcke findet [`novatek::lesen`] über den Index; der Film bleibt lesbar, eine zweite Einbettung wird
/// abgelehnt.
#[test]
fn einbetten_und_wieder_lesen() {
    use novatek::{NovatekPunkt, Zeit};
    let ziel = std::env::temp_dir().join(format!("dc-novatek-einbetten-{}.mp4", std::process::id()));
    std::fs::copy(pfad("tesla_h264.mp4"), &ziel).unwrap();
    let vorher = dc_mp4::lesen(&Datei::oeffnen(&ziel).unwrap()).unwrap();
    let punkte: Vec<NovatekPunkt> = (0..3)
        .map(|i| NovatekPunkt {
            zeit: Zeit { jahr: 2026, monat: 1, tag: 2, stunde: 3, minute: 4, sekunde: 5 + i, ortszeit: true },
            lat: 10.0 + f64::from(i) * 0.001,
            lon: 20.0,
            kmh: 50.0,
            kurs: 90.0,
            beschleunigung: None,
            variante: Variante::A119v3,
        })
        .collect();
    assert_eq!(novatek::einbetten(&ziel, &punkte).unwrap(), 3);
    let r = Datei::oeffnen(&ziel).unwrap();
    let film = dc_mp4::lesen(&r).unwrap();
    assert_eq!(film.dauer_s(), vorher.dauer_s());
    assert_eq!(film.spuren.len(), vorher.spuren.len());
    let ist = novatek::lesen(&r, &film, Optionen { suchen: false }).unwrap();
    assert_eq!(ist.len(), 3, "über den Index");
    // gleich hinter mvhd – exiftool liest den Index sonst nicht
    let kinder = dc_mp4::boxen(&r, film.moov.inhalt, film.moov.ende).unwrap();
    assert!(kinder[0].ist(b"mvhd") && kinder[1].ist(b"gps "));
    assert_eq!(ist[2].zeit.iso(), "2026-01-02T03:04:07");
    assert!((ist[1].lat - 10.001).abs() < 1e-5);
    assert!(novatek::einbetten(&ziel, &punkte).is_err(), "nicht doppelt");
    std::fs::remove_file(&ziel).unwrap();
}
