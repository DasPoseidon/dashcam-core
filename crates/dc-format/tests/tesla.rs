use dc_format::tesla::{self, Autopilot, Gang, Optionen};
use dc_io::{Datei, Zaehler};
use serde_json::Value;
use std::path::PathBuf;

fn pfad(name: &str) -> PathBuf {
    PathBuf::from(format!("{}/../../testvektoren/{name}", env!("CARGO_MANIFEST_DIR")))
}

fn pruefen(datei: &str) {
    let erwartet: Value = serde_json::from_str(&std::fs::read_to_string(pfad("tesla_erwartet.json")).unwrap()).unwrap();
    let fps = erwartet["fps"].as_f64().unwrap();
    let r = Datei::oeffnen(pfad(datei)).unwrap();
    let film = dc_mp4::lesen(&r).unwrap();
    let bilder = tesla::telemetrie(&r, &film, Optionen::default()).unwrap();
    let soll: Vec<(usize, &Value)> =
        erwartet["bilder"].as_array().unwrap().iter().enumerate().filter(|(_, v)| !v.is_null()).collect();
    assert_eq!(bilder.len(), soll.len(), "{datei}: Anzahl Bilder mit SEI");
    for (b, (i, v)) in bilder.iter().zip(soll) {
        let d = &b.daten;
        assert_eq!(b.index, i);
        assert!((b.zeit_s - i as f64 / fps).abs() < 1e-3, "{datei} Bild {i}: Zeit {}", b.zeit_s);
        assert_eq!(d.bildnr, v["bildnr"].as_u64().unwrap());
        assert_eq!(d.gang, if v["gang"] == 1 { Gang::Fahren } else { Gang::Parken });
        assert_eq!(d.autopilot, if v["autopilot"] == 3 { Autopilot::Tacc } else { Autopilot::Aus });
        assert_eq!(f64::from(d.tempo_mps), v["tempo_mps"].as_f64().unwrap(), "Bild {i}: Tempo");
        assert_eq!(f64::from(d.lenkwinkel), v["lenkwinkel"].as_f64().unwrap());
        assert_eq!(f64::from(d.gaspedal), v["gaspedal"].as_f64().unwrap());
        assert_eq!(d.blinker_links, v["blinker_links"].as_bool().unwrap(), "Bild {i}: Blinker");
        assert_eq!(d.bremse, v["bremse"].as_bool().unwrap());
        assert_eq!(d.kurs, v["kurs"].as_f64().unwrap());
        assert_eq!(d.lat, v["lat"].as_f64().unwrap_or(0.0));
        assert_eq!(d.lon, v["lon"].as_f64().unwrap_or(0.0));
        assert_eq!(d.beschleunigung[0], v["beschl_x"].as_f64().unwrap());
        assert_eq!(d.beschleunigung[1], v["beschl_y"].as_f64().unwrap());
    }
    // Stillstand: proto3 lässt das Tempo weg → 0 km/h, nicht „unbekannt“
    assert_eq!(bilder.last().unwrap().daten.tempo_kmh(), 0.0);
}

#[test]
fn h264() {
    pruefen("tesla_h264.mp4");
}

#[test]
fn hevc() {
    pruefen("tesla_hevc.mp4");
}

#[test]
fn begleitdatei_punkte() {
    let r = Datei::oeffnen(pfad("tesla_h264.mp4")).unwrap();
    let film = dc_mp4::lesen(&r).unwrap();
    let bilder = tesla::telemetrie(&r, &film, Optionen::default()).unwrap();
    let b = tesla::begleitdatei(&bilder, Some("tesla_h264.mp4".into()));
    // ohne GPS-Fix (Bilder 0–8) keine Punkte; danach höchstens 5 je Sekunde
    let p = &b.points;
    assert_eq!(p[0].time.as_deref(), Some("2000-01-01T00:00:00.250"));
    assert!(p.len() >= 13 && p.len() <= 14, "{}", p.len());
    assert_eq!(p.last().unwrap().speed, Some(0.0));
    assert_eq!(b.zeitbezug.as_deref(), Some("clip"));
}

#[test]
fn nur_jedes_siebte_bild_liest_wenig() {
    let r = Zaehler::neu(Datei::oeffnen(pfad("tesla_h264.mp4")).unwrap());
    let film = dc_mp4::lesen(&r).unwrap();
    let kopf = r.bytes();
    let bilder = tesla::telemetrie(&r, &film, Optionen { schritt: 7, ..Default::default() }).unwrap();
    assert_eq!(bilder.len(), 16);
    assert!(bilder.iter().all(|b| b.index % 7 == 0));
    // 16 Bilder × höchstens 4 KB – weit weniger als die Datei
    assert!(r.bytes() - kopf <= 16 * 4096, "{}", r.bytes() - kopf);
}

#[test]
fn andere_videos_ohne_sei_liefern_nichts() {
    // Die HEVC-Datei als H.264 zu deuten, findet nichts; ein Video ohne Tesla-SEI ebenso.
    let r = Datei::oeffnen(pfad("tesla_h264.mp4")).unwrap();
    let mut film = dc_mp4::lesen(&r).unwrap();
    film.spuren[0].proben.iter_mut().for_each(|p| p.groesse = p.groesse.min(5));
    assert!(tesla::telemetrie(&r, &film, Optionen::default()).unwrap().is_empty());
}

/// Abgleich mit einem lokalen, nicht veröffentlichten Testclip (lokal/tesla_front.mp4 + _punkte.json), falls vorhanden.
#[test]
fn lokal_abgleich() {
    let video = pfad("../lokal/tesla_front.mp4");
    let Ok(text) = std::fs::read_to_string(pfad("../lokal/tesla_front_punkte.json")) else { return };
    let soll: Vec<dc_begleit::Punkt> = serde_json::from_str(&text).unwrap();
    let r = Datei::oeffnen(video).unwrap();
    let film = dc_mp4::lesen(&r).unwrap();
    let ist = tesla::punkte(&tesla::telemetrie(&r, &film, Optionen::default()).unwrap());
    assert_eq!(ist.len(), soll.len());
    for (a, b) in ist.iter().zip(&soll) {
        assert_eq!(a.time, b.time);
        for (x, y) in [(a.lat, b.lat), (a.lon, b.lon), (a.speed, b.speed), (a.track, b.track)] {
            assert!((x.unwrap() - y.unwrap()).abs() < 1e-6, "{x:?} ≠ {y:?}");
        }
    }
}
