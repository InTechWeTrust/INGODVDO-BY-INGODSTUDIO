"""Stage Basalt and its private Python runtime without executing the payload.

Run with Python 3.11+ before bundling. No model files or CUDA DLLs are included.
"""
import argparse
import concurrent.futures
import hashlib
import json
import shutil
import tempfile
import urllib.request
import zipfile
from pathlib import Path

TOOLS = Path(__file__).resolve().parent
ROOT = TOOLS.parent
NAME = "basalt-v0.7.3"
ARCHIVE = NAME + "-windows-x64.zip"
LOCAL = Path("D:/Programs/Local-LLM/Runtime/basalt") / ARCHIVE
ENGINE = {
    "name": ARCHIVE,
    "url": "https://github.com/jesdga95/basalt/releases/download/v0.7.3/" + ARCHIVE,
    "sha256": "7da2e73c36262bec8d7d320eea5ac13eb8257989ff031332bd4975535ab11fbb",
}
PYTHON = {
    "name": "python-3.14.7-embed-amd64.zip",
    "url": "https://www.python.org/ftp/python/3.14.7/python-3.14.7-embed-amd64.zip",
    "sha256": "d297e5ff019966817ad8502465176139f2d3d840fa4ed84b13bed399a6ab1f15",
}


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def valid(path, expected):
    return path.is_file() and digest(path) == expected


def acquire(info, cache):
    path = cache / info["name"]
    if path.parent != cache or not info["url"].startswith("https://"):
        raise ValueError("Invalid archive source")
    if valid(path, info["sha256"]):
        return path
    if path.exists():
        raise ValueError(f"Cached archive failed SHA-256 check: {path}")
    with tempfile.NamedTemporaryFile(dir=cache, delete=False, suffix=".incomplete") as partial:
        with urllib.request.urlopen(info["url"], timeout=90) as source:
            shutil.copyfileobj(source, partial)
    staged = Path(partial.name)
    if not valid(staged, info["sha256"]):
        raise ValueError(f"Unverified archive {staged}")
    staged.rename(path)
    return path


def extract(source, folder, prefix=""):
    with zipfile.ZipFile(source) as archive:
        for item in archive.infolist():
            if item.is_dir():
                continue
            name = item.filename.removeprefix(prefix)
            target = folder / name
            if (
                not item.filename.startswith(prefix)
                or ":" in name or "\\" in name
                or ".." in name.split("/")
                or not target.resolve().is_relative_to(folder.resolve())
                or target.suffix.lower() in {".basalt", ".safetensors", ".gguf"}
            ):
                raise ValueError(f"Unexpected runtime entry {name}")
            target.parent.mkdir(parents=True, exist_ok=True)
            with archive.open(item) as data, target.open("xb") as output:
                shutil.copyfileobj(data, output)


def configure_python(path):
    # Isolated import paths for the official server and the pinned wheels.
    path.write_bytes(b"python314.zip\n.\n..\npackages\n")


def pin_image_library(path):
    # Security override for the private runtime. Leave the upstream archive untouched.
    contents = path.read_text(encoding="utf-8").splitlines()
    if contents.count("pillow==12.3.0") != 1:
        raise ValueError("Recheck Pillow compatibility with this Basalt release")
    pinned = ["pillow==13.0.0" if line == "pillow==12.3.0" else line for line in contents]
    path.write_text("\n".join(pinned) + "\n", encoding="utf-8", newline="\n")


def inventory(folder):
    return "".join(
        digest(file) + "  " + file.relative_to(folder).as_posix() + "\n"
        for file in sorted(folder.rglob("*"), key=lambda path: path.as_posix())
        if file.is_file() and file != folder / "INGOD-SHA256SUMS.txt"
    ).encode("utf-8")


def verify(folder):
    manifest = folder / "INGOD-SHA256SUMS.txt"
    expected = (TOOLS / "basalt-runtime.sha256").read_text(encoding="ascii").strip()
    if not valid(manifest, expected) or manifest.read_bytes() != inventory(folder):
        raise ValueError("Runtime inventory mismatch. Stage a clean copy separately.")


def stage(folder, cache, local):
    if local.is_file():
        if not valid(local, ENGINE["sha256"]):
            raise ValueError("Selected Basalt ZIP failed SHA-256 verification")
        engine = local
    else:
        engine = acquire(ENGINE, cache)
    extract(engine, folder, ARCHIVE.removesuffix(".zip") + "/")
    pin_image_library(folder / "requirements.txt")
    python = folder / "python"
    extract(acquire(PYTHON, cache), python)
    configure_python(python / "python314._pth")
    wheels = json.loads((TOOLS / "basalt-wheels.json").read_text(encoding="utf-8"))
    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        for wheel in pool.map(lambda data: acquire(data, cache), wheels):
            extract(wheel, python / "packages")
    required = ["LICENSE", "THIRD_PARTY_LICENSES", "bin/basalt.exe", "serve/server.py",
                "python/LICENSE.txt", "python/python.exe"]
    if not all((folder / name).is_file() for name in required):
        raise ValueError("Missing runtime component or license")
    (folder / "INGOD-SHA256SUMS.txt").write_bytes(inventory(folder))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", type=Path, default=LOCAL)
    parser.add_argument("--output", type=Path, default=ROOT / "runtime" / NAME)
    args = parser.parse_args()
    cache = ROOT / ".work" / "basalt-packages"
    cache.mkdir(exist_ok=True, parents=True)
    dest = args.output.resolve()
    manifest = dest / "INGOD-SHA256SUMS.txt"
    if not dest.exists():
        dest.parent.mkdir(exist_ok=True, parents=True)
        build = Path(tempfile.mkdtemp(prefix=".basalt-", dir=dest.parent))
        stage(build, cache, args.archive)
        build.rename(dest)
    verify(dest)
    print(f"Runtime {dest}, manifest SHA-256 {digest(manifest)}")


if __name__ == "__main__":
    main()
