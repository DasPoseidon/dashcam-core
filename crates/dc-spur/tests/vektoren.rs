use dc_spur::einheit::{Einheit, schaetzen};
use dc_spur::geo::{distanz_m, kurs_grad};
use dc_spur::land::an_land;
use dc_spur::position::spruenge_verwerfen;
use dc_spur::spur::{Korrektur, korrektur_anwenden, tempo_aus_positionen};
use dc_spur::tempo::{ausreisser, extremstellen, glaetten, glaetten_gewichtet, sprung_stellen};
use dc_spur::{Punkt, Spur, aus_punkten};
use serde_json::Value;

fn v() -> Value {
    let pfad = format!("{}/../../testvektoren/spur_vektoren.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(pfad).unwrap()).unwrap()
}

fn opt(x: &Value) -> Option<f64> {
    x.as_f64()
}

fn reihe(x: &Value) -> Vec<Option<f64>> {
    x.as_array().unwrap().iter().map(opt).collect()
}

fn nah(a: Option<f64>, b: Option<f64>, was: &str) {
    match (a, b) {
        (None, None) => {}
        (Some(a), Some(b)) => assert!((a - b).abs() <= 1e-9 * b.abs().max(1.0), "{was}: {a} ≠ {b}"),
        _ => panic!("{was}: {a:?} ≠ {b:?}"),
    }
}

#[test]
fn geometrie() {
    for f in v()["geometrie"].as_array().unwrap() {
        let (a, b) = (&f["a"], &f["b"]);
        let (la1, lo1, la2, lo2) =
            (a[0].as_f64().unwrap(), a[1].as_f64().unwrap(), b[0].as_f64().unwrap(), b[1].as_f64().unwrap());
        nah(Some(distanz_m(la1, lo1, la2, lo2)), opt(&f["distanz_m"]), "distanz");
        nah(Some(kurs_grad(la1, lo1, la2, lo2)), opt(&f["kurs"]), "kurs");
    }
}

#[test]
fn einheit() {
    for f in v()["einheit"].as_array().unwrap() {
        let roh: Vec<(f64, f64, f64, Option<f64>)> = f["roh"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| (r[0].as_f64().unwrap(), r[1].as_f64().unwrap(), r[2].as_f64().unwrap(), r[3].as_f64()))
            .collect();
        let s = schaetzen(&roh);
        assert_eq!(s.einheit, Einheit::aus_name(f["einheit"].as_str().unwrap()).unwrap(), "{}", f["name"]);
        assert_eq!(s.sicher, f["sicher"].as_bool().unwrap(), "{}", f["name"]);
        nah(Some(s.faktor), opt(&f["faktor"]), "faktor");
    }
}

#[test]
fn reihen() {
    for f in v()["reihen"].as_array().unwrap() {
        let w = reihe(&f["werte"]);
        let g = glaetten(&w, 3);
        for (a, b) in g.iter().zip(reihe(&f["glaetten"])) {
            nah(*a, b, "glaetten");
        }
        let soll: Vec<usize> =
            f["extremstellen"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as usize).collect();
        assert_eq!(extremstellen(&w, 4.0, 3), soll, "extremstellen {w:?}");
        let soll: Vec<usize> =
            f["sprung_stellen"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as usize).collect();
        assert_eq!(sprung_stellen(&w), soll, "sprung_stellen {w:?}");
        let soll: Vec<bool> = f["ausreisser"].as_array().unwrap().iter().map(|x| x.as_bool().unwrap()).collect();
        assert_eq!(ausreisser(&w), soll, "ausreisser {w:?}");
    }
}

#[test]
fn tempo_glaetten() {
    for f in v()["tempo_glaetten"].as_array().unwrap() {
        let w = reihe(&f["werte"]);
        let g = glaetten_gewichtet(&w, f["fenster"].as_u64().unwrap() as usize);
        for (a, b) in g.iter().zip(reihe(&f["ergebnis"])) {
            nah(*a, b, "tempo_glaetten");
        }
    }
}

fn punkte_aus(x: &Value) -> Vec<Punkt> {
    x.as_array()
        .unwrap()
        .iter()
        .map(|p| Punkt {
            t_ms: p[0].as_i64().unwrap(),
            lat: p[1].as_f64(),
            lon: p[2].as_f64(),
            kmh: p[3].as_f64(),
            kurs: None,
        })
        .collect()
}

#[test]
fn positionssprung() {
    for f in v()["positionssprung"].as_array().unwrap() {
        let mut s = Spur::neu("embedded");
        s.punkte = punkte_aus(&f["ein"]);
        assert_eq!(spruenge_verwerfen(&mut s, 2), f["verworfen"].as_u64().unwrap() as usize);
        let soll = punkte_aus(&f["aus"]);
        assert_eq!(s.punkte.len(), soll.len());
        for (a, b) in s.punkte.iter().zip(&soll) {
            assert_eq!(a.t_ms, b.t_ms);
            nah(a.lat, b.lat, "lat");
        }
    }
}

#[test]
fn land() {
    for f in v()["an_land"].as_array().unwrap() {
        let (la, lo) = (f["lat"].as_f64().unwrap(), f["lon"].as_f64().unwrap());
        assert_eq!(an_land(la, lo, 3.0), f["an_land"].as_bool().unwrap(), "{la}, {lo}");
    }
}

#[test]
fn aus_begleitpunkten() {
    for f in v()["aus_punkten"].as_array().unwrap() {
        let name = f["name"].as_str().unwrap();
        let punkte: Vec<dc_begleit::Punkt> = serde_json::from_value(f["punkte"].clone()).unwrap();
        let s = aus_punkten(
            &punkte,
            "embedded",
            f["trim_offset_ms"].as_i64().unwrap(),
            f["aus_positionen"].as_bool().unwrap(),
            f["zeit_ab_clipanfang"].as_bool().unwrap(),
        );
        let Some(soll) = f["spur"].as_array() else {
            assert!(s.is_none(), "{name}");
            continue;
        };
        let s = s.unwrap_or_else(|| panic!("{name}: keine Spur"));
        assert_eq!(s.einheit.name(), f["einheit"].as_str().unwrap(), "{name}: Einheit");
        assert_eq!(s.punkte.len(), soll.len(), "{name}: Anzahl");
        for (a, b) in s.punkte.iter().zip(soll) {
            assert_eq!(a.t_ms, b[0].as_i64().unwrap(), "{name}: Zeit");
            nah(a.lat, b[1].as_f64(), name);
            nah(a.lon, b[2].as_f64(), name);
            nah(a.kmh, b[3].as_f64(), &format!("{name}: kmh bei {}", a.t_ms));
            nah(a.kurs, b[4].as_f64(), &format!("{name}: kurs bei {}", a.t_ms));
        }
    }
}

#[test]
fn korrektur() {
    for f in v()["korrektur"].as_array().unwrap() {
        let k: Korrektur = serde_json::from_value(f["korrektur"].clone()).unwrap();
        let mut basis = Spur::neu("ocr");
        basis.punkte =
            (0..10).map(|i| Punkt { t_ms: i * 500, kmh: Some(50.0 + i as f64), ..Default::default() }).collect();
        let neu = korrektur_anwenden(Some(&basis), &k).unwrap();
        let soll = f["aus"].as_array().unwrap();
        assert_eq!(neu.punkte.len(), soll.len(), "{k:?}");
        for (a, b) in neu.punkte.iter().zip(soll) {
            assert_eq!(a.t_ms, b[0].as_i64().unwrap());
            nah(a.kmh, b[1].as_f64(), "kmh");
        }
    }
}

#[test]
fn tempo_aus_pos() {
    let f = &v()["tempo_aus_positionen"];
    let p: Vec<Punkt> = f["punkte"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| Punkt { t_ms: p[0].as_i64().unwrap(), lat: p[1].as_f64(), lon: p[2].as_f64(), ..Default::default() })
        .collect();
    let ist = tempo_aus_positionen(&p, 2000);
    let soll = f["ergebnis"].as_object().unwrap();
    assert_eq!(ist.len(), soll.len());
    for (t, kmh) in soll {
        assert_eq!(ist[&t.parse::<i64>().unwrap()], kmh.as_f64().unwrap());
    }
}

#[test]
fn zeiten_und_position() {
    use dc_spur::spur::zeit_s;
    assert_eq!(zeit_s("2000-01-01T00:00:00"), Some(946_684_800.0));
    assert_eq!(zeit_s("2026:05:04 17:00:01"), Some(zeit_s("2026-05-04T17:00:00.000").unwrap() + 1.0));
    assert_eq!(zeit_s("2026-05-04T17:00:00.5Z"), Some(zeit_s("2026-05-04T17:00:00").unwrap() + 0.5));
    assert_eq!(zeit_s("Unsinn"), None);
    let mut s = Spur::neu("embedded");
    s.punkte = vec![
        Punkt { t_ms: 0, lat: Some(50.0), lon: Some(7.0), ..Default::default() },
        Punkt { t_ms: 1000, lat: Some(51.0), lon: Some(8.0), ..Default::default() },
    ];
    assert_eq!(s.position(Some(500)), Some((50.5, 7.5)));
    assert_eq!(s.position(Some(5000)), Some((51.0, 8.0)));
}

/// Versatz und verworfene Positionen (L-5.6).
#[test]
fn korrektur_versatz_und_positionen() {
    let mut basis = Spur::neu("embedded");
    basis.punkte = (0..6)
        .map(|i| Punkt {
            t_ms: i * 1000,
            lat: Some(51.0),
            lon: Some(7.0 + i as f64 * 1e-4),
            kmh: Some(30.0),
            kurs: None,
        })
        .collect();
    let k = Korrektur { versatz_ms: Some(500), positionen_verwerfen: vec![(2000, 3000)], ..Default::default() };
    assert!(!k.ist_leer());
    let neu = korrektur_anwenden(Some(&basis), &k).unwrap();
    assert_eq!(neu.punkte.iter().map(|p| p.t_ms).collect::<Vec<_>>(), [-500, 500, 1500, 2500, 3500, 4500]);
    let ohne: Vec<i64> = neu.punkte.iter().filter(|p| !p.hat_position()).map(|p| p.t_ms).collect();
    assert_eq!(ohne, [1500, 2500], "Bereich in Zeiten vor dem Versatz");
    assert!(neu.punkte.iter().all(|p| p.kmh == Some(30.0)));
    assert!(neu.hinweise.contains(&dc_spur::spur::Hinweis::PositionenVonHandVerworfen { anzahl: 2 }));
    assert!(neu.hinweise.contains(&dc_spur::spur::Hinweis::Versatz { ms: 500 }));
    assert!(Korrektur { versatz_ms: Some(0), ..Default::default() }.ist_leer());
}
