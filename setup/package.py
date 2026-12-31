"""Verify and package the already built Windows release. Does not launch setup."""

import hashlib
import os
from pathlib import Path
import re
import struct
import shutil
import argparse
from urllib.parse import urlsplit
import subprocess
import tempfile
import tomllib
from build_release import check_private_paths


HERE = Path(__file__).resolve().parent
APP = HERE.parent
PROGRAM_FILES = Path(os.environ.get("ProgramW6432", r"C:\Program Files"))
COMPILER = PROGRAM_FILES / "Inno Setup 7" / "ISCC.exe"
OUTPUT = HERE / "dist"
SETUP = "InsightCraft-Setup-x64.exe"
TOOLS = [
    "bridge/import_pbix.py", "bridge/export_pbix.py", "bridge/requirements-export.txt",
    "bridge/requirements.txt", "bridge/local_formats.py", "bridge/requirements-local.txt",
    "bridge/README.md",
]


def verify_x64_gui(path: Path) -> None:
    with path.open("rb") as stream:
        if stream.read(2) != b"MZ":
            raise SystemExit(f"Keine Windows-Anwendung: {path.name}")
        stream.seek(0x3C)
        pe_offset, = struct.unpack("<I", stream.read(4))
        stream.seek(pe_offset)
        if stream.read(6) != b"PE\0\0\x64\x86":
            raise SystemExit(f"Keine x64-Anwendung: {path.name}")
        stream.seek(pe_offset + 24 + 68)
        if stream.read(2) != b"\x02\x00":
            raise SystemExit(f"Keine GUI-Anwendung: {path.name}")


def verify_dependencies(path: Path) -> None:
    # Read import names without running or loading the application.
    root = PROGRAM_FILES / "Microsoft Visual Studio"
    tools = sorted(root.glob("*/*/VC/Tools/MSVC/*/bin/Hostx64/x64/dumpbin.exe"))
    if not tools:
        raise SystemExit("Das x64-Werkzeug dumpbin aus Visual Studio fehlt.")
    report = subprocess.check_output([tools[-1], "/nologo", "/dependents", path])
    names = {line.strip().decode("ascii").lower() for line in report.splitlines()
             if line.strip().lower().endswith(b".dll")}
    if not names:
        raise SystemExit("Die DLL-Abhängigkeiten konnten nicht ermittelt werden.")
    print(f"{path.name} DLLs: {', '.join(sorted(names))}")
    # No redistributable DLLs are needed when the MSVC runtime is linked statically.
    system = Path(os.environ["SystemRoot"]) / "System32"
    unsupported = {n for n in names if not n.startswith(("api-ms-win-", "ext-ms-win-"))
                   and (n.startswith(("msvcp1", "vcruntime", "vcomp1", "concrt1"))
                        or not (system / n).is_file())}
    if unsupported:
        raise SystemExit("Nicht mitgelieferte DLLs: " + ", ".join(sorted(unsupported)))


class Signer:
    """Sign using a specific existing certificate in CurrentUser/My. No PFX or password."""
    def __init__(self, tool: Path, thumbprint: str, server: str):
        self.tool = tool
        self.thumbprint = thumbprint.replace(" ", "").upper()
        self.server = server
        if not tool.is_absolute() or tool.name.lower() != "signtool.exe" or not tool.is_file():
            raise SystemExit("Supply an absolute path to the Windows SDK signtool.exe")
        if not re.fullmatch(r"[A-F0-9]{40}", self.thumbprint):
            raise SystemExit("Expected the certificate's 40-character thumbprint")
        url = urlsplit(server)
        if (url.scheme not in ("https", "http") or not url.hostname or url.username is not None
                or url.fragment or any(x.isspace() for x in server)):
            raise SystemExit("Specify your provider's RFC 3161 timestamp URL")

    def sign(self, path: Path):
        subprocess.run([self.tool, "sign", "/sha1", self.thumbprint, "/fd", "SHA256",
                        "/tr", self.server, "/td", "SHA256", path], check=True)
        # SignTool returns a nonzero warning for a missing timestamp with /tw.
        subprocess.run([self.tool, "verify", "/pa", "/all", "/tw", path], check=True)


def package(signer: Signer | None = None) -> None:
    if not COMPILER.is_file():
        raise SystemExit("Inno Setup 7 mit deutscher Übersetzung ist erforderlich.")
    version = tomllib.loads((APP / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version):
        raise SystemExit("Für das Setup wird eine dreiteilige Versionsnummer benötigt.")
    exe = APP / "target" / "release" / "InsightCraft.exe"
    for required in (exe, APP / "LICENSE", APP / "DATENSCHUTZ.md", APP / "THIRD_PARTY.txt", *(APP / item for item in TOOLS)):
        if not required.is_file() or not required.stat().st_size:
            raise SystemExit(f"Datei fehlt oder ist leer: {required}")
    verify_x64_gui(exe)
    check_private_paths(exe)
    verify_dependencies(exe)
    OUTPUT.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=OUTPUT) as tmp:
        app = exe
        if signer:
            app = Path(tmp) / "InsightCraft.exe"
            shutil.copyfile(exe, app)
            signer.sign(app)
            verify_x64_gui(app)
        subprocess.run([COMPILER, "/Q", f"/DReleaseVersion={version}", f"/O{tmp}",
                        f"/DAppExecutable={app}", HERE / "InsightCraft.iss"], check=True)
        installer = Path(tmp) / SETUP
        if signer:
            signer.sign(installer)
        verify_x64_gui(installer)
        verify_dependencies(installer)
        with installer.open("rb") as stream:
            digest = hashlib.file_digest(stream, "sha256").hexdigest()
        installer.replace(OUTPUT / SETUP)
    print(f"InsightCraft {version}  {OUTPUT / SETUP}\nSHA-256 {digest}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--signtool", type=Path)
    parser.add_argument("--thumbprint")
    parser.add_argument("--timestamp-url")
    opts = parser.parse_args()
    settings = [opts.signtool, opts.thumbprint, opts.timestamp_url]
    if any(v is not None for v in settings) and not all(settings):
        parser.error("--signtool, --thumbprint and --timestamp-url must be specified together")
    package(Signer(*settings) if all(settings) else None)
