#!/usr/bin/env python3
"""Prepare and verify a server release candidate with standard-library tools."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import zipfile

ROOT = Path(__file__).resolve().parents[2]


def run(*args):
    return subprocess.check_output(args, cwd=ROOT)


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def write_entry(archive, name, data, executable=False):
    entry = zipfile.ZipInfo(name, date_time=(1980, 1, 1, 0, 0, 0))
    entry.create_system = 3
    entry.external_attr = (0o100755 if executable else 0o100644) << 16
    archive.writestr(entry, data, compress_type=zipfile.ZIP_DEFLATED)


def pack(binary, target, output):
    if run("git", "status", "--porcelain", "--untracked-files=no").strip():
        raise ValueError("tracked source changes must be committed before packaging")
    commit = run("git", "rev-parse", "HEAD").decode().strip()
    metadata = json.loads(run("cargo", "metadata", "--locked", "--all-features",
                              "--filter-platform", target, "--format-version", "1"))
    server = next(p for p in metadata["packages"] if p["name"] == "nagoya-server")
    suffix = ".exe" if "windows" in target else ""
    if binary.name != "nagoya" + suffix:
        raise ValueError("expected the native nagoya server executable")
    name = f"nagoya-{server['version']}-{target}-{commit[:12]}.zip"
    output.mkdir(parents=True, exist_ok=True)
    archive_path = output / name
    inventory = []
    with zipfile.ZipFile(archive_path, "w") as archive:
        write_entry(archive, binary.name, binary.read_bytes(), executable=True)
        for filename in ("LICENSE", "README.md", "docs/self-hosting.md"):
            write_entry(archive, filename, (ROOT / filename).read_bytes())
        write_entry(archive, "source.zip", run("git", "archive", "--format=zip", commit))
        for package in sorted(metadata["packages"], key=lambda p: (p["name"], p["version"])):
            if not package["source"]:
                continue
            folder = Path(package["manifest_path"]).parent
            paths = {p for p in folder.iterdir() if p.is_file() and
                     p.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE"))}
            if package["license_file"]:
                paths.add(folder / package["license_file"])
            prefix = f"licenses/{package['name']}-{package['version']}"
            for path in sorted(paths):
                write_entry(archive, f"{prefix}/{path.name}", path.read_bytes())
            inventory.append({
                "name": package["name"], "version": package["version"],
                "license": package["license"], "source": package["source"],
                "license_files": sorted(p.name for p in paths),
            })
        info = {
            "commit": commit, "version": server["version"], "target": target,
            "rustc": run("rustc", "-vV").decode(), "features": "all",
            "dependencies": inventory,
        }
        write_entry(archive, "build-info.json", json.dumps(info, indent=2).encode() + b"\n")
    checksum = sha256(archive_path.read_bytes())
    archive_path.with_suffix(".zip.sha256").write_text(f"{checksum}  {name}\n", encoding="ascii")
    verify(archive_path)
    return archive_path


def verify(archive_path):
    expected = archive_path.with_suffix(".zip.sha256").read_text(encoding="ascii").strip()
    actual = f"{sha256(archive_path.read_bytes())}  {archive_path.name}"
    if expected != actual:
        raise ValueError("archive checksum mismatch")
    with zipfile.ZipFile(archive_path) as archive:
        if archive.testzip() is not None:
            raise ValueError("archive CRC mismatch")
        info = json.loads(archive.read("build-info.json"))
        suffix = ".exe" if "windows" in info["target"] else ""
        required = {"nagoya" + suffix, "LICENSE", "source.zip", "build-info.json"}
        if not required.issubset(archive.namelist()):
            raise ValueError("archive missing required entries")
    return info


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    build = commands.add_parser("pack")
    build.add_argument("--binary", type=Path, required=True)
    build.add_argument("--target", required=True)
    build.add_argument("--output", type=Path, required=True)
    check = commands.add_parser("verify")
    check.add_argument("archive", type=Path)
    args = parser.parse_args()
    if args.command == "pack":
        print(pack(args.binary, args.target, args.output))
    else:
        info = verify(args.archive)
        print(f"Verified {info['commit']} ({info['target']})")


if __name__ == "__main__":
    main()
