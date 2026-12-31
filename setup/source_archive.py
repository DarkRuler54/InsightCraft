"""Assemble the public sources from a narrow list, never from a working profile."""
from pathlib import Path
from zipfile import ZipFile, ZIP_DEFLATED
import tomllib
import json

from preview import captures, examples

APP = Path(__file__).resolve().parents[1]
OUT = APP / "dist"
VERSION = tomllib.loads((APP/"Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
PREFIX = f"InsightCraft-{VERSION}/"
FILES = [
    "setup/check_installer.py", "setup/test_web.cjs", "docs/training.icraft", "docs/reference17.json", "setup/test_local.py", "setup/scenarios.py",
    "DATEN17.md","MODELL17.md","DESIGN17.md","PRAXIS17.md","LOKAL17.md",
    "bridge/local_formats.py", "bridge/requirements-local.txt", "setup/Schedule-InsightCraft.ps1", "bridge/test_local_formats.py",
    "README.md", "LICENSE", "DATENSCHUTZ.md", "TESTBERICHT.md", "THIRD_PARTY.txt",
    "HANDBUCH.md", "MANUAL.en.md", "docs/RELEASE.md", "docs/RELEASE.en.md",
    "README.en.md", "CHANGELOG.md", "src/land.bin", "src/web.html",
    "bridge/import_pbix.py", "bridge/export_pbix.py", "bridge/requirements-export.txt", "bridge/test_export_pbix.py", "bridge/requirements.txt",
    "bridge/README.md", "bridge/test_import_pbix.py", ".github/workflows/windows.yml", ".gitignore", ".cargo/config.toml",
    "Cargo.toml", "Cargo.lock", "insight.rc", "build.rs",
    "setup/portable.md", "setup/README.md", "setup/InsightCraft.ico", "setup/InsightCraft.png",
    "setup/InsightCraft.iss", "setup/icon.ps1", "setup/build_release.py",
    "setup/notices.py", "setup/package.py", "setup/test_package.py", "setup/test_workflows.py",
    "setup/source_archive.py", "setup/release.py", "setup/preview.py",
]
FILES.extend(p.relative_to(APP).as_posix() for p in sorted((APP/"src").glob("*.rs")))


GALLERY = ["docs/SCREENSHOTS.md", "docs/SCREENSHOTS.en.md"]
GALLERY.extend(f"docs/{name}.png" for name, *_ in captures())
GALLERY.extend(f"docs/{name}" for name, _ in examples())
FILES.extend(GALLERY)


def _write(target, prefix, files, base=APP):
    members = {prefix + (APP / key).relative_to(base).as_posix(): APP / key for key in files}
    if len(members) != len(files):
        raise ValueError("Duplicate archive member")
    for path in members.values():
        if path.is_symlink() or not path.resolve(strict=True).is_relative_to(APP):
            raise ValueError(f"Unexpected source path {path.name}")
    with ZipFile(target, "w", ZIP_DEFLATED, compresslevel=9) as archive:
        for name, source in members.items():
            data = source.read_bytes()
            if str(Path.home()).encode().lower() in data.lower():
                raise ValueError(f"Local profile path in {name}")
            archive.writestr(name, data)
    with ZipFile(target) as archive:
        if archive.testzip() is not None or archive.namelist() != list(members):
            raise ValueError(f"Invalid archive {target.name}")
        for name, source in members.items():
            if archive.read(name) != source.read_bytes():
                raise ValueError(f"Invalid archive member {name}")
    print(f"{target.name} verified, {len(members)} files.")


def create():
    # A local work report must never replace a synthetic public example.
    for name, report in examples():
        if json.loads((APP / "docs" / name).read_text(encoding="utf-8")) != report:
            raise ValueError(f"Unexpected example contents in {name}")
    OUT.mkdir(exist_ok=True)
    _write(OUT / f"InsightCraft-{VERSION}-Source.zip", PREFIX, FILES)
    _write(OUT / f"InsightCraft-{VERSION}-Screenshots.zip",
           f"InsightCraft-{VERSION}-Screenshots/", GALLERY, APP / "docs")


if __name__ == "__main__":
    create()
