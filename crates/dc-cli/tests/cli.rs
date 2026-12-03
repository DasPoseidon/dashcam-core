use serde_json::Value;
use std::process::Command;

fn dashcam(args: &[&str]) -> Value {
    let aus = Command::new(env!("CARGO_BIN_EXE_dashcam")).args(args).output().unwrap();
    assert!(aus.status.success(), "{}", String::from_utf8_lossy(&aus.stderr));
    serde_json::from_slice(&aus.stdout).unwrap()
}

fn tv(name: &str) -> String {
    format!("{}/../../testvektoren/{name}", env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn probe_tesla() {
    let v = dashcam(&["probe", &tv("tesla_h264.mp4")]);
    assert_eq!(v["telemetrie"]["tesla_sei"], true);
    assert_eq!(v["spuren"][0]["codec"], "avc1");
    assert_eq!(v["spuren"][0]["proben"], 108);
}

#[test]
fn extract_und_spur() {
    let b = dashcam(&["extract", &tv("novatek_a119s.mp4")]);
    assert_eq!(b["quelle"], "novatek");
    assert_eq!(b["points"].as_array().unwrap().len(), 4);
    let s = dashcam(&["spur", &tv("tesla_h264.mp4")]);
    assert!(s["punkte"].as_array().unwrap().len() >= 13);
    assert_eq!(s["hinweise"][0]["code"], "TeslaBildgenau");
}

#[test]
fn ereignisse_tesla() {
    let v = dashcam(&["ereignisse", &tv("tesla_h264.mp4")]);
    let e = v["ereignisse"].as_array().unwrap();
    // Synthetischer Clip: Bremsung ab Bild 70 mit -2,5 m/s² in x (≈ 0,3 g Abweichung) und Tempo 63 → 0 km/h in 20 Bildern
    assert!(e.iter().any(|x| x["art"] == "StarkesBremsen"), "{v}");
}

#[test]
fn schnitt_ocr_koordinaten() {
    let v = dashcam(&["schnitt", "--in", "3.3", "--out", "7.7", "--dauer", "10"]);
    assert_eq!(v["ffmpeg"]["vor"], serde_json::json!(["-ss", "3.3"]));
    let o = dashcam(&["ocr", "051KM/H N:53·0864 E:8·2193 VIOFO A139"]);
    assert_eq!(o["kmh"], 51.0);
    let k = dashcam(&["koordinaten", "https://www.openstreetmap.org/#map=17/52.5200/13.4050"]);
    assert_eq!(k["lat"], 52.52);
}

#[test]
fn ordner_fahrten() {
    let tmp = std::env::temp_dir().join(format!("dashcam-cli-{}", std::process::id()));
    let ro = tmp.join("DCIM/Movie/RO");
    std::fs::create_dir_all(&ro).unwrap();
    let movie = tmp.join("DCIM/Movie");
    for (ziel, quelle) in [
        (movie.join("2026_0314_092650_0001F.MP4"), "novatek_a119s.mp4"),
        (movie.join("2026_0314_092650_0001R.MP4"), "novatek_a129.mp4"),
        (ro.join("2026_0314_092656_0002F.MP4"), "novatek_a119s.mp4"),
        (movie.join("2026_0314_100000_0003F.MP4"), "novatek_a119s.mp4"),
    ] {
        std::fs::copy(tv(quelle), ziel).unwrap();
    }
    let v = dashcam(&["ordner", tmp.to_str().unwrap()]);
    std::fs::remove_dir_all(&tmp).ok();
    assert_eq!(v["dateien"].as_array().unwrap().len(), 4);
    assert_eq!(v["aufnahmen"].as_array().unwrap().len(), 1);
    let f = v["fahrten"].as_array().unwrap();
    assert_eq!(f.len(), 2, "{v}");
    assert_eq!(f[0]["clips"].as_array().unwrap().len(), 3);
    // Trenner je nach System: / oder \
    let ro = v["dateien"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["datei"].as_str().unwrap().replace('\\', "/").contains("/RO/"))
        .unwrap();
    assert_eq!(ro["einordnung"]["sicherung"], "Gesichert");
}
