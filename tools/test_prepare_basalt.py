"""CPU-only checks. Never run the staged interpreter or model."""
import hashlib
import json
import tempfile
import unittest
import zipfile
from pathlib import Path

import prepare_basalt as package


class PrepareBasalt(unittest.TestCase):
    def test_embedded_pillow_uses_reviewed_windows_fix(self):
        wheels = json.loads((package.TOOLS / "basalt-wheels.json").read_text(encoding="utf-8"))
        pillow = [w for w in wheels if w["name"].startswith("pillow-")]
        self.assertEqual(len(pillow), 1)
        self.assertEqual(pillow[0]["name"], "pillow-13.0.0-cp314-cp314-win_amd64.whl")
        self.assertTrue(pillow[0]["url"].endswith("/" + pillow[0]["name"]))

    def test_requirements_match_the_packaged_override(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "requirements.txt"
            path.write_bytes(b"numpy==2.5.3\npillow==12.3.0\n")
            package.pin_image_library(path)
            self.assertEqual(path.read_bytes(), b"numpy==2.5.3\npillow==13.0.0\n")
            with self.assertRaises(ValueError):
                package.pin_image_library(path)

    def test_rejects_untrusted_archives_and_paths(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            source = base / "fixture.zip"
            with zipfile.ZipFile(source, "w") as archive:
                archive.writestr("root/../../escape", "untrusted")
            self.assertFalse(package.valid(source, "0" * 64))
            self.assertTrue(package.valid(source, hashlib.sha256(source.read_bytes()).hexdigest()))
            with self.assertRaises(ValueError):
                package.extract(source, base / "staging", "root/")
            self.assertFalse((base / "escape").exists())

    def test_refuses_model_payload(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            source = base / "fixture.zip"
            with zipfile.ZipFile(source, "w") as archive:
                archive.writestr("pack.basalt", "no weights")
            with self.assertRaises(ValueError):
                package.extract(source, base / "staging")

    def test_embedded_path_is_isolated(self):
        with tempfile.TemporaryDirectory() as tmp:
            file = Path(tmp) / "python314._pth"
            file.write_text("python314.zip\n.\n#import site\n", encoding="ascii")
            package.configure_python(file)
            self.assertEqual(file.read_text().splitlines(), ["python314.zip", ".", "..", "packages"])

    def test_changed_payload_cannot_be_resealed_with_a_new_manifest(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            (folder / "test.exe").write_bytes(b"a")
            (folder / "INGOD-SHA256SUMS.txt").write_bytes(package.inventory(folder))
            with self.assertRaises(ValueError):
                package.verify(folder)


if __name__ == "__main__":
    unittest.main()
