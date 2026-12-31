"""Collect notices from the exact Cargo build tree, without network access."""

import html
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import textwrap

APP = Path(__file__).resolve().parents[1]
TARGET = "x86_64-pc-windows-msvc"


def command(*args):
    return subprocess.check_output(args, cwd=APP).decode("utf-8").strip()


def dependencies():
    meta = json.loads(command("cargo", "metadata", "--locked", "--offline",
                              "--format-version", "1", "--filter-platform", TARGET))
    # Metadata also lists optional crates not enabled by this release.
    tree = command("cargo", "tree", "--locked", "--offline", "--target", TARGET,
                   "--prefix", "none", "--edges", "normal,build", "--format", "{p}")
    required = {tuple(line.split()[:2]) for line in tree.splitlines()}
    selected = [pkg for pkg in meta["packages"]
                if (pkg["name"], "v" + pkg["version"]) in required]
    if len(required) != len(selected):
        raise SystemExit("Paketliste und Cargo-Metadaten weichen voneinander ab.")
    return [pkg for pkg in selected if pkg["id"] != meta["resolve"]["root"]]


def font_copyright(font):
    """Read copyright notices (name ID 0) directly from a bundled TrueType font."""
    data = font.read_bytes()
    tables, = struct.unpack_from(">H", data, 4)
    for i in range(tables):
        tag, offset = struct.unpack_from(">4s4xI", data, 12 + i * 16)
        if tag != b"name":
            continue
        count, start = struct.unpack_from(">HH", data, offset + 2)
        names = set()
        for j in range(count):
            platform, _, _, key, size, pos = struct.unpack_from(">6H", data, offset + 6 + 12 * j)
            if key == 0:
                pos += offset + start
                enc = "mac_roman" if platform == 1 else "utf-16-be"
                names.add(data[pos:pos + size].decode(enc).strip())
        return "\n".join(sorted(names))
    raise ValueError(f"Fehlende Namenstabelle in {font.name}")


def read(path):
    return path.read_text(encoding="utf-8-sig").strip()


def extra_texts(folder, name):
    if name == "epaint_default_fonts":
        fonts = folder / "fonts"
        for path in sorted(fonts.glob("*.txt")):
            yield "fonts/" + path.name, read(path)
        for path in sorted(fonts.glob("*.ttf")):
            copyright_text = font_copyright(path)
            if copyright_text:
                yield "fonts/" + path.name, copyright_text
    if name in {"khronos_api", "gl_generator"}:
        source = folder / ("lib.rs" if name == "gl_generator" else "src/lib.rs")
        notice = read(source).split("\n\n", 1)[0]
        if notice.startswith("// Copyright"):
            yield "gl-rs", "\n".join(line.removeprefix("//").lstrip() for line in notice.splitlines())
    if name == "khronos_api":
        registry = read(folder / "api_egl/api/egl.xml")
        yield "EGL", textwrap.dedent(registry.split("<!--", 1)[1].split("-->", 1)[0]).strip()
        for api in ("gl", "wgl"):
            registry = read(folder / ("api/xml/" + api + ".xml"))
            yield api.upper(), registry.split("<comment>", 1)[1].split("-----", 1)[0].strip()


