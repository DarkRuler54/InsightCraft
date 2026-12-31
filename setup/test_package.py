"""Exercise packaging with an isolated, disposable program. Never run the installer."""

from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import package


class PackageTests(unittest.TestCase):
    def test_install_scope_and_fixed_location(self):
        source = (package.HERE / "InsightCraft.iss").read_text(encoding="utf-8").lower()
        self.assertIn("\nprivilegesrequired=lowest\n", source)
        self.assertIn("\nprivilegesrequiredoverridesallowed=dialog\n", source)
        self.assertIn("\nusepreviousprivileges=yes\n", source)
        self.assertIn("\ndefaultdirname={autopf}\\insightcraft\n", source)
        self.assertIn("\nusepreviousappdir=no\n", source)
        self.assertIn("\ndisabledirpage=yes\n", source)
        self.assertIn("isadmininstallmode and not isadmin", source)
        self.assertIn(r"comparetext(expandconstant('{app}'), expandconstant('{autopf}\insightcraft')) <> 0", source)
        self.assertNotIn("[run]", source)
        self.assertNotIn("[uninstalldelete]", source)
        self.assertNotIn("{localappdata}", source)

    def test_registry_and_viewer_follow_install_scope(self):
        script = (package.HERE / "InsightCraft.iss").read_text(encoding="utf-8")
        roots = [line.split(";")[0] for line in script.splitlines() if line.startswith("Root:")]
        self.assertEqual(roots, ["Root: HKA"] * 8)
        self.assertIn(r'Name: "{autoprograms}\InsightCraft";', script)
        self.assertIn(r'Name: "{autodesktop}\InsightCraft";', script)
        viewer = next(line for line in script.splitlines() if "InsightCraft Viewer" in line)
        self.assertIn(r'Name: "{autoprograms}\InsightCraft Viewer"', viewer)
        self.assertIn(r'Filename: "{app}\InsightCraft.exe"', viewer)
        self.assertIn('Parameters: "--viewer"', viewer)
        self.assertNotIn("{commondesktop}", script)
        self.assertNotIn("{commonprograms}", script)

    def test_native_and_zip_packages_share_format_tools(self):
        script = (package.HERE / "InsightCraft.iss").read_text(encoding="utf-8")
        expected = {r'..\bridge' + "\\" + Path(item).name for item in package.TOOLS}
        files = [line for line in script.splitlines() if line.startswith(r'Source: "..\bridge')]
        self.assertEqual({line.split('"')[1] for line in files}, expected)
        self.assertTrue(all(r'DestDir: "{app}\Tools\PBIX"' in line for line in files))
        self.assertIn("bridge/local_formats.py", package.TOOLS)
        self.assertIn("bridge/requirements-local.txt", package.TOOLS)

    def test_local_install_with_open_with_and_no_server_tools(self):
        script = (package.HERE / "InsightCraft.iss").read_text(encoding="utf-8")
        files = script.split("[Files]")[1].split("[Registry]")[0]
        for name in ("Cloud", "Portal"):
            self.assertNotIn(name, files)
        self.assertTrue(all(x.startswith("bridge/") for x in package.TOOLS))
        self.assertIn(r".icraft\OpenWithProgids", script)
        self.assertIn(r".ictemplate\OpenWithProgids", script)
        self.assertEqual(script.count("Check: RetiredCopy("), 4)
        self.assertIn("GetSHA256OfFile(Target)", script)
        self.assertNotIn("filesandordirs", script.lower())

    def test_reject_external_runtime(self):
        imports = b"    kernel32.dll\r\n    VCRUNTIME140.dll\r\n"
        with patch("subprocess.check_output", return_value=imports):
            with self.assertRaisesRegex(SystemExit, "vcruntime140.dll"):
                package.verify_dependencies(Path("fixture.exe"))

    def test_signing_requires_explicit_identity_and_timestamp(self):
        with tempfile.TemporaryDirectory() as tmp:
            tool = Path(tmp) / "signtool.exe"
            tool.touch()
            with self.assertRaises(SystemExit):
                package.Signer(tool, "not-a-thumbprint", "https://example.invalid")
            with self.assertRaises(SystemExit):
                package.Signer(tool, "A"*40, "file:///test")
            signer = package.Signer(tool, "B"*40, "https://example.invalid")
            with patch("subprocess.run") as run:
                signer.sign(Path(tmp) / "test.exe")
                self.assertEqual(len(run.call_args_list), 2)
                sign, verify = [call.args[0] for call in run.call_args_list]
                self.assertEqual(sign[1:10], ["sign", "/sha1", "B"*40, "/fd", "SHA256",
                                               "/tr", "https://example.invalid", "/td", "SHA256"])
                self.assertEqual(verify[1:5], ["verify", "/pa", "/all", "/tw"])
                self.assertTrue(all(call.kwargs["check"] for call in run.call_args_list))

    def test_fixture(self):
        with tempfile.TemporaryDirectory(prefix="setup test ", dir=package.HERE) as tmp:
            root = Path(tmp)
            work = root / "setup"
            work.mkdir()
            for name in ("InsightCraft.iss", "InsightCraft.ico"):
                shutil.copyfile(package.HERE / name, work / name)
            (root / "Cargo.toml").write_text('[package]\nversion = "1.7.1"\n')
            exe = root / "target" / "release" / "InsightCraft.exe"
            exe.parent.mkdir(parents=True)
            (root / "fixture.rs").write_text('#![windows_subsystem = "windows"]\nfn main() {}')
            subprocess.run(["rustc", "-C", "target-feature=+crt-static", "-C", "debuginfo=0",
                            "-o", exe, "fixture.rs"], cwd=root, check=True)
            with patch.multiple(package, APP=root, HERE=work, OUTPUT=work / "dist"):
                with self.assertRaisesRegex(SystemExit, "LICENSE"):
                    package.package()
                for name in ("LICENSE", "DATENSCHUTZ.md", "THIRD_PARTY.txt", *package.TOOLS):
                    (root / name).parent.mkdir(exist_ok=True, parents=True)
                    (root / name).write_text("Test")
                package.package()
                self.assertEqual(list(package.OUTPUT.iterdir()), [package.OUTPUT / package.SETUP])
                # Exercise the staged build without an identity, network or actual signing.
                with patch.object(package.Signer, "sign") as signing:
                    package.package(object_signer := object.__new__(package.Signer))
                    paths = [call.args[0] for call in signing.call_args_list]
                    self.assertEqual([p.name for p in paths], ["InsightCraft.exe", package.SETUP])
                    self.assertNotEqual(paths[0], exe)
                before = (package.OUTPUT / package.SETUP).read_bytes()
                with patch.object(package.Signer, "sign", side_effect=[None, RuntimeError("verification")]):
                    with self.assertRaises(RuntimeError):
                        package.package(object_signer)
                self.assertEqual((package.OUTPUT / package.SETUP).read_bytes(), before)
                with exe.open("r+b") as stream:
                    stream.write(b"!!")
                with self.assertRaisesRegex(SystemExit, "Windows-Anwendung"):
                    package.package()


if __name__ == "__main__":
    unittest.main()
