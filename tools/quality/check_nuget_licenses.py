#!/usr/bin/env python3
"""Check resolved NuGet package license expressions against the provider policy."""
import json
from pathlib import Path
import sys
import xml.etree.ElementTree as ET


def check(assets_path):
    assets = json.loads(assets_path.read_text(encoding="utf-8"))
    for identity, package in sorted(assets["libraries"].items()):
        if package["type"] != "package":
            continue
        manifests = [
            manifest
            for folder in assets["packageFolders"]
            for manifest in (Path(folder) / package["path"]).glob("*.nuspec")
        ]
        if not manifests:
            raise ValueError(f"{identity}: package manifest missing")
        for manifest in manifests:
            license_element = ET.parse(manifest).find(".//{*}license")
            if (license_element is None or license_element.get("type") != "expression"
                    or license_element.text != "MIT"):
                raise ValueError(f"{identity}: requires manual license review ({manifest.name})")
        print(f"{identity}: MIT")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: check_nuget_licenses.py PATH_TO_PROJECT_ASSETS_JSON")
    check(Path(sys.argv[1]))
