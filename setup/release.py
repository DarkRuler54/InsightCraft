"""Assemble the tested installer and public sources without rebuilding the EXE."""
from hashlib import file_digest
from pathlib import Path
import shutil
import subprocess

import package
import scenarios
import json
from preview import fixture, analytics_fixture
import source_archive as src


def sha(path: Path) -> str:
    with path.open("rb") as stream:
        return file_digest(stream, "sha256").hexdigest()


def check_version(path: Path) -> None:
    version = subprocess.check_output([
        "powershell.exe", "-NoProfile", "-NonInteractive", "-Command",
        "(Get-Item -LiteralPath '" + str(path).replace("'", "''") + "').VersionInfo.FileVersion"
    ], text=True).strip()
    if version != f"{src.VERSION}.0":
        raise SystemExit(f"Wrong version on {path.name}: {version}")


def assemble(pbix_python: Path | None = None) -> None:
    name = f"InsightCraft-{src.VERSION}"
    installer = package.OUTPUT / package.SETUP
    exe = src.APP / "target/release/InsightCraft.exe"
    for binary in (exe, installer):
        package.verify_x64_gui(binary)
        check_version(binary)
    for dependency in (exe, package.HERE / "InsightCraft.iss", package.HERE / "InsightCraft.ico",
                       src.APP / "LICENSE", src.APP / "THIRD_PARTY.txt", src.APP / "DATENSCHUTZ.md", *(src.APP / item for item in package.TOOLS)):
        if dependency.stat().st_mtime_ns > installer.stat().st_mtime_ns:
            raise SystemExit(f"Rebuild setup after changing {dependency.name}")
    src.create()
    setup = src.OUT / f"{name}-Setup-x64.exe"
    shutil.copyfile(installer, setup)
    if sha(installer) != sha(setup):
        raise SystemExit("Installer verification failed")
    files = [setup, src.OUT / f"{name}-Source.zip", src.OUT / f"{name}-Screenshots.zip"]
    for path in ["setup/Schedule-InsightCraft.ps1","LOKAL17.md","DATEN17.md","DESIGN17.md","MODELL17.md","PRAXIS17.md"]:
        item=src.OUT / Path(path).name
        shutil.copyfile(src.APP / path,item)
        files.append(item)
    # Installation-free distribution. Include the same local-only application payload.
    from zipfile import ZipFile, ZIP_DEFLATED
    portable = src.OUT / f"{name}-Windows-x64.zip"
    payload = {"InsightCraft.exe": exe, "LICENSE.txt": src.APP / "LICENSE",
               "Datenschutz.txt": src.APP / "DATENSCHUTZ.md",
               "THIRD_PARTY.txt": src.APP / "THIRD_PARTY.txt",
               "README.md": src.APP / "setup/portable.md"}
    for relative in package.TOOLS:
        if not relative.startswith("bridge/"):
            raise SystemExit("Unexpected non-local tool")
        payload["Tools/PBIX/" + Path(relative).name] = src.APP / relative
    with ZipFile(portable, "w", ZIP_DEFLATED, compresslevel=9) as archive:
        for relative, source in payload.items():
            archive.write(source, f"{name}/{relative}")
    with ZipFile(portable) as archive:
        if archive.testzip() is not None or len(archive.namelist()) != len(payload):
            raise SystemExit("Invalid installation-free distribution")
        for relative, source in payload.items():
            if archive.read(f"{name}/{relative}") != source.read_bytes():
                raise SystemExit("Installation-free distribution differs from build")
    files.append(portable)
    for item in ["TESTBERICHT.md", "CHANGELOG.md", "DATENSCHUTZ.md", "LICENSE"]:
        shutil.copyfile(src.APP / item, src.OUT / item)
        files.append(src.OUT / item)
    example = src.OUT / f"{name}-Beispiel-Vertrieb.icraft"
    example.write_text(json.dumps(fixture(), ensure_ascii=False), encoding="utf-8")
    files.append(example)
    # Export into a new directory. No overwriting from the application command line.
    import tempfile
    with tempfile.TemporaryDirectory(dir=src.OUT) as tmp:
        for suffix in ("pdf","pptx","svg"):
            rendered = Path(tmp) / f"{name}-Beispiel-Vertrieb.{suffix}"
            subprocess.run([exe, "--print", example, rendered],check=True,timeout=120)
            files.append(rendered.replace(src.OUT / rendered.name))
        web = Path(tmp) / f"{name}-Beispiel-Vertrieb.html"
        subprocess.run([exe, "--export-web", example, web, "--selector", "Gebiete", "Region"],
                       check=True, timeout=90)
        if b"37311" not in web.read_bytes():
            raise SystemExit("Incorrect sample result")
        files.append(web.replace(src.OUT / web.name))
        analysis = Path(tmp) / f"{name}-Analyse.icraft"
        analysis.write_text(json.dumps(analytics_fixture(), ensure_ascii=False), encoding="utf-8")
        dashboard = analysis.with_suffix(".html")
        subprocess.run([exe, "--export-web", analysis, dashboard, "--selector", "Gebiete", "Region",
                        "--selector", "Vertrieb", "Monat"], check=True, timeout=90)
        payload = dashboard.read_text("utf8").split('id="results">')[1].split('</script>')[0]
        if len(json.loads(payload)["views"]) != 35:
            raise SystemExit("Incorrect selector combinations")
        files.extend([analysis.replace(src.OUT / analysis.name), dashboard.replace(src.OUT / dashboard.name)])
        project = Path(tmp) / "Projekt"
        subprocess.run([exe, "--export-pbip", example, project], check=True, timeout=90)
        subprocess.run([exe, "--import-layout", project / "InsightCraft.pbip", Path(tmp) / "check.icraft"],
                       check=True, timeout=90)
        layout = json.loads((Path(tmp) / "check.icraft").read_text(encoding="utf-8"))
        if [len(page["charts"]) for page in layout["pages"]] != [5, 2]:
            raise SystemExit("Incorrect project layout")
        archive = shutil.make_archive(str(Path(tmp) / f"{name}-Beispiel-PBIP"), "zip", project)
        files.append(Path(archive).replace(src.OUT / Path(archive).name))
        model = Path(tmp) / "Modell"
        template = Path(tmp) / f"{name}-Modell.pbit"
        subprocess.run([exe, "--export-model", example, model], check=True, timeout=90)
        subprocess.run([exe, "--export-pbit", example, template], check=True, timeout=90)
        original = json.loads(example.read_text(encoding="utf-8"))
        for path in (model / "InsightCraft.pbip", template):
            result = Path(tmp) / f"model-{path.suffix[1:]}.icraft"
            subprocess.run([exe, "--import-embedded", path, result], check=True, timeout=90)
            subprocess.run([exe, "--check-report", result], check=True, timeout=90)
            restored = json.loads(result.read_text(encoding="utf-8"))
            if (any(original[key] != restored[key] for key in ("tables", "links", "measures"))
                    or [len(page["charts"]) for page in restored["pages"]] != [5, 2]):
                raise SystemExit(f"Model round trip failed for {path.name}")
        archive = Path(shutil.make_archive(str(Path(tmp) / f"{name}-Modell-PBIP"), "zip", model))
        files.extend([archive.replace(src.OUT / archive.name), template.replace(src.OUT / template.name)])
        if pbix_python is not None:
            pbix = Path(tmp) / f"{name}-Modell.pbix"
            back = Path(tmp) / "pbix.icraft"
            subprocess.run([exe, "--export-pbix", example, pbix, pbix_python], check=True, timeout=120)
            subprocess.run([exe, "--import-pbix", pbix, back, pbix_python], check=True, timeout=120)
            restored = json.loads(back.read_text(encoding="utf-8"))
            if (len(restored["tables"]) != 2 or len(restored["links"]) != 1
                    or len(restored["measures"]) != 3 or sum(len(t["rows"]) for t in restored["tables"]) != 28
                    or [len(page["charts"]) for page in restored["pages"]] != [5, 2]):
                raise SystemExit("Incorrect embedded PBIX model")
            files.append(pbix.replace(src.OUT / pbix.name))
        elif (src.OUT / f"{name}-Modell.pbix").exists():
            raise SystemExit("Previous sample exists. Use --pbix-python or a clean dist directory.")
    files.append(scenarios.build(exe, src.OUT / f"{name}-Praxis.zip"))
    sums = "".join(f"{sha(p)}  {p.name}\n" for p in files)
    (src.OUT / "SHA256SUMS.txt").write_text(sums, encoding="ascii", newline="\n")
    print(sums, end="")


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pbix-python", type=Path, help="Trusted local interpreter with requirements-export.txt")
    args = parser.parse_args()
    assemble(args.pbix_python.resolve(strict=True) if args.pbix_python else None)
