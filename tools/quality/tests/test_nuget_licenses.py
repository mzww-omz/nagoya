import importlib.util
import json
from pathlib import Path
import tempfile
import unittest

SPEC = importlib.util.spec_from_file_location(
    "check_nuget_licenses", Path(__file__).resolve().parents[1] / "check_nuget_licenses.py"
)
CHECKER = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(CHECKER)


class NugetLicenseTests(unittest.TestCase):
    def test_requires_review_for_unapproved_license(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            package = root / "example/1.0"
            package.mkdir(parents=True)
            manifest = package / "example.nuspec"
            assets = root / "project.assets.json"
            assets.write_text(json.dumps({
                "libraries": {"Example/1.0": {"type": "package", "path": "example/1.0"}},
                "packageFolders": {directory: {}},
            }))
            manifest.write_text(
                '<package xmlns="http://schemas.microsoft.com/packaging/2013/05/nuspec.xsd">'
                '<metadata><license type="expression">MIT</license></metadata></package>'
            )
            CHECKER.check(assets)
            manifest.write_text('<package><metadata><license type="file">LICENSE</license></metadata></package>')
            with self.assertRaisesRegex(ValueError, "requires manual license review"):
                CHECKER.check(assets)
            manifest.unlink()
            with self.assertRaisesRegex(ValueError, "package manifest missing"):
                CHECKER.check(assets)
