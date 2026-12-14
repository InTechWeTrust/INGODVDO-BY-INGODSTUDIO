# Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
"""CPU checks for the desktop package and the source distribution."""
import json
import subprocess
import tomllib
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def read(name):
    return (ROOT / name).read_text(encoding="utf-8")


class ReleaseBoundary(unittest.TestCase):
    def test_desktop_identity(self):
        config = json.loads(read("src-tauri/tauri.conf.json"))
        version = tomllib.loads(read("Cargo.toml"))["workspace"]["package"]["version"]
        self.assertEqual(config["version"], version)
        self.assertEqual(config["identifier"], "com.ingodstudio.ingodvdo")
        self.assertEqual(config["productName"], "INGODVDO")
        label = "Ingodvdo-Preview-V" + version.split("-")[0]
        self.assertEqual(config["app"]["windows"][0]["title"], label)
        self.assertIn(f"<title>{label}</title>", read("ui/index.html"))
        for readme in ["README.md", "README.en.md"]:
            self.assertTrue(read(readme).startswith(f"# INGODVDO · {label}"))

    def test_single_standby_control_in_queue_settings(self):
        setup = read("ui/src/web/views/setup.rs")
        queue = setup.split("Graphics devices for the queue", 1)[1].split("</details>", 1)[0]
        self.assertEqual(setup.count("standby::selector("), 1)
        self.assertIn("standby::selector(", queue)
        self.assertIn("Model Standby", read("ui/src/web/standby.rs"))

    def test_standby_shortcuts_share_the_studio_save_command(self):
        standby = read("ui/src/web/standby.rs")
        indicator = standby.split("pub(crate) fn indicator(", 1)[1]
        self.assertIn("quick_modes(", indicator.split("<details", 1)[0])
        self.assertIn("aria-pressed=", standby)
        self.assertEqual(standby.count('"set_model_standby"'), 1)
        self.assertIn("MODES.into_iter()", standby.split("fn quick_modes(", 1)[1].split("fn indicator(", 1)[0])
        self.assertIn("standby::indicator(", read("ui/src/web/shell.rs"))

    def test_all_settings_save_buttons_wait_for_mode_writes(self):
        for path in ["setup.rs", "setup/brain.rs"]:
            src = read("ui/src/web/views/" + path)
            saves = [line for line in src.splitlines() if '"Save settings"' in line]
            self.assertTrue(saves)
            for line in saves:
                self.assertIn("disabled={props.saving}", line)

    def test_local_artifacts_stay_out_of_source(self):
        if not (ROOT / ".git").exists():
            self.skipTest("Git metadata unavailable in source archive")
        paths = ["PLAN.md", "WORKLOG.md", ".work/references/notes.txt",
                 "sample.asar", "sample.asar.unpacked/main.js", "setup.exe",
                 "runtime/python/test.dll", "app/ingodvdo.exe", "bundle.7z", "backup.zip",
                 "data/studio.sqlite3", "data/godo/chat.json", "models/x.safetensors",
                 "input/sound/bgm/a.wav", "output/take.mp4", "projects/a/ep01/take01.mp4",
                 "studio/2026-12-14/a.mp4", "sound/voice-masters/x/master.wav", "temp/webview/x", "private/notes.md"]
        ignored = subprocess.check_output(["git", "check-ignore", "--", *paths],
                                          cwd=ROOT, text=True)
        self.assertCountEqual(paths, ignored.splitlines())

    def test_runtime_notices(self):
        config = json.loads(read("src-tauri/tauri.conf.json"))
        resources = config["bundle"]["resources"]
        self.assertIn("THIRD_PARTY_NOTICES.md", resources.values())
        self.assertIn("libffi-8.dll", read("THIRD_PARTY_NOTICES.md"))
        # Runtimes are downloaded by the installer (ingodvdo.exe --setup-runtime), pinned by SHA-256.
        setup = read("src-tauri/src/runtime_setup.rs")
        for asset in ["basalt-runtime-v0.7.3.zip", "bandit-v2-multi.onnx", "tela-windows-x86_64-cu134.zip"]:
            self.assertIn(asset, setup)
        notices = read("THIRD_PARTY_NOTICES.md")
        for font in ["Anuphan", "Mali"]:
            self.assertIn(font, notices)
            self.assertTrue((ROOT / "ui" / "fonts" / f"OFL-{font}.txt").is_file())

    def test_public_docs_point_only_to_published_files(self):
        for doc in ["docs/PROVENANCE.md", "README.md", "README.en.md"]:
            text = read(doc)
            for target in [part.split(")", 1)[0] for part in text.split("](")[1:]]:
                if target.startswith(("http", "#", "mailto:")):
                    continue
                path = (ROOT / Path(doc).parent / target.split("#", 1)[0]).resolve()
                self.assertTrue(path.exists(), f"{doc} links to missing {target}")


if __name__ == "__main__":
    unittest.main()
