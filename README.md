# dashcam-core

Gemeinsamer Fachkern für Dashcam-Material, in Rust: Telemetrie aus Herstellerformaten lesen (Tesla-SEI, Novatek …),
GPS-Spuren bereinigen, Kamera-Einblendungen per OCR auswerten, verlustfreie Zuschnitte planen, Dateien zu Aufnahmen
und Fahrten gruppieren. Plattformfrei – nutzbar nativ, als WebAssembly, aus Python und per Kommandozeile.

Hauptnutzer ist der [DashcamPlayer](https://github.com/DasPoseidon/DashcamPlayer). Anforderungen und Planung stehen
dort unter `docs/`.

**Stand:** im Aufbau (Meilenstein M1 – Extraktion).

## Aufbau

| Crate | Inhalt |
|---|---|
| `dc-schnitt` | Zeiten für verlustfreien Zuschnitt („im Zweifel länger“), framecrc-Auswertung, Zeitleiste über mehrere Dateien |
| `dc-heuristik` | Dateinamen: Aufnahme-Schlüssel, Perspektiven, geteilte Dateien, Ortsvermutung; Ortsformat „Straße; Ort“ |
| `dc-io`, `dc-mp4`, `dc-format` | Lesen über Byte-Bereiche, MP4-Boxen, Telemetrie-Leser je Hersteller |
| `dc-spur`, `dc-begleit` | GPS-Spur und ihre Bereinigung; Begleitdatei `.gps.json` |
| `dc-ocr`, `dc-analyse`, `dc-cli` | OCR-Textauswertung, Fahrten/Ereignisse, Kommandozeile |

Verhalten ist über **Testvektoren** in `testvektoren/` festgelegt (JSON: Eingabe → erwartetes Ergebnis).

```bash
cargo test --workspace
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
