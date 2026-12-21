#!/usr/bin/env python3
"""Generate original diagnostic skin packages for client interoperability research.

All pixels and audio samples are synthesized deterministically by this
script (no third-party or proprietary assets). Packages are written under
the git-ignored client laboratory root along with a MANIFEST.json containing
SHA-256 hashes for the same-fixture Stable/Lazer comparison required by
docs/research/client/skin-compatibility.md.

Usage: python3 tools/client-lab/scripts/make-skin-fixtures.py [--out DIR]
"""

from __future__ import annotations

import argparse
import hashlib
import io
import json
import math
import struct
import wave
import zipfile
from pathlib import Path

from PIL import Image, ImageDraw

DEFAULT_OUT = Path(__file__).resolve().parent.parent / "work" / "macos" / "skin-fixtures"


def solid(name: str, size: int, rgba: tuple[int, int, int, int] = (0, 0, 0, 0)) -> bytes:
    image = Image.new("RGBA", (size, size), rgba)
    buf = io.BytesIO()
    image.save(buf, format="PNG")
    return buf.getvalue()


def disc(size: int, rgba: tuple[int, int, int, int]) -> bytes:
    image = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    margin = max(2, size // 16)
    draw.ellipse((margin, margin, size - margin, size - margin), fill=rgba)
    buf = io.BytesIO()
    image.save(buf, format="PNG")
    return buf.getvalue()


def transparent_png(size: int = 64) -> bytes:
    return solid("transparent", size, (0, 0, 0, 0))


def sine_wav(freq: float, duration_ms: int = 100, rate: int = 8000) -> bytes:
    samples = int(rate * duration_ms / 1000)
    buf = io.BytesIO()
    with wave.open(buf, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(rate)
        frames = bytearray()
        for i in range(samples):
            value = int(12000 * math.sin(2 * math.pi * freq * i / rate))
            frames += struct.pack("<h", value)
        w.writeframes(frames)
    return buf.getvalue()


def write_fixture(root: Path, name: str, description: str, files: dict[str, bytes]) -> dict:
    folder = root / name
    folder.mkdir(parents=True, exist_ok=True)
    provenance = (
        f"{name}: {description}\n"
        "All images/audio in this package were synthesized deterministically by\n"
        "tools/client-lab/scripts/make-skin-fixtures.py. No third-party, extracted\n"
        "or proprietary assets are included.\n"
    ).encode()
    all_files = {**files, "PROVENANCE.txt": provenance}
    for rel, data in sorted(all_files.items()):
        target = folder / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
    archive = root / f"{name}.osk"
    with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as z:
        for rel, data in sorted(all_files.items()):
            info = zipfile.ZipInfo(rel, date_time=(2026, 1, 1, 0, 0, 0))
            info.external_attr = 0o644 << 16
            z.writestr(info, data)
    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    return {
        "name": name,
        "description": description,
        "archive": archive.name,
        "sha256": digest,
        "files": {rel: hashlib.sha256(data).hexdigest() for rel, data in sorted(all_files.items())},
    }


def base_visual(cursor_color: tuple[int, int, int, int], hit_color: tuple[int, int, int, int]) -> dict[str, bytes]:
    return {
        "cursor.png": solid("cursor", 32, cursor_color),
        "hitcircle.png": disc(128, hit_color),
        "hitcircleoverlay.png": transparent_png(128),
        "approachcircle.png": disc(128, hit_color),
        "default-0.png": transparent_png(64),
    }


def generate(out: Path) -> dict:
    if out.exists():
        for child in sorted(out.rglob("*"), reverse=True):
            if child.is_file():
                child.unlink()
            elif child.is_dir():
                child.rmdir()
    out.mkdir(parents=True, exist_ok=True)
    manifest = []

    manifest.append(
        write_fixture(
            out,
            "F00-empty-ini",
            "Empty skin.ini (documented default version 1.0), SD cursor magenta/hitcircle cyan.",
            {"skin.ini": b"", **base_visual((255, 0, 255, 255), (0, 255, 255, 255))},
        )
    )

    manifest.append(
        write_fixture(
            out,
            "F01-no-ini",
            "No skin.ini (documented latest version), SD cursor lime/hitcircle yellow.",
            base_visual((0, 255, 0, 255), (255, 255, 0, 255)),
        )
    )

    parsing_ini = (
        "\ufeff"  # UTF-8 BOM must be tolerated
        "// full-line comment before section\n"
        "\n"
        "[General]\n"
        "Name: F02 Colors Alpha\n"
        "CursorCentre: 1\n"
        "UnknownKey: 123 // inline comment fixture\n"
        "[UnknownSection]\n"
        "Combo1: 1,1,1\n"
        "[Colours]\n"
        "Combo1: 255,0,0\n"  # duplicate: last successfully parsed wins expected
        "Combo1: 0,0,255,128\n"
        "Combo2: 0,255,0,64\n"
        "Combo3: 999,0,0\n"  # invalid: ignored, others retained
        "[Garbage]\n"
        "this line has no colon\n"
    ).encode()
    files = base_visual((255, 128, 0, 255), (255, 255, 255, 255))
    files["skin.ini"] = parsing_ini
    manifest.append(
        write_fixture(
            out,
            "F02-colors-alpha",
            "BOM/comments/unknown section/bad lines/duplicate scalar Combo1; RGBA combo colors.",
            files,
        )
    )

    hd = {
        "skin.ini": "Name: F03 SD HD\nVersion: 2.0\n".encode(),
        "cursor.png": solid("cursor", 16, (255, 0, 0, 255)),
        "cursor@2x.png": solid("cursor", 32, (0, 0, 255, 255)),
        "hitcircle.png": disc(128, (0, 255, 0, 255)),
        "hitcircle@2x.png": disc(256, (255, 0, 255, 255)),
        "hitcircleoverlay.png": transparent_png(128),
        "hitcircleoverlay@2x.png": transparent_png(256),
        "approachcircle@2x.png": disc(256, (255, 255, 0, 255)),
        "default-0.png": transparent_png(64),
    }
    manifest.append(
        write_fixture(
            out,
            "F03-sd-hd",
            "Distinct SD/HD cursor, hitcircle and HD-only approachcircle; Version 2.0.",
            hd,
        )
    )

    def transparent_bar() -> bytes:
        im = Image.new("RGBA", (400, 20), (0, 0, 0, 0))
        buf = io.BytesIO()
        im.save(buf, format="PNG")
        return buf.getvalue()

    anim = {
        "skin.ini": "Name: F04 Animation\nVersion: 2.0\nAnimationFramerate: 0.25\n".encode(),
        "cursor.png": solid("cursor", 32, (128, 0, 255, 255)),
        "scorebar-bg.png": transparent_bar(),
    }
    # write scorebar frames as colored solid PNGs (not raw bytes)
    def bar(color: tuple[int, int, int]) -> bytes:
        im = Image.new("RGB", (400, 20), color)
        buf = io.BytesIO()
        im.save(buf, format="PNG")
        return buf.getvalue()

    anim["scorebar-colour-0.png"] = bar((255, 0, 0))
    anim["scorebar-colour-1.png"] = bar((0, 255, 0))
    anim["scorebar-colour-3.png"] = bar((0, 0, 255))  # gap at frame 2
    manifest.append(
        write_fixture(
            out,
            "F04-animation",
            "Scorebar animation frames 0(red),1(green),3(blue) with frame-2 gap; 0.25 fps.",
            anim,
        )
    )

    static_anim = {
        "skin.ini": "Name: F04b Static Fallback\nVersion: 2.0\nAnimationFramerate: 0.25\n".encode(),
        "cursor.png": solid("cursor", 32, (128, 128, 0, 255)),
        "scorebar-bg.png": transparent_bar(),
        "scorebar-colour.png": bar((255, 255, 0)),
    }
    manifest.append(
        write_fixture(
            out,
            "F04b-static-fallback",
            "Animatable scorebar-colour has only a static texture (yellow).",
            static_anim,
        )
    )

    audio = {
        "skin.ini": "Name: F05 Hitsounds\nVersion: 2.0\n[General]\nSampleSet: Soft\n".encode(),
        "cursor.png": solid("cursor", 32, (0, 128, 128, 255)),
        "normal-hitnormal.wav": sine_wav(440),
        "soft-hitnormal.wav": sine_wav(880),
        "drum-hitnormal.wav": sine_wav(1320),
        "hitnormal.wav": sine_wav(1760),
        "soft-hitclap.wav": sine_wav(660),
        "normal-hitfinish.wav": sine_wav(220),
        "sliderslide.wav": sine_wav(330, 200),
    }
    manifest.append(
        write_fixture(
            out,
            "F05-hitsounds",
            "Normal/soft/drum/universal 100ms synthesized sine hitsounds (440/880/1320/1760 Hz).",
            audio,
        )
    )

    def mania_png(color: tuple[int, int, int, int]) -> bytes:
        im = Image.new("RGBA", (64, 64), color)
        buf = io.BytesIO()
        im.save(buf, format="PNG")
        return buf.getvalue()

    mania_ini = (
        "Name: F06 Mania\nVersion: 2.5\n"
        "[Mania]\n"
        "Keys: 4\n"
        "ColumnWidth: 60,60,60,60\n"
        "ColourColumn1: 255,0,0\n"
        "ColourColumn2: 0,255,0\n"
        "ColourColumn3: 0,0,255\n"
        "ColourColumn4: 255,255,0\n"
        "KeyImage1: mania-key1\n"
        "KeyImage2: mania-key2\n"
        "KeyImage3: mania-key3\n"
        "KeyImage4: mania-key4\n"
        "[Mania]\n"
        "Keys: 4\n"
        "ColumnWidth: 100,100,100,100\n"
        "ColourColumn1: 0,255,255\n"
        "ColourColumn2: 255,0,255\n"
        "ColourColumn3: 255,128,0\n"
        "ColourColumn4: 128,255,128\n"
    ).encode()
    mania = {
        "skin.ini": mania_ini,
        "cursor.png": solid("cursor", 32, (255, 128, 128, 255)),
        "mania-key1.png": mania_png((255, 0, 0, 255)),
        "mania-key2.png": mania_png((0, 255, 0, 255)),
        "mania-key3.png": mania_png((0, 0, 255, 255)),
        "mania-key4.png": mania_png((255, 255, 0, 255)),
        "mania-note1.png": mania_png((190, 0, 0, 255)),
        "mania-note2.png": mania_png((0, 190, 0, 255)),
        "mania-note3.png": mania_png((0, 0, 190, 255)),
        "mania-note4.png": mania_png((190, 190, 0, 255)),
    }
    manifest.append(
        write_fixture(
            out,
            "F06-mania",
            "Repeated [Mania] Keys:4 sections (first/second differ), per-column keys/notes/colours.",
            mania,
        )
    )

    malformed = {
        "skin.ini": (
            "Name: F07 Malformed\nVersion: 2.0\n[Colours]\nCombo1: not,a,color\nCombo2: 1,2\n"
            "[BrokenSection\nSomeKey: value\n"
        ).encode(),
        "cursor.png": b"\x89PNG\r\n\x1a\ntruncated-corrupt-image",
        "hitcircle.png": b"\x00\x01\x02not-a-png",
        "approachcircle.png": disc(128, (255, 0, 255, 255)),
        "hit300.wav": b"RIFF\x00\x00\x00\x00WAVEfmt truncated",
    }
    manifest.append(
        write_fixture(
            out,
            "F07-malformed",
            "Truncated/corrupt PNG and WAV plus malformed INI lines; valid approachcircle retained.",
            malformed,
        )
    )

    transparent = {
        "skin.ini": "Name: F08 Transparent\nVersion: 2.0\n".encode(),
        "cursor.png": solid("cursor", 32, (255, 255, 0, 255)),
        "hitcircle.png": transparent_png(128),
        "hitcircleoverlay.png": transparent_png(128),
        "approachcircle.png": transparent_png(128),
        "default-0.png": transparent_png(64),
    }
    manifest.append(
        write_fixture(
            out,
            "F08-transparent",
            "Fully transparent hitcircle/approachcircle/overlay; distinct yellow cursor.",
            transparent,
        )
    )

    parsing_extra = {
        "skin.ini": (
            "Name: F02b First\n"
            "Name: F02b Inline // trailing comment\n"
            "Version: 2.0\n"
            "[Colours]\n"
            "Combo1: 255,0,0 // trailing comment\n"
            "Combo2: 0,255,0\n"
        ).encode(),
        **base_visual((128, 255, 255, 255), (255, 255, 255, 255)),
    }
    manifest.append(
        write_fixture(
            out,
            "F02b-inline-dup",
            "Inline // comments in metadata and colour plus duplicate Name scalar (first/second differ).",
            parsing_extra,
        )
    )

    future = {
        "skin.ini": "Name: F09 Future\nVersion: 9.9\n".encode(),
        **base_visual((255, 0, 128, 255), (255, 128, 0, 255)),
    }
    manifest.append(
        write_fixture(
            out,
            "F09-future-version",
            "Declared future Version: 9.9 with distinct orange hitcircle and pink cursor.",
            future,
        )
    )

    # ------------------------------------------------------------------
    # Phase II (2026-12-21) diagnostic fixtures — original synthesized
    # assets only. Each isolates one previously unresolved contract.
    # ------------------------------------------------------------------

    # F10: combo colour list model (slot last-wins vs append-in-file-order).
    # File order is Combo2, Combo1, duplicate Combo1. Slot model yields
    # [yellow, green] -> first-hit index 1 = green; append model yields
    # [green, red, yellow] -> index 1 = red. White hitcircle is tinted.
    combo_dup = {
        "skin.ini": (
            "Name: F10 Combo Order\nVersion: 2.0\n"
            "[Colours]\n"
            "Combo2: 0,255,0\n"
            "Combo1: 255,0,0\n"
            "Combo1: 255,255,0\n"
        ).encode(),
        "cursor.png": solid("cursor", 32, (255, 0, 255, 255)),
        "hitcircle.png": disc(128, (255, 255, 255, 255)),
        "hitcircleoverlay.png": transparent_png(128),
        "approachcircle.png": transparent_png(128),
        "default-0.png": transparent_png(64),
    }
    manifest.append(
        write_fixture(
            out,
            "F10-combo-dup-order",
            "Out-of-order Combo2/Combo1 plus duplicate Combo1; white hitcircle for tint probing.",
            combo_dup,
        )
    )

    # F11: inline // comment on a colour value. Combo2 is green only if
    # the trailing comment is stripped; otherwise Combo2 is absent and
    # the first-hit tint differs (slot/append models both expose this).
    inline_color = {
        "skin.ini": (
            "Name: F11 Inline Colour\nVersion: 2.0\n"
            "[Colours]\n"
            "Combo1: 255,0,0\n"
            "Combo2: 0,255,0 // trailing comment\n"
            "Combo3: 0,0,255\n"
        ).encode(),
        "cursor.png": solid("cursor", 32, (0, 255, 255, 255)),
        "hitcircle.png": disc(128, (255, 255, 255, 255)),
        "hitcircleoverlay.png": transparent_png(128),
        "approachcircle.png": transparent_png(128),
        "default-0.png": transparent_png(64),
    }
    manifest.append(
        write_fixture(
            out,
            "F11-inline-color",
            "Inline // comment on Combo2 value; white hitcircle exposes whether Combo2 parsed.",
            inline_color,
        )
    )

    def bar(color: tuple[int, int, int]) -> bytes:
        im = Image.new("RGB", (400, 20), color)
        buf = io.BytesIO()
        im.save(buf, format="PNG")
        return buf.getvalue()

    # F12: contiguous 3-frame scorebar animation at integer rate 1 fps.
    anim_timing = {
        "skin.ini": (
            "Name: F12 Animation Timing\nVersion: 2.0\n"
            "[General]\nAnimationFramerate: 1\n"
        ).encode(),
        "cursor.png": solid("cursor", 32, (128, 0, 255, 255)),
        "scorebar-bg.png": transparent_bar(),
        "scorebar-colour-0.png": bar((255, 0, 0)),
        "scorebar-colour-1.png": bar((0, 255, 0)),
        "scorebar-colour-2.png": bar((0, 0, 255)),
    }
    manifest.append(
        write_fixture(
            out,
            "F12-animation-timing",
            "Scorebar 3-frame red/green/blue animation with integer AnimationFramerate: 1 (1 s/frame reference).",
            anim_timing,
        )
    )

    # F13: palette PNG with tRNS alpha 0 for hitcircle (transparent
    # suppression encoded in palette+tRNS rather than RGBA).
    def palette_transparent_png(size: int = 128) -> bytes:
        im = Image.new("P", (size, size), 0)
        im.putpalette([255, 0, 0, 0, 255, 0] + [0, 0, 0] * 254)
        buf = io.BytesIO()
        im.save(buf, format="PNG", transparency=0)
        return buf.getvalue()

    palette_transparent = {
        "skin.ini": "Name: F13 Palette Transparent\nVersion: 2.0\n".encode(),
        "cursor.png": solid("cursor", 32, (255, 255, 0, 255)),
        "hitcircle.png": palette_transparent_png(128),
        "hitcircleoverlay.png": transparent_png(128),
        "approachcircle.png": palette_transparent_png(128),
        "default-0.png": transparent_png(64),
    }
    manifest.append(
        write_fixture(
            out,
            "F13-palette-transparent",
            "Palette+tRNS fully transparent hitcircle/approachcircle; yellow cursor.",
            palette_transparent,
        )
    )

    # F14: reload base and updated packages (identical filenames, distinct
    # marker colours). Used to test Ctrl+Alt+Shift+S reload scope.
    reload_base = {
        "skin.ini": "Name: F14 Reload\nVersion: 2.0\n".encode(),
        "cursor.png": solid("cursor", 32, (255, 0, 0, 255)),
        "hitcircle.png": disc(128, (255, 255, 255, 255)),
        "hitcircleoverlay.png": transparent_png(128),
        "approachcircle.png": transparent_png(128),
        "default-0.png": transparent_png(64),
    }
    reload_updated = {
        "skin.ini": "Name: F14 Reload Updated\nVersion: 2.0\n".encode(),
        "cursor.png": solid("cursor", 32, (0, 255, 0, 255)),
        "hitcircle.png": disc(128, (0, 255, 255, 255)),
        "hitcircleoverlay.png": transparent_png(128),
        "approachcircle.png": transparent_png(128),
        "default-0.png": transparent_png(64),
    }
    manifest.append(
        write_fixture(
            out,
            "F14-reload-base",
            "Reload base: red cursor, white hitcircle.",
            reload_base,
        )
    )
    manifest.append(
        write_fixture(
            out,
            "F14-reload-updated",
            "Reload updated: green cursor, cyan hitcircle (same filenames as F14-reload-base).",
            reload_updated,
        )
    )

    summary = {
        "generator": "tools/client-lab/scripts/make-skin-fixtures.py",
        "recipe": "deterministic synthesized PNG/WAV; no external assets",
        "fixtures": manifest,
    }
    (out / "MANIFEST.json").write_text(json.dumps(summary, indent=2) + "\n")
    return summary


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", default=str(DEFAULT_OUT))
    args = parser.parse_args()
    out = Path(args.out).resolve()
    summary = generate(out)
    print(json.dumps({"out": str(out), "fixtures": len(summary["fixtures"])}, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
