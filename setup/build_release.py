"""Build the distribution without embedding the builder's profile directory."""
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]


def flags():
    # Separate rustflags by unit separator so spaces in profile names are safe.
    result = ["-C", "target-feature=+crt-static"]
    for path, replacement in [(Path.home(), "/user"),
                               (Path(os.environ.get("CARGO_HOME", Path.home()/".cargo")), "/cargo"),
                               (ROOT, "/source")]:
        result.append(f"--remap-path-prefix={path}={replacement}")
    return "\x1f".join(result)


def check_private_paths(binary: Path) -> None:
    data = binary.read_bytes().lower()
    for path in [Path.home(), ROOT]:
        for text in (str(path), path.as_posix()):
            for encoding in ("utf-8", "utf-16-le"):
                if text.encode(encoding).lower() in data:
                    raise SystemExit("Das Programm enthält noch einen absoluten lokalen Buildpfad.")


if __name__ == "__main__":
    env = dict(os.environ, CARGO_ENCODED_RUSTFLAGS=flags())
    for operation in ("build", "test"):
        args = ["cargo", operation, "--locked", "--release"]
        if "--offline" in sys.argv:
            args.append("--offline")
        if operation == "test" and "--include-ignored" in sys.argv:
            args.extend(["--", "--include-ignored"])
        subprocess.run(args, cwd=ROOT, env=env, check=True)
    check_private_paths(ROOT / "target/release/InsightCraft.exe")
    print("Release und Tests abgeschlossen. Keine lokalen Profil- oder Projektpfade gefunden.")
