#!/usr/bin/env python3
"""Synthetische Testclips mit Novatek-GPS („freeGPS“-Blöcke), wie sie Viofo und viele andere Kameras schreiben.

Zwei Varianten (Aufbau laut exiftool, QuickTimeStream.pl):
  * a119s:  Werte ab 0x30 (Stunde, Minute, Sekunde, Jahr−2000, Monat, Tag), 0x48 'A' + 'N'/'S' + 'E'/'W',
            0x4c Breite / 0x50 Länge als float (GGMM.MMMM), 0x54 Tempo in Knoten, 0x58 Kurs.
            Die Blöcke liegen in mdat und sind über einen „gps “-Index in moov verzeichnet.
  * a129:   Werte ab 0x10, 0x28 'A' + Richtungen, 0x2c Breite / 0x30 Länge / 0x34 Tempo / 0x38 Kurs,
            0x3c Beschleunigung (3 × int32 / 256). Ohne Index – ein Leser muss die Datei durchsuchen.
Je 1 Block pro Sekunde, 5 Sekunden; Block 3 ohne GPS-Fix ('V'). Orte und Zeiten erfunden.

Aufruf (braucht ffmpeg mit libx264):  python3 werkzeuge/testdaten/novatek_testclip.py testvektoren
Mit --mit-index bekommt auch a129 einen Index – nur zur Gegenprobe mit älteren exiftool-Fassungen, die
indexlose Blöcke dieses Typs beim Durchsuchen nicht auswerten.
"""
import json
import math
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

BLOCK = 0x8000         # übliche Blockgröße; Kameras legen die Blöcke auf 0x8000-Grenzen
SEK = 5


def f32(x):
    return struct.unpack("<f", struct.pack("<f", x))[0]


def ggmm(grad):
    """Dezimalgrad → GGMM.MMMM (wie Novatek speichert)."""
    g = int(abs(grad))
    return g * 100 + (abs(grad) - g) * 60


def daten(i, variante):
    lat = 50.8 + i * 0.00012 * (1 if variante == "a119s" else -1)
    lon = 7.1 + i * 0.00018
    if variante == "a129":
        lat, lon = -lat, -lon          # Süd/West prüfen
    knoten = 30 + i * 1.5
    return {"i": i, "fix": i != 3, "zeit": (2026, 3, 14, 9, 26, 50 + i), "lat": lat, "lon": lon,
            "knoten": knoten, "kurs": 80.0 + i, "beschleunigung": [0.25 * i, -0.5, 1.0] if variante == "a129" else None}


def block(d, variante):
    b = bytearray(BLOCK)
    struct.pack_into(">I4s4s", b, 0, BLOCK, b"free", b"GPS ")
    j, mo, t, h, mi, s = d["zeit"]
    lat_f, lon_f = f32(ggmm(d["lat"])), f32(ggmm(d["lon"]))
    refs = (b"A" if d["fix"] else b"V") + (b"N" if d["lat"] >= 0 else b"S") + (b"E" if d["lon"] >= 0 else b"W")
    if variante == "a119s":
        struct.pack_into("<6I", b, 0x30, h, mi, s, j - 2000, mo, t)
        b[0x48:0x4b] = refs
        struct.pack_into("<4f", b, 0x4c, lat_f, lon_f, d["knoten"], d["kurs"])
    else:
        struct.pack_into("<6I", b, 0x10, h, mi, s, j - 2000, mo, t)
        b[0x28:0x2b] = refs
        struct.pack_into("<4f", b, 0x2c, lat_f, lon_f, d["knoten"], d["kurs"])
        struct.pack_into("<3i", b, 0x3c, *[round(x * 256) for x in d["beschleunigung"]])
    return bytes(b)


def erwartet(d, variante):
    if not d["fix"]:
        return None

    def dez(v, neg):
        g = int(v / 100)
        x = g + (v - g * 100) / 60
        return -x if neg else x
    j, mo, t, h, mi, s = d["zeit"]
    return {"zeit": f"{j:04d}-{mo:02d}-{t:02d}T{h:02d}:{mi:02d}:{s:02d}Z",
            "lat": dez(f32(ggmm(d["lat"])), d["lat"] < 0), "lon": dez(f32(ggmm(d["lon"])), d["lon"] < 0),
            "kmh": f32(d["knoten"]) * 1.852, "kurs": f32(d["kurs"]), "beschleunigung": d["beschleunigung"]}


def boxen(b):
    pos, aus = 0, []
    while pos + 8 <= len(b):
        groesse, typ = struct.unpack_from(">I4s", b, pos)
        aus.append((typ, pos, groesse))
        pos += groesse
    return aus


def bauen(ziel: Path, variante: str, index: bool):
    tmp = Path(tempfile.mkdtemp()) / "roh.mp4"
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=160x120:rate=10", "-t", str(SEK),
                    "-c:v", "libx264", "-g", "10", "-bf", "0", str(tmp)], check=True)    # moov am Ende
    roh = tmp.read_bytes()
    b = boxen(roh)
    assert [t for t, _, _ in b][-1] == b"moov", b
    _, moov_pos, moov_groesse = b[-1]
    vorn, moov = roh[:moov_pos], roh[moov_pos:moov_pos + moov_groesse]
    # Blöcke ans Ende der Mediendaten (wie Novatek: in mdat, hinter den Bildern); mdat wird größer
    _, mdat_pos, mdat_groesse = next(x for x in b if x[0] == b"mdat")
    assert mdat_pos + mdat_groesse == moov_pos, "mdat muss direkt vor moov liegen"
    bloecke = [block(daten(i, variante), variante) for i in range(SEK)]
    fuell = (-len(vorn)) % BLOCK                      # bis zur nächsten 0x8000-Grenze auffüllen (bleibt in mdat)
    gps_pos = len(vorn) + fuell
    neu = bytearray(vorn + bytes(fuell) + b"".join(bloecke))
    struct.pack_into(">I", neu, mdat_pos, mdat_groesse + fuell + len(bloecke) * BLOCK)
    if index:
        eintraege = b"".join(struct.pack(">II", gps_pos + i * BLOCK, BLOCK) for i in range(SEK))
        gps_box = struct.pack(">I4sII", 16 + len(eintraege), b"gps ", 0x101, SEK) + eintraege
        moov = struct.pack(">I", len(moov) + len(gps_box)) + moov[4:] + gps_box
    neu += moov
    ziel.write_bytes(bytes(neu))


def main():
    ziel = Path(next((a for a in sys.argv[1:] if not a.startswith("--")), "."))
    alles = {"beschreibung": "Erwartete GPS-Punkte der synthetischen Novatek-Testclips (werkzeuge/testdaten/"
                             "novatek_testclip.py); null = Block ohne GPS-Fix."}
    for v in ("a119s", "a129"):
        bauen(ziel / f"novatek_{v}.mp4", v, index=(v == "a119s" or "--mit-index" in sys.argv))
        alles[v] = [erwartet(daten(i, v), v) for i in range(SEK)]
    (ziel / "novatek_erwartet.json").write_text(json.dumps(alles, indent=1) + "\n")
    print("ok")


if __name__ == "__main__":
    main()
