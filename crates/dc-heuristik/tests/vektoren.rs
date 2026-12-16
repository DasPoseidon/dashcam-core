use dc_heuristik::ort::{schild_name, zerlegen, zusammensetzen};
use dc_heuristik::teile::{abschnitte, rolle_teilen, spuren_anordnen};
use dc_heuristik::*;
use serde_json::Value;

fn vektoren(name: &str) -> Value {
    let pfad = format!("{}/../../testvektoren/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(&pfad).expect(&pfad)).unwrap()
}

#[test]
fn dateinamen_einzeln() {
    for v in vektoren("dateiname_vektoren.json")["einzel"].as_array().unwrap() {
        let name = v["name"].as_str().unwrap();
        assert_eq!(basis_name(name), v["base"].as_str().unwrap(), "base: {name}");
        assert_eq!(ort_vermuten(basis_name(name)), v["ort"].as_str().unwrap(), "ort: {name}");
        assert_eq!(aufnahme_schluessel(name).as_deref(), v["aufnahme"].as_str(), "aufnahme: {name}");
        let teil = teil_schluessel(name);
        match v["teil"].as_object() {
            None => assert_eq!(teil, None, "teil: {name}"),
            Some(t) => {
                let teil = teil.unwrap_or_else(|| panic!("teil fehlt: {name}"));
                assert_eq!(teil.basis, t["base"].as_str().unwrap(), "teil.base: {name}");
                assert_eq!(u64::from(teil.nr), t["part"].as_u64().unwrap(), "teil.part: {name}");
            }
        }
        assert_eq!(erkenne_rolle(name).map(Rolle::name).unwrap_or(""), v["rolle"].as_str().unwrap(), "rolle: {name}");
    }
}

#[test]
fn dateinamen_gruppen() {
    for g in vektoren("dateiname_vektoren.json")["gruppen"].as_array().unwrap() {
        let items: Vec<(u64, &str)> = g["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| (i["id"].as_u64().unwrap(), i["name"].as_str().unwrap()))
            .collect();
        let c = cluster(&items);
        let erwartet = &g["ergebnis"];
        let p: Vec<Vec<(u64, &str)>> =
            c.perspektiven.iter().map(|g| g.iter().map(|p| (p.id, p.rolle.name())).collect()).collect();
        let pe: Vec<Vec<(u64, &str)>> = erwartet["perspectives"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| {
                g.as_array().unwrap().iter().map(|p| (p["id"].as_u64().unwrap(), p["role"].as_str().unwrap())).collect()
            })
            .collect();
        assert_eq!(p, pe);
        let t: Vec<Vec<(u64, u64)>> =
            c.teile.iter().map(|g| g.iter().map(|(id, nr)| (*id, u64::from(*nr))).collect()).collect();
        let te: Vec<Vec<(u64, u64)>> = erwartet["splits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| {
                g.as_array().unwrap().iter().map(|p| (p["id"].as_u64().unwrap(), p["part"].as_u64().unwrap())).collect()
            })
            .collect();
        assert_eq!(t, te);
    }
}

#[test]
fn ort_zerlegen_zusammensetzen_schild() {
    let v = vektoren("ort_vektoren.json");
    for f in v["split"].as_array().unwrap() {
        let o = zerlegen(f["ein"].as_str());
        assert_eq!(o.strasse.as_deref(), f["strasse"].as_str(), "strasse: {}", f["ein"]);
        assert_eq!(o.ort.as_deref(), f["ort"].as_str(), "ort: {}", f["ein"]);
    }
    for f in v["join"].as_array().unwrap() {
        assert_eq!(zusammensetzen(f["strasse"].as_str(), f["ort"].as_str()), f["aus"].as_str().unwrap());
    }
    for f in v["schild"].as_array().unwrap() {
        assert_eq!(schild_name(f["strasse"].as_str()).as_deref(), f["datei"].as_str(), "{}", f["strasse"]);
    }
}

#[test]
fn eine_aufnahme_erkennen() {
    assert!(eine_aufnahme(&["2025_1107_183328_0001F.MP4", "2025_1107_183328_0001R.MP4"]));
    assert!(eine_aufnahme(&["Fahrt_01.mp4", "Fahrt_02.mp4"]));
    assert!(eine_aufnahme(&["front.mp4", "heck.mp4"]));
    assert!(!eine_aufnahme(&["A.mp4", "B.mp4"]));
    assert!(!eine_aufnahme(&["front.mp4", "vorne.mp4"]));
}

#[test]
fn rollen_und_abschnitte() {
    assert_eq!(rolle_teilen("Heck 2").basis, "heck");
    assert_eq!(rolle_teilen("Heck 2").nr, Some(2));
    assert_eq!(rolle_teilen("Front").nr, None);
    assert_eq!(rolle_teilen("#2").basis, "");
    assert_eq!(abschnitte(&["Heck 1", "Front 1", "Front 2", "Heck 2"]), Some(vec![vec![1, 0], vec![2, 3]]));
    assert_eq!(abschnitte(&["Front", "Heck"]), None);
    assert_eq!(abschnitte(&["Front 1", "Front 2", "Front 3"]), None);
}

#[test]
fn spuren() {
    let s = spuren_anordnen(&[
        ("2026_0101_120100_0002F.MP4", None),
        ("2026_0101_120000_0001R.MP4", None),
        ("2026_0101_120000_0001F.MP4", None),
        ("innen.mp4", None),
        ("unbekannt.mp4", Some("Heck 2")),
    ]);
    let r: Vec<(&str, Vec<usize>)> = s.iter().map(|s| (s.rolle.name(), s.clips.clone())).collect();
    assert_eq!(r, [("Front", vec![2, 0]), ("Heck", vec![1, 4]), ("Innen", vec![3])]);
}

#[test]
fn natuerliche_sortierung() {
    use dc_heuristik::natuerlich::vergleichen;
    let mut n = vec!["Fahrt_10.mp4", "fahrt_2.mp4", "Fahrt_1.mp4", "Ölspur.mp4", "Ampel.mp4"];
    n.sort_by(|a, b| vergleichen(a, b));
    assert_eq!(n, ["Ampel.mp4", "Fahrt_1.mp4", "fahrt_2.mp4", "Fahrt_10.mp4", "Ölspur.mp4"]);
}

#[test]
fn parkmodus_perspektive() {
    // Viofo: normale Aufnahmen auf F/R, Parkaufnahmen auf PF/PR; 70mai wie gehabt
    for (n, r) in [
        ("2026_1130_221503_0244F.MP4", Rolle::Front),
        ("2026_1130_221503_0244PF.MP4", Rolle::Front),
        ("2026_1130_221503_0244PR.MP4", Rolle::Heck),
        ("NO20260927-091012-000625F.MP4", Rolle::Front),
        ("NO20260927-091012-000625R.MP4", Rolle::Heck),
    ] {
        assert_eq!(erkenne_rolle(n), Some(r), "{n}");
    }
}

#[test]
fn tesla_kameras_und_zeit() {
    for (n, r) in [
        ("2026-11-28_17-41-03-front.mp4", Rolle::Front),
        ("2026-11-28_17-41-03-back.mp4", Rolle::Heck),
        ("2026-11-28_17-41-03-left_repeater.mp4", Rolle::Links),
        ("2026-11-28_17-41-03-right_repeater.mp4", Rolle::Rechts),
        ("2026-11-28_17-41-03-left_pillar.mp4", Rolle::SaeuleLinks),
        ("2026-11-28_17-41-03-right_pillar.mp4", Rolle::SaeuleRechts),
    ] {
        assert_eq!(erkenne_rolle(n), Some(r), "{n}");
        assert_eq!(aufnahme_schluessel(n).as_deref(), Some("20261128174103"));
    }
    assert_eq!(aufnahme_zeit("2026-11-28_17-41-03-front.mp4"), Some(1_795_887_663));
    assert_eq!(aufnahme_zeit("1870_0101_000000_0001F.MP4"), None); // kein Aufnahme-Schlüssel (nur 19…/20…)
    assert_eq!(aufnahme_zeit("2026_1328_120000_0001F.MP4"), None);
    let c = cluster(&[
        (1, "2026-11-28_17-41-03-front.mp4"),
        (2, "2026-11-28_17-41-03-back.mp4"),
        (3, "2026-11-28_17-41-03-left_repeater.mp4"),
    ]);
    assert_eq!(c.perspektiven.len(), 1);
    assert_eq!(c.perspektiven[0].len(), 3);
}
