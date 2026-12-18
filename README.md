# dashcam-core

Gemeinsamer Fachkern für Dashcam-Material, in Rust: Telemetrie aus Herstellerformaten lesen (Tesla-SEI, Novatek …),
GPS-Spuren bereinigen, Kamera-Einblendungen per OCR auswerten, verlustfreie Zuschnitte planen, Dateien zu Aufnahmen
und Fahrten gruppieren. Plattformfrei – nutzbar nativ, als WebAssembly, aus Python und per Kommandozeile.

Hauptnutzer ist der [DashcamPlayer](https://github.com/DasPoseidon/DashcamPlayer). Anforderungen und Planung stehen
dort unter `docs/`.

**Stand:** im Aufbau (Meilenstein M1 – Extraktion): Tesla- und Novatek-Telemetrie, GPS-Bereinigung, OCR-Textauswertung,
Zuschnittplanung, Gesichert-Erkennung, Fahrten und Ereignisse sind nutzbar.

## Aufbau

| Crate | Inhalt |
|---|---|
| `dc-schnitt` | Zeiten für verlustfreien Zuschnitt („im Zweifel länger“), framecrc-Auswertung, Zeitleiste über mehrere Dateien |
| `dc-heuristik` | Dateinamen: Aufnahme-Schlüssel, Perspektiven, geteilte Dateien, Ortsvermutung; Ortsformat „Straße; Ort“ |
| `dc-io`, `dc-mp4`, `dc-format` | Lesen über Byte-Bereiche, MP4-Boxen, Telemetrie-Leser je Hersteller |
| `dc-spur`, `dc-begleit` | GPS-Spur und ihre Bereinigung; Begleitdatei `.gps.json` |
| `dc-format` | Tesla-SEI (H.264/HEVC), Novatek-GPS (freeGPS), gesichert? und warum (Ordner, Namen, Tesla `event.json`) |
| `dc-ocr` | Tempo und Koordinaten aus OCR-Text von Einblendungen, Abstimmung, Bildaufbereitung |
| `dc-analyse` | Fahrten und Aufnahmelücken, G-Kraft-Spitzen, starkes Bremsen, laute Stellen und Hupen aus dem Ton |
| `dc-tempolimit` | Tempolimits aus OpenStreetMap: `maxspeed` und generische Limits (`DE:rural` …) lesen, der Spur zuordnen, Überschreitungen; mit Feature `netz` Abruf über die Overpass-API je Kartenzelle mit Zwischenspeicher (nur nach Zustimmung) |
| `dc-cli` | Kommandozeile `dashcam` mit JSON-Ausgabe |

Verhalten ist über **Testvektoren** in `testvektoren/` festgelegt (JSON: Eingabe → erwartetes Ergebnis).

```bash
cargo test --workspace
```

## Kommandozeile

```bash
cargo install --path crates/dc-cli          # installiert „dashcam“
dashcam probe clip.mp4                       # Spuren, Dauer, Perspektive, gesichert?, Telemetrie
dashcam extract clip.mp4 --schreiben         # Telemetrie → clip.mp4.gps.json
dashcam spur clip.mp4                        # bereinigte GPS-Spur
dashcam ereignisse clip.mp4                  # gesichert (mit Grund), G-Spitzen, starkes Bremsen
dashcam ordner /media/KARTE                  # alle Dateien, Aufnahmen, Fahrten
dashcam schnitt --in 3.3 --out 7.7 --dauer 10
dashcam ocr "051KM/H N:53·0864 E:8·2193"
```

Testdaten im öffentlichen Repo sind selbst erzeugt oder anonymisiert. Eigene echte Clips zum Abgleich gehören nach
`lokal/` (von Git ignoriert).

## Lizenz

AGPL-3.0-or-later, siehe [LICENSE](LICENSE).

---

**English:** Shared core library for dashcam footage (Rust): reads vendor telemetry (Tesla SEI, Novatek GPS, …),
cleans GPS tracks, parses on-screen overlays via OCR, plans lossless cuts and groups files into recordings and
trips. Usable natively, as WebAssembly, from Python and via CLI. Main consumer:
[DashcamPlayer](https://github.com/DasPoseidon/DashcamPlayer). Licensed AGPL-3.0-or-later.
