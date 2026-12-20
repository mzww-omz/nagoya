import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
import zipfile

SPEC = importlib.util.spec_from_file_location(
    "package_release", Path(__file__).resolve().parents[1] / "package_release.py"
)
PACKAGE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(PACKAGE)


class PackageVerificationTests(unittest.TestCase):
    def test_checksum_and_required_contents(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "candidate.zip"
            checksum = path.with_suffix(".zip.sha256")
            with zipfile.ZipFile(path, "w") as archive:
                PACKAGE.write_entry(archive, "nagoya", b"binary", executable=True)
                PACKAGE.write_entry(archive, "LICENSE", b"license")
                PACKAGE.write_entry(archive, "source.zip", b"source")
                PACKAGE.write_entry(archive, "build-info.json", json.dumps({
                    "target": "aarch64-apple-darwin", "commit": "test"
                }).encode())
            checksum.write_text(f"{PACKAGE.sha256(path.read_bytes())}  {path.name}\n")
            self.assertEqual(PACKAGE.verify(path)["commit"], "test")
            with zipfile.ZipFile(path, "a") as archive:
                archive.writestr("extra", "changed")
            with self.assertRaisesRegex(ValueError, "checksum mismatch"):
                PACKAGE.verify(path)

    def test_missing_binary(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "candidate.zip"
            with zipfile.ZipFile(path, "w") as archive:
                archive.writestr("build-info.json", '{"target":"x86_64-pc-windows-msvc"}')
            path.with_suffix(".zip.sha256").write_text(
                f"{PACKAGE.sha256(path.read_bytes())}  {path.name}\n"
            )
            with self.assertRaisesRegex(ValueError, "missing required entries"):
                PACKAGE.verify(path)
