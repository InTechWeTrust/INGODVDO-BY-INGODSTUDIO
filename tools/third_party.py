# Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
"""Write third-party/DEPENDENCIES.txt from Cargo.lock.

Lists every crate compiled into the Windows app or its web UI (dev-only crates are left out) with its
license expression, source and the license files the crate ships. Identical texts are written once.
Run: python tools/third_party.py
"""
import hashlib
import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "third-party" / "DEPENDENCIES.txt"
TARGETS = {"x86_64-pc-windows-msvc": "desktop app", "wasm32-unknown-unknown": "web UI"}
NAMES = ("LICENSE", "LICENCE", "COPYING", "NOTICE", "COPYRIGHT", "UNLICENSE")
# For crates that ship no license file: the standard text of their SPDX license, with the copyright
# held by the authors named in their entry. Apache-2.0 and MPL-2.0 are taken from crates that ship them.
MIT = """MIT License

Copyright (c) the authors named in the package entry

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the Software without restriction, including without limitation
the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and
to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of
the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE
WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR
COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR
OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE."""
BSD3 = """BSD 3-Clause License

Copyright (c) the authors named in the package entry

Redistribution and use in source and binary forms, with or without modification, are permitted provided that the
following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this list of conditions and the following
   disclaimer.
2. Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the following
   disclaimer in the documentation and/or other materials provided with the distribution.
3. Neither the name of the copyright holder nor the names of its contributors may be used to endorse or promote
   products derived from this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES,
INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY,
WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE."""


def metadata(target):
    out = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target],
        cwd=ROOT, check=True, capture_output=True, text=True, encoding="utf-8",
    ).stdout
    return json.loads(out)


def shipped(meta):
    """Package ids reachable from the workspace through normal and build dependencies."""
    nodes = {node["id"]: node for node in meta["resolve"]["nodes"]}
    seen, todo = set(), list(meta["workspace_members"])
    while todo:
        current = todo.pop()
        if current in seen:
            continue
        seen.add(current)
        for dep in nodes[current]["deps"]:
            if any(kind["kind"] != "dev" for kind in dep["dep_kinds"]):
                todo.append(dep["pkg"])
    return seen - set(meta["workspace_members"])


def license_files(manifest):
    folder = Path(manifest).parent
    found = []
    for path in sorted(folder.iterdir()):
        if path.is_file() and path.name.upper().startswith(NAMES):
            found.append(path)
        elif path.is_dir() and path.name.upper() in ("LICENSES", "LICENSE"):
            found.extend(sorted(p for p in path.iterdir() if p.is_file()))
    return found


def main():
    packages = {}
    for target, label in TARGETS.items():
        meta = metadata(target)
        by_id = {p["id"]: p for p in meta["packages"]}
        for pid in shipped(meta):
            package = by_id[pid]
            entry = packages.setdefault((package["name"], package["version"]), {"package": package, "used": set()})
            entry["used"].add(label)
    texts, order = {}, []
    borrowed = {}  # SPDX id -> text key of a full license text shipped by some crate

    def remember(text):
        key = hashlib.sha256(text.encode()).hexdigest()[:12]
        if key not in texts:
            texts[key] = text
            order.append(key)
        return key

    def spdx_ids(expression):
        return {part.strip("() ") for part in expression.replace("/", " OR ").split() if part not in ("OR", "AND", "WITH")}
    lines = [
        "INGODVDO - third-party Rust dependencies",
        "INGODVDO itself is licensed under the Business Source License 1.1 (see LICENSE).",
        "Each package below belongs to its own authors and is used under the license shown with it.",
        "Generated from Cargo.lock by tools/third_party.py. Dev-only crates are not listed.",
        "",
    ]
    for (name, version), entry in sorted(packages.items()):
        package = entry["package"]
        source = package.get("source") or ""
        link = f"https://crates.io/crates/{name}/{version}" if source.startswith("registry+") else (package.get("repository") or source)
        refs = []
        for path in license_files(package["manifest_path"]):
            try:
                text = path.read_text(encoding="utf-8", errors="replace").strip()
            except OSError:
                continue
            key = remember(text)
            upper = path.name.upper()
            if "APACHE" in upper and "Apache License" in text:
                borrowed.setdefault("Apache-2.0", key)
            if "Mozilla Public License" in text and "2.0" in text:
                borrowed.setdefault("MPL-2.0", key)
            refs.append(f"{path.name} [text {key}]")
        lines.append("=" * 72)
        lines.append(f"{name} {version}: {package.get('license') or package.get('license_file') or 'see files'}")
        lines.append(f"Used in: {', '.join(sorted(entry['used']))}")
        lines.append(f"Source: {link}")
        if package.get("authors"):
            lines.append(f"Authors: {', '.join(package['authors'])}")
        if not refs:
            entry["missing"] = len(lines)
        lines.append("License files: " + ("; ".join(refs) if refs else "none shipped in the crate"))
    standard = {"MIT": remember(MIT), "BSD-3-Clause": remember(BSD3)}
    for entry in packages.values():
        if "missing" not in entry:
            continue
        ids = spdx_ids(entry["package"].get("license") or "")
        refs = []
        for spdx in sorted(ids):
            key = standard.get(spdx) or borrowed.get(spdx)
            if key:
                refs.append(f"standard {spdx} text [text {key}]")
        note = "; ".join(refs) if refs else "see the SPDX license above"
        lines[entry["missing"]] = f"License files: none shipped in the crate; applies: {note}"
    lines += ["", "#" * 72, "License texts (each written once)", "#" * 72]
    for key in order:
        lines += ["", "-" * 72, f"[text {key}]", "-" * 72, texts[key]]
    OUT.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    print(f"{len(packages)} packages, {len(order)} distinct license texts -> {OUT}")


if __name__ == "__main__":
    sys.exit(main())