def generate():
    packages = dependencies()
    roots = {p["name"]: Path(p["manifest_path"]).parent for p in packages}
    by_text = {}
    index = []
    fallback = []

    def reference(label, body):
        if not body:
            raise SystemExit(f"Leerer Lizenztext für {label}")
        return f"{label} [{by_text.setdefault(body, len(by_text) + 1)}]"

    for pkg in packages:
        name, version, license_id = pkg["name"], pkg["version"], pkg["license"]
        folder = Path(pkg["manifest_path"]).parent
        files = {f for f in folder.iterdir()
                 if re.match(r"^(licen[cs]e|unlicense|copying|copyright|notice)", f.name, re.I)
                 and f.is_file()}
        if pkg["license_file"]:
            files.add(folder / pkg["license_file"])
        refs = [reference(file.name, read(file)) for file in sorted(files)]
        if not files:
            # Use a locally included copy of the standardized license named by the crate.
            if license_id == "BSL-1.0":
                src, text_id = roots["error-code"] / "LICENSE", "BSL-1.0"
            elif license_id and "Apache-2.0" in license_id:
                src, text_id = roots["ab_glyph"] / "LICENSE", "Apache-2.0"
            else:
                raise SystemExit(f"Lizenztext manuell ergänzen für {name} {version}")
            refs.append(reference(text_id + " (Standardtext)", read(src)))
            fallback.append(name)
        refs += [reference(key, text) for key, text in extra_texts(folder, name)]
        index.append(f"{name} {version}  |  {license_id or 'Lizenzdatei'}")
        index.append(f"  https://crates.io/crates/{name}/{version}")
        if not files and pkg["authors"]:
            authors = [author.split("<", 1)[0].strip() for author in pkg["authors"]]
            index.append("  " + ", ".join(authors))
        index.extend(("  " + " / ".join(refs), ""))

    doc = Path(command("rustc", "--print", "sysroot")) / "share/doc/rust"
    index.append("Rust-Standardbibliothek  |  " + command("rustc", "--version"))
    for filename in ("Apache-2.0.txt", "MIT.txt"):
        index.append("  " + reference(filename, read(doc / "licenses" / filename)))
    rust_html = read(doc / "COPYRIGHT-library.html").split("<body>", 1)[1]
    rust_text = html.unescape(re.sub(r"<[^>]+>", "", rust_html))
    rust_text = re.sub(r"\n(?:[ \t]*\n)+", "\n\n", rust_text).strip()
    index.extend(("  " + reference("COPYRIGHT-library", rust_text), ""))
    program_files = Path(os.environ.get("ProgramW6432", r"C:\Program Files"))
    index.append(reference("Inno Setup 7", read(program_files / "Inno Setup 7/license.txt")))
    index.extend(("", "LIZENZTEXTE UND HINWEISE", ""))
    for body, number in by_text.items():
        index.extend((f"[{number}]", body, ""))
    preface = [
        "INSIGHTCRAFT  |  HINWEISE ZU SOFTWARE DRITTER",
        "",
        "Optionaler PBIX-Import über PBIXRay 0.15.6 (separat zu installieren).",
        "https://github.com/Hugoberry/pbixray",
        "Optionaler PBIX-Export über pbix-mcp 0.9.154 (MIT, separat zu installieren).",
        "https://pypi.org/project/pbix-mcp/0.9.154/",
        "Das Setup enthält weder Python noch die beiden Bibliotheken oder deren Abhängigkeiten.",
        "",
        "Offline-Kartenumrisse aus Natural Earth, 1:110m Land (Public Domain).",
        "Made with Natural Earth. Coordinates quantized to 16-bit image space.",
        "https://www.naturalearthdata.com/downloads/110m-physical-vectors/110m-land/",
        "https://www.naturalearthdata.com/about/terms-of-use/",
        "",
        f"Die Windows-Version für {TARGET} verwendet beim Bau oder zur Laufzeit",
        f"{len(packages)} Cargo-Pakete. Die Angaben zu den Lizenzen stammen aus den jeweiligen",
        "Paketmetadaten. Die Nummern verweisen auf die folgenden Texte. Identische",
        "Texte sind einmal aufgeführt. Bei fehlender Lizenzdatei ist der verwendete",
        "Standardtext ausdrücklich gekennzeichnet. Die Schriften stehen unter",
        "epaint_default_fonts. Hinweise zu Rust und Inno Setup folgen der Paketliste.",
        "",
    ]
    (APP / "THIRD_PARTY.txt").write_text("\n".join(preface + index), encoding="utf-8", newline="\n")
    print(f"{len(packages)} packages, {len(by_text)} distinct notices")
    print(f"{len(fallback)} standardized license references: {', '.join(fallback)}")


if __name__ == "__main__":
    generate()
