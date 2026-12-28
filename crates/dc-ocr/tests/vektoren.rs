use dc_ocr::*;
use serde_json::Value;

fn v() -> Value {
    let pfad = format!("{}/../../testvektoren/ocr_vektoren.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(pfad).unwrap()).unwrap()
}

fn gleich(a: Option<f64>, b: &Value, was: &str) {
    match (a, b.as_f64()) {
        (None, None) => {}
        (Some(a), Some(b)) => assert!((a - b).abs() < 1e-9, "{was}: {a} ≠ {b}"),
        (a, b) => panic!("{was}: {a:?} ≠ {b:?}"),
    }
}

#[test]
fn texte() {
    for f in v()["texte"].as_array().unwrap() {
        let ein = f["ein"].as_str().unwrap();
        let l = auswerten(ein, &OCR_REGION);
        gleich(l.kmh, &f["kmh"], &format!("kmh in {ein:?}"));
        gleich(l.lat, &f["lat"], &format!("lat in {ein:?}"));
        gleich(l.lon, &f["lon"], &format!("lon in {ein:?}"));
        assert_eq!(l.zeit_s.map(zeit_iso).as_deref(), f["zeit"].as_str(), "zeit in {ein:?}");
    }
}

#[test]
fn abstimmung() {
    for f in v()["abstimmen"].as_array().unwrap() {
        let ein: Vec<Lesung> = serde_json::from_value(f["ein"].clone()).unwrap();
        let soll: Lesung = serde_json::from_value(f["aus"].clone()).unwrap();
        assert_eq!(abstimmen(&ein), soll);
    }
}

#[test]
fn von_hand() {
    for f in v()["koordinaten_lesen"].as_array().unwrap() {
        let ein = f["ein"].as_str().unwrap();
        let soll = f["aus"].as_array().map(|a| (a[0].as_f64().unwrap(), a[1].as_f64().unwrap()));
        assert_eq!(koordinaten_lesen(ein), soll, "{ein:?}");
    }
}

#[test]
fn aufbereitung() {
    let mut px = [250, 250, 250, 255, 10, 10, 10, 255, 230, 180, 20, 255];
    vorbereiten(&mut px, Aufbereitung::Weiss);
    assert_eq!(px, [0, 0, 0, 255, 255, 255, 255, 255, 255, 255, 255, 255]);
    let mut px = [250, 250, 250, 255, 250, 250, 180, 255];
    vorbereiten(&mut px, Aufbereitung::WeissBreit);
    assert_eq!((px[0], px[4]), (0, 255));
    let mut px = [230, 180, 20, 255, 128, 128, 128, 255];
    vorbereiten(&mut px, Aufbereitung::Farbig);
    assert_eq!(&px[..3], [0, 0, 0]);
    assert_eq!(&px[4..7], [255, 255, 255]);
    let mut px = [100, 100, 100, 255, 200, 200, 200, 255];
    vorbereiten(&mut px, Aufbereitung::Grau);
    assert_eq!((px[0], px[4]), (0, 255));
}
