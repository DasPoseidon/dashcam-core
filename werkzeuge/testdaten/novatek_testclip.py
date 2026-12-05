#!/usr/bin/env python3
"""Synthetische Testclips mit Novatek-GPS („freeGPS“-Blöcke), wie sie Viofo und viele andere Kameras schreiben.

Drei Varianten (a119s/a129 laut exiftool, QuickTimeStream.pl; e2 nach einer echten Datei der Kamera):
  * a119s:  Werte ab 0x30 (Stunde, Minute, Sekunde, Jahr−2000, Monat, Tag), 0x48 'A' + 'N'/'S' + 'E'/'W',
            0x4c Breite / 0x50 Länge als float (GGMM.MMMM), 0x54 Tempo in Knoten, 0x58 Kurs.
            Die Blöcke liegen in mdat und sind über einen „gps “-Index in moov verzeichnet.
  * a129:   Werte ab 0x10, 0x28 'A' + Richtungen, 0x2c Breite / 0x30 Länge / 0x34 Tempo / 0x38 Kurs,
            0x3c Beschleunigung (3 × int32 / 256). Ohne Index – ein Leser muss die Datei durchsuchen.
  * e2:     Vantrue E2, Blöcke 0x4000 groß: 0x0c 0xe8, 0x10 Stunde/Minute/Sekunde, 0x1c 'A', 0x20 Breite (double,
            GGMM.MMMM), 0x28 'N'/'S', 0x30 Länge (double), 0x38 'E'/'W', 0x40 Tempo in Knoten, 0x48 Kurs (double),
            0x50 Jahr−2000/Monat/Tag, 0x5c Beschleunigung (3 × int32, Tausendstel g), ab 0x68 „ $GNRMC,…“. Mit Index.
Je 1 Block pro Sekunde, 5 Sekunden; Block 3 ohne GPS-Fix ('V'). Orte und Zeiten erfunden.

Aufruf (braucht ffmpeg mit libx264):  python3 werkzeuge/testdaten/novatek_testclip.py testvektoren
--nur=e2 baut nur diese Clips (die JSON-Datei immer ganz). Mit --mit-index bekommt auch a129 einen Index – nur zur Gegenprobe mit älteren exiftool-Fassungen, die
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


def blockgroesse(variante):
    return 0x4000 if variante == "e2" else BLOCK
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
    if variante == "e2":
        lon = -lon                     # West prüfen
    knoten = 30 + i * 1.5
    beschleunigung = {"a129": [0.25 * i, -0.5, 1.0], "e2": [0.012 * i, 0.98, -0.15]}.get(variante)
    return {"i": i, "fix": i != 3, "zeit": (2026, 3, 14, 9, 26, 50 + i), "lat": lat, "lon": lon,
            "knoten": knoten, "kurs": 80.0 + i, "beschleunigung": beschleunigung}


def nmea(d):
    """RMC-Satz wie hinter den Werten der E2 (nur zur Ähnlichkeit; der Leser nimmt die Zahlen davor)."""
    j, mo, t, h, mi, s = d["zeit"]
    satz = "GNRMC,%02d%02d%02d.000,%s,%09.4f,%s,%010.4f,%s,%.3f,%.2f,%02d%02d%02d,,,A" % (
        h, mi, s, "A" if d["fix"] else "V", ggmm(d["lat"]), "N" if d["lat"] >= 0 else "S", ggmm(d["lon"]),
        "E" if d["lon"] >= 0 else "W", d["knoten"], d["kurs"], t, mo, j - 2000)
    pruef = 0
    for c in satz.encode():
        pruef ^= c
    return (" $%s*%02X\r\n" % (satz, pruef)).encode()


def block(d, variante):
    groesse = blockgroesse(variante)
    b = bytearray(groesse)
    struct.pack_into(">I4s4s", b, 0, groesse, b"free", b"GPS ")
    j, mo, t, h, mi, s = d["zeit"]
    lat_f, lon_f = f32(ggmm(d["lat"])), f32(ggmm(d["lon"]))
    refs = (b"A" if d["fix"] else b"V") + (b"N" if d["lat"] >= 0 else b"S") + (b"E" if d["lon"] >= 0 else b"W")
    if variante == "e2":
        struct.pack_into("<4I", b, 0x0c, 0xe8, h, mi, s)
        b[0x1c:0x1d], b[0x28:0x29], b[0x38:0x39] = refs[0:1], refs[1:2], refs[2:3]
        struct.pack_into("<d", b, 0x20, ggmm(d["lat"]))
        struct.pack_into("<d", b, 0x30, ggmm(d["lon"]))
        struct.pack_into("<2d", b, 0x40, d["knoten"], d["kurs"])
        struct.pack_into("<3I", b, 0x50, j - 2000, mo, t)
        struct.pack_into("<3i", b, 0x5c, *[round(x * 1000) for x in d["beschleunigung"]])
        satz = nmea(d)
        b[0x68:0x68 + len(satz)] = satz
    elif variante == "a119s":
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
    genau = (lambda x: x) if variante == "e2" else f32      # e2 speichert double
    return {"zeit": f"{j:04d}-{mo:02d}-{t:02d}T{h:02d}:{mi:02d}:{s:02d}Z",
            "lat": dez(genau(ggmm(d["lat"])), d["lat"] < 0), "lon": dez(genau(ggmm(d["lon"])), d["lon"] < 0),
            "kmh": genau(d["knoten"]) * 1.852, "kurs": genau(d["kurs"]), "beschleunigung": d["beschleunigung"]}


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
    groesse = blockgroesse(variante)
    bloecke = [block(daten(i, variante), variante) for i in range(SEK)]
    fuell = (-len(vorn)) % groesse                    # bis zur nächsten Blockgrenze auffüllen (bleibt in mdat)
    gps_pos = len(vorn) + fuell
    neu = bytearray(vorn + bytes(fuell) + b"".join(bloecke))
    struct.pack_into(">I", neu, mdat_pos, mdat_groesse + fuell + len(bloecke) * groesse)
    if index:
        eintraege = b"".join(struct.pack(">II", gps_pos + i * groesse, groesse) for i in range(SEK))
        gps_box = struct.pack(">I4sII", 16 + len(eintraege), b"gps ", 0x101, SEK) + eintraege
        moov = struct.pack(">I", len(moov) + len(gps_box)) + moov[4:] + gps_box
    neu += moov
    ziel.write_bytes(bytes(neu))


def main():
    ziel = Path(next((a for a in sys.argv[1:] if not a.startswith("--")), "."))
    alles = {"beschreibung": "Erwartete GPS-Punkte der synthetischen Novatek-Testclips (werkzeuge/testdaten/"
                             "novatek_testclip.py); null = Block ohne GPS-Fix."}
    nur = next((a.split("=", 1)[1].split(",") for a in sys.argv[1:] if a.startswith("--nur=")), None)
    for v in ("a119s", "a129", "e2"):
        if nur is None or v in nur:
            bauen(ziel / f"novatek_{v}.mp4", v, index=(v != "a129" or "--mit-index" in sys.argv))
        alles[v] = [erwartet(daten(i, v), v) for i in range(SEK)]
    (ziel / "novatek_erwartet.json").write_text(json.dumps(alles, indent=1) + "\n")
    print("ok")


if __name__ == "__main__":
    main()
