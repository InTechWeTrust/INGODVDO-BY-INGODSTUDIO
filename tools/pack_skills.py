# Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
"""Pack each folder under skills/ into resources/skills/<name>.skill (a zip with the skill's folder at the top).

The archives are byte-for-byte reproducible (sorted entries, fixed timestamps), so a rebuild without changes
leaves git clean. The app embeds them as its built-in default skills; a test checks they match the sources.

    python tools/pack_skills.py          # write the archives
    python tools/pack_skills.py --check  # exit 1 when an archive is out of date
"""

import io
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / "skills"
TARGET = ROOT / "resources" / "skills"
STAMP = (2026, 1, 1, 0, 0, 0)


def pack(folder: Path) -> bytes:
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, "w", zipfile.ZIP_DEFLATED) as archive:
        for file in sorted(p for p in folder.rglob("*") if p.is_file()):
            relative = file.relative_to(folder).as_posix()
            info = zipfile.ZipInfo(f"{folder.name}/{relative}", STAMP)
            info.compress_type = zipfile.ZIP_DEFLATED
            info.external_attr = 0o644 << 16
            # Text files are stored with LF line ends whatever the checkout uses.
            archive.writestr(info, file.read_bytes().replace(b"\r\n", b"\n"))
    return buffer.getvalue()


def main() -> int:
    check = "--check" in sys.argv[1:]
    TARGET.mkdir(parents=True, exist_ok=True)
    stale = []
    for folder in sorted(p for p in SOURCE.iterdir() if (p / "SKILL.md").is_file()):
        out = TARGET / f"{folder.name}.skill"
        data = pack(folder)
        if out.is_file() and out.read_bytes() == data:
            continue
        stale.append(out.name)
        if not check:
            out.write_bytes(data)
    if check and stale:
        print("Out of date: " + ", ".join(stale) + " (run python tools/pack_skills.py)")
        return 1
    print(("Up to date" if not stale else "Packed: " + ", ".join(stale)) if not check else "Up to date")
    return 0


if __name__ == "__main__":
    sys.exit(main())
