#!/usr/bin/env python3
"""Synthetische Testclips im Tesla-Dashcam-Format (SEI-Telemetrie je Bild) – H.264 und HEVC.

Format laut github.com/teslamotors/dashcam (dashcam.proto): je Bild eine SEI-NAL „user data unregistered“
(Nutzlast-Typ 5), Inhalt 0x42 … 0x42 0x69, dann eine Protobuf-Nachricht SeiMetadata (proto3: Felder mit
Standardwert fehlen), dann das RBSP-Endbyte 0x80.

Simulierte Fahrt, 3 s bei 36 Bildern/s – deckt die Sonderfälle ab:
  * Bilder 0–8 ohne GPS-Fix (Breite/Länge fehlen)
  * Blinker links blinkt (Bilder 20–55, je 9 Bilder an/aus), Bremse ab Bild 70, Stillstand ab Bild 90
    (Tempo fehlt dann – proto3 überträgt 0 nicht), Gang P (fehlt) ab Bild 98, Abstandstempomat (TACC) 30–60
  * Bild 50 ohne SEI (verlorene Telemetrie)

Aufruf (braucht ffmpeg mit libx264 und libx265):
    python3 werkzeuge/testdaten/tesla_testclip.py testvektoren
Erzeugt tesla_h264.mp4, tesla_hevc.mp4 und tesla_erwartet.json.
"""
import json
import math
import re
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

FPS, BILDER = 36, 108
START = (51.5, 7.5)      # erfundener Startpunkt


def varint(n):
    o = bytearray()
    while True:
        b, n = n & 0x7F, n >> 7
        o.append(b | (0x80 if n else 0))
        if not n:
            return bytes(o)


def feld(nr, typ, wert):
    k = varint(nr << 3 | typ)
    if typ == 0:
        return k + varint(wert)
    if typ == 5:
        return k + struct.pack("<f", wert)
    if typ == 1:
        return k + struct.pack("<d", wert)
    raise ValueError(typ)


def f32(x):
    return struct.unpack("<f", struct.pack("<f", x))[0]


def bild_daten(i):
    """Telemetrie eines Bildes als dict (wie ein Leser sie nach proto3 sehen soll) oder None (Bild ohne SEI)."""
    if i == 50:
        return None
    t = i / FPS
    if i < 70:
        kmh = 40 + 20 * t                        # beschleunigen
    elif i < 90:
        kmh = max(0.0, (40 + 20 * 70 / FPS) * (90 - i) / 20)   # bremsen bis zum Stand
    else:
        kmh = 0.0
    d = {
        "version": 1,
        "gang": 0 if i >= 98 else 1,
        "bildnr": 5000 + i,
        "tempo_mps": f32(kmh / 3.6),
        "gaspedal": f32(0.0 if i >= 70 else 0.2 + 0.1 * math.sin(i / 7)),
        "lenkwinkel": f32(-12.5 + i * 0.25),
        "blinker_links": 20 <= i <= 55 and (i - 20) // 9 % 2 == 0,
        "blinker_rechts": False,
        "bremse": i >= 70,
        "autopilot": 3 if 30 <= i <= 60 else 0,
        "beschl_x": -2.5 if 70 <= i < 90 else 0.4,
        "beschl_y": 0.05 * math.sin(i / 5),
        "beschl_z": 9.81,
        "lat": None,
        "lon": None,
        "kurs": 30.0 + i * 0.5,
    }
    if i >= 9:
        weg = i * 0.5                            # grob, reicht für Tests
        d["lat"] = START[0] + weg * math.cos(math.radians(d["kurs"])) / 111320
        d["lon"] = START[1] + weg * math.sin(math.radians(d["kurs"])) / (111320 * math.cos(math.radians(START[0])))
    return d


def nachricht(d):
    """proto3: Felder mit Standardwert (0, false) werden weggelassen."""
    teile = [
        (1, 0, d["version"]), (2, 0, d["gang"]), (3, 0, d["bildnr"]), (4, 5, d["tempo_mps"]),
        (5, 5, d["gaspedal"]), (6, 5, d["lenkwinkel"]), (7, 0, int(d["blinker_links"])),
        (8, 0, int(d["blinker_rechts"])), (9, 0, int(d["bremse"])), (10, 0, d["autopilot"]),
        (11, 1, d["lat"] or 0.0), (12, 1, d["lon"] or 0.0), (13, 1, d["kurs"]),
        (14, 1, d["beschl_x"]), (15, 1, d["beschl_y"]), (16, 1, d["beschl_z"]),
    ]
    return b"".join(feld(nr, typ, w) for nr, typ, w in teile if w)


def emulation(b):
    o, z = bytearray(), 0
    for x in b:
        if z >= 2 and x <= 3:
            o.append(3)
            z = 0
        o.append(x)
        z = z + 1 if x == 0 else 0
    return bytes(o)


def sei(d, hevc):
    nutz = b"\x42" * 15 + b"\x69" + nachricht(d)
    groesse = bytearray()
    n = len(nutz)
    while n >= 255:
        groesse.append(255)
        n -= 255
    groesse.append(n)
    kopf = b"\x4e\x01" if hevc else b"\x06"      # HEVC: Prefix-SEI (Typ 39), H.264: SEI (Typ 6)
    return kopf + b"\x05" + bytes(groesse) + emulation(nutz) + b"\x80"


def bauen(ziel: Path, hevc: bool):
    tmp = Path(tempfile.mkdtemp())
    codec = ["libx265", "-x265-params", "log-level=error:keyint=36:bframes=0"] if hevc else ["libx264", "-g", "36", "-bf", "0"]
    roh = tmp / "roh.bit"
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", f"testsrc2=size=160x120:rate={FPS}",
                    "-frames:v", str(BILDER), "-c:v", *codec, "-f", "hevc" if hevc else "h264", str(roh)], check=True)
    daten = roh.read_bytes()
    out, bild = bytearray(), 0
    for t in (t.rstrip(b"\x00") for t in re.split(b"\x00\x00\x01", daten)):
        if not t:
            continue
        vcl = ((t[0] >> 1) & 0x3F) < 32 if hevc else (t[0] & 0x1F) in (1, 5)
        if vcl:
            d = bild_daten(bild)
            if d is not None:
                out += b"\x00\x00\x00\x01" + sei(d, hevc)
            bild += 1
        out += b"\x00\x00\x00\x01" + t
    mit = tmp / "mit_sei.bit"
    mit.write_bytes(out)
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-r", str(FPS), "-f", "hevc" if hevc else "h264", "-i", str(mit),
                    "-c", "copy", *(["-tag:v", "hvc1"] if hevc else []), "-movflags", "+faststart", str(ziel)], check=True)
    assert bild == BILDER, (bild, BILDER)


def main():
    ziel = Path(sys.argv[1] if len(sys.argv) > 1 else ".")
    bauen(ziel / "tesla_h264.mp4", hevc=False)
    bauen(ziel / "tesla_hevc.mp4", hevc=True)
    erwartet = {"beschreibung": "Erwartete Telemetrie der synthetischen Tesla-Testclips (werkzeuge/testdaten/"
                                "tesla_testclip.py). Ein Eintrag je Bild; null = Bild ohne SEI.",
                "fps": FPS, "bilder": [bild_daten(i) for i in range(BILDER)]}
    (ziel / "tesla_erwartet.json").write_text(json.dumps(erwartet, indent=1) + "\n")
    print("ok")


if __name__ == "__main__":
    main()
