# Testdaten erzeugen

Alle Dateien in `testvektoren/` sind selbst erzeugt oder anonymisiert – keine echten Aufnahmen.

| Skript | Erzeugt | Braucht |
|---|---|---|
| `tesla_testclip.py` | `tesla_h264.mp4`, `tesla_hevc.mp4`, `tesla_erwartet.json` | ffmpeg mit libx264, libx265 |
| `novatek_testclip.py` | `novatek_a119s.mp4`, `novatek_a129.mp4`, `novatek_e2.mp4` (Vantrue E2), `novatek_erwartet.json` | ffmpeg mit libx264 |

```bash
python3 werkzeuge/testdaten/tesla_testclip.py testvektoren
python3 werkzeuge/testdaten/novatek_testclip.py testvektoren
```

Gegenprobe der Novatek-Dateien mit exiftool (Werte siehe `novatek_erwartet.json`):

```bash
exiftool -ee -n -g3 -json -GPSLatitude -GPSLongitude -GPSSpeed -GPSTrack -GPSDateTime testvektoren/novatek_a119s.mp4
```

Ältere exiftool-Fassungen (z. B. 12.76) werten indexlose Blöcke vom Typ A119v3/A129 beim Durchsuchen nicht aus;
`--mit-index` erzeugt dafür eine Prüffassung mit Index.

Eigene echte Clips zum Abgleich gehören nach `lokal/` (von Git ignoriert); Tests, die sie nutzen, überspringen sich
ohne diese Dateien.
