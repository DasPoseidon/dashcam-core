use dc_schnitt::*;
use serde_json::Value;

fn vektoren(name: &str) -> Value {
    let pfad = format!("{}/../../testvektoren/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(&pfad).expect(&pfad)).unwrap()
}

#[test]
fn schnittzeiten_wie_vektoren() {
    for v in vektoren("schnittzeiten_vektoren.json").as_array().unwrap() {
        let z = schnitt_zeiten(
            v["in"].as_f64().unwrap(),
            v["out"].as_f64().unwrap(),
            v["dauer"].as_f64(),
            v["ext"].as_str().unwrap(),
        );
        assert_eq!(z.ss, v["ss"].as_f64().unwrap(), "{}", v["fall"]);
        assert_eq!(z.t, v["t"].as_f64(), "{}", v["fall"]);
    }
}

#[test]
fn framecrc_start_wie_vektoren() {
    for v in vektoren("framecrc_vektoren.json").as_array().unwrap() {
        assert_eq!(start_aus_framecrc(v["ausgabe"].as_str().unwrap()), v["start"].as_f64(), "{}", v["fall"]);
    }
}

#[test]
fn args() {
    let a = schnitt_args(3.3, 7.7, Some(10.0), "mp4");
    assert_eq!(a.vor, ["-ss", "3.3"]);
    assert_eq!(a.nach, ["-t", "4.9"]);
    let b = schnitt_args(0.0, 10.0, Some(10.0), "mp4");
    assert!(b.vor.is_empty() && b.nach.is_empty());
}

#[test]
fn laenge_aus_mehreren_bildern() {
    let a = "#tb 0: 1/15360\n0,  0, 1024, 512, 10, 0x1\n0, 512, 1536, 512, 10, 0x2\n0, 1024, 2048, 512, 10, 0x3";
    // von 1024 bis 2048+512 = 1536 Einheiten = 0,1 s
    assert_eq!(laenge_aus_framecrc(a), Some(0.1));
    assert_eq!(laenge_aus_framecrc("Error opening input"), None);
}

#[test]
fn zu_kurz_meldet_still_gekuerzte_ergebnisse() {
    // Mitte: soll bis 7,7 (Toleranz 0,15) – Ergebnis endet bei 3,3 + 3,0 = 6,3
    assert_eq!(zu_kurz(3.3, 7.7, Some(10.0), "mp4", 3.3, Some(3.0)), Some(Fehlt { bis: 6.3, soll: 7.7 }));
    assert_eq!(zu_kurz(3.3, 7.7, Some(10.0), "mp4", 3.3, Some(4.4)), None);
    // bis zum Ende: großzügig (2 s)
    assert_eq!(zu_kurz(3.3, 10.0, Some(10.0), "mp4", 3.3, Some(5.0)), None);
    assert_eq!(zu_kurz(3.3, 10.0, Some(10.0), "mp4", 3.3, Some(4.0)), Some(Fehlt { bis: 7.3, soll: 10.0 }));
    // nicht messbar → keine Aussage
    assert_eq!(zu_kurz(3.3, 7.7, Some(10.0), "mp4", 3.3, None), None);
}

#[test]
fn sequenz() {
    let d = [60.0, 60.0, 30.0];
    assert_eq!(versatz(&d), [0.0, 60.0, 120.0]);
    assert_eq!(laenge(&d), 150.0);
    assert_eq!(stelle(&d, 60.0), Some(Stelle { datei: 1, lokal: 0.0 }));
    assert_eq!(stelle(&d, 125.5), Some(Stelle { datei: 2, lokal: 5.5 }));
    assert_eq!(stelle(&d, 150.0), None);
    assert_eq!(stelle(&[], 0.0), None);
    let a = ausschnitte(&d, 50.0, 130.0, 0.02);
    assert_eq!(
        a,
        [
            Ausschnitt { datei: 0, in_s: 50.0, out_s: 60.0, ganz: false },
            Ausschnitt { datei: 1, in_s: 0.0, out_s: 60.0, ganz: true },
            Ausschnitt { datei: 2, in_s: 0.0, out_s: 10.0, ganz: false },
        ]
    );
}
