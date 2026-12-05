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
