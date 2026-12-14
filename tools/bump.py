# Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
"""Pick and write the next INGODVDO version.

  python tools/bump.py next          print the next version from the commits since the last v* tag
  python tools/bump.py auto          write that version everywhere and print it
  python tools/bump.py set 1.2.3     write a chosen version everywhere

Rules (conventional commits): "BREAKING CHANGE" or "type!:" -> major, "feat" -> minor, anything else -> patch.
With no v* tag yet, the version already in Cargo.toml is the first release and is kept.
"""
import datetime
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SEMVER = re.compile(r"^(\d+)\.(\d+)\.(\d+)$")


def git(*args):
    return subprocess.run(["git", *args], cwd=ROOT, check=True, capture_output=True, text=True, encoding="utf-8").stdout


def current():
    text = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    block = text.split("[workspace.package]", 1)[1]
    return re.search(r'^version\s*=\s*"([^"]+)"', block, re.M).group(1)


def last_tag():
    tags = [t for t in git("tag", "--list", "v*", "--sort=-v:refname").split() if SEMVER.match(t[1:])]
    return tags[0] if tags else None


def level(messages):
    if any("BREAKING CHANGE" in m or re.match(r"^\w+(\([^)]*\))?!:", m) for m in messages):
        return "major"
    if any(re.match(r"^feat(\([^)]*\))?:", m) for m in messages):
        return "minor"
    return "patch"


def bump(version, kind):
    major, minor, patch = map(int, SEMVER.match(version).groups())
    if kind == "major":
        return f"{major + 1}.0.0"
    if kind == "minor":
        return f"{major}.{minor + 1}.0"
    return f"{major}.{minor}.{patch + 1}"


def next_version():
    tag = last_tag()
    if tag is None:
        return current()
    messages = [m.strip() for m in git("log", f"{tag}..HEAD", "--format=%B%x00").split("\x00") if m.strip()]
    if not messages:
        raise SystemExit(f"No commits since {tag}: nothing to release.")
    return bump(tag[1:], level(messages))


def change_date(today):
    try:
        return today.replace(year=today.year + 4)
    except ValueError:  # 29 February
        return today.replace(year=today.year + 4, day=28)


def replace(path, pattern, new, count=1):
    file = ROOT / path
    text = file.read_text(encoding="utf-8")
    updated, found = re.subn(pattern, new, text, count=count, flags=re.M)
    if not found:
        raise SystemExit(f"{path}: pattern not found: {pattern}")
    file.write_text(updated, encoding="utf-8", newline="\n")


def write(version):
    if not SEMVER.match(version):
        raise SystemExit("Use a version such as 1.2.3")
    title = f"Ingodvdo-Preview-V{version}"
    toml = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    head, rest = toml.split("[workspace.package]", 1)
    rest = re.sub(r'^version\s*=\s*"[^"]+"', f'version = "{version}"', rest, count=1, flags=re.M)
    (ROOT / "Cargo.toml").write_text(head + "[workspace.package]" + rest, encoding="utf-8", newline="\n")
    conf_path = ROOT / "src-tauri" / "tauri.conf.json"
    conf_text = conf_path.read_text(encoding="utf-8")
    conf_text = re.sub(r'^  "version": "[^"]+"', f'  "version": "{version}"', conf_text, count=1, flags=re.M)
    conf_text = re.sub(r'"title": "Ingodvdo-Preview-V[^"]+"', f'"title": "{title}"', conf_text, count=1)
    json.loads(conf_text)
    conf_path.write_text(conf_text, encoding="utf-8", newline="\n")
    replace("ui/index.html", r"<title>[^<]*</title>", f"<title>{title}</title>")
    replace("README.md", r"^# INGODVDO · Ingodvdo-Preview-V\S+", f"# INGODVDO · {title}")
    replace("README.en.md", r"^# INGODVDO · Ingodvdo-Preview-V\S+", f"# INGODVDO · {title}")
    date = change_date(datetime.date.today()).isoformat()
    replace("LICENSE", r"\(for version [0-9.]+: \d{4}-\d{2}-\d{2}\)", f"(for version {version}: {date})")
    subprocess.run(["cargo", "update", "--workspace", "--offline"], cwd=ROOT, check=True, capture_output=True)
    return version


def main(argv):
    if len(argv) == 2 and argv[1] == "next":
        print(next_version())
    elif len(argv) == 2 and argv[1] == "auto":
        print(write(next_version()))
    elif len(argv) == 3 and argv[1] == "set":
        print(write(argv[2]))
    else:
        raise SystemExit(__doc__)


if __name__ == "__main__":
    main(sys.argv)
