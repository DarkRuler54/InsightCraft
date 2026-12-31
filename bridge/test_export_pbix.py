"""PBIX round trip using a separate writer and reader in the chosen virtual environment."""
from pathlib import Path
import json
import os
import subprocess
import sys
import tempfile
import unittest
import zipfile

import export_pbix as writer

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "setup"))
from preview import fixture, analytics_fixture

EXE = Path(os.environ.get("IC_TEST_EXE", ROOT / "target/release/InsightCraft.exe")).resolve()


def results(path):
    html = path.with_suffix(".html")
    subprocess.run([EXE, "--export-web", path, html, "--selector", "Gebiete", "Region"],
                   timeout=45, check=True)
    blob = html.read_text("utf-8").split('<script type="application/json" id="results">')[1].split('</script>')[0]
    return [[c["rows"] for p in v["pages"] for c in p["charts"]] for v in json.loads(blob)["views"]]


class WriterTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory(dir=ROOT / "target")
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.source = self.root / "Übung.icraft"
        self.pbix = self.root / "Export Ä.pbix"
        self.dest = self.root / "Import.icraft"
        self.book = fixture()
        self.book["bindings"] = [{"Odbc": ["PWD=local-fixture", "SELECT fixture_only"]}]
        self.source.write_text(json.dumps(self.book), encoding="utf-8")

    def command(self, *args, status=0):
        job = subprocess.run([EXE, *args, sys.executable], capture_output=True, timeout=120)
        self.assertEqual(job.returncode, status, (args[0], job.stderr[:300]))

    def test_import_model_and_all_visual_results(self):
        from pbixray import PBIXRay
        self.command("--export-pbix", self.source, self.pbix)
        with zipfile.ZipFile(self.pbix) as z:
            self.assertIsNone(z.testzip())
            self.assertNotIn("Connections", z.namelist())
            self.assertNotIn("DataModelSchema", z.namelist())
            self.assertGreater(len(z.read("DataModel")), 1000)
            report = json.loads(z.read("Report/Layout").decode("utf-16le"))
            self.assertEqual([len(s["visualContainers"]) for s in report["sections"]], [5, 2])
        with PBIXRay(str(self.pbix)) as model:
            self.assertEqual(len(model.dax_measures), 3)
            self.assertEqual(len(model.relationships), 1)
            self.assertEqual(len(model.get_table("Vertrieb")), 24)
            self.assertNotIn("local-fixture", str(model.power_query.to_dict()))
            self.assertNotIn("fixture_only", str(model.power_query.to_dict()))
        self.command("--import-pbix", self.pbix, self.dest)
        b = json.loads(self.dest.read_text("utf8"))
        self.assertEqual(len(b["links"]), 1)
        self.assertEqual(len(b["measures"]), 3)
        self.assertNotIn("bindings", b)
        before, after = results(self.source), results(self.dest)
        self.assertEqual(len(before), 5)
        self.assertEqual(len(before[0]), 7)
        self.assertEqual(after, before)

    def test_targets_and_legends(self):
        self.source.write_text(json.dumps(analytics_fixture()), encoding="utf8")
        self.command("--export-pbix", self.source, self.pbix)
        self.command("--import-pbix", self.pbix, self.dest)
        b = json.loads(self.dest.read_text("utf8"))
        options = [c["options"] for p in b["pages"] for c in p["charts"]]
        self.assertEqual([o.get("mode", 0) for o in options], [6, 9, 0, 5, 7, 8, 0])
        self.assertEqual([o.get("target") for o in options[:2]], [120000, 24000])
        self.assertEqual(results(self.source), results(self.dest))

    def test_views_survive_model_reordering(self):
        p = self.book["pages"][0]
        p["filters"] = [dict(table=0, col=0, op=0, term="Jan")]
        p["charts"][3].update(color=[33, 99, 174], labels=False, order=1)
        p["charts"][3]["options"].update(conditional=True, threshold=18000)
        self.source.write_text(json.dumps(self.book), encoding="utf-8")
        self.command("--export-pbix", self.source, self.pbix)
        self.command("--import-pbix", self.pbix, self.dest)
        b = json.loads(self.dest.read_text("utf8"))
        page = b["pages"][0]
        for rule, name, key in [(page["filters"][0], "Vertrieb", "Monat"),
                                (page["bookmarks"][1]["filters"][0], "Gebiete", "Region")]:
            t = b["tables"][rule["table"]]
            self.assertEqual((t["name"], t["columns"][rule["col"]]), (name, key))
        chart = page["charts"][3]
        self.assertEqual((chart["color"], chart["labels"], chart["order"]), ([33, 99, 174], False, 1))
        self.assertEqual(chart["options"]["threshold"], 18000)
        self.assertTrue(chart["options"]["conditional"])
        self.assertEqual(results(self.source), results(self.dest))

    def test_existing_file_and_wrong_extension_untouched(self):
        self.pbix.write_bytes(b"keep")
        self.command("--export-pbix", self.source, self.pbix, status=2)
        self.assertEqual(self.pbix.read_bytes(), b"keep")
        self.command("--export-pbix", self.source, self.dest, status=2)
        self.assertFalse(self.dest.exists())

    def test_empty_table_fails_without_partial_file(self):
        self.book["tables"][0]["rows"] = []
        self.source.write_text(json.dumps(self.book), encoding="utf-8")
        self.command("--export-pbix", self.source, self.pbix, status=2)
        self.assertFalse(self.pbix.exists())

    def test_unicode_null_and_text_id(self):
        t = self.book["tables"][0]
        t["rows"][0][0] = "März #1"
        t["rows"][0][2] = ""
        t["columns"].append("Artikel")
        for i, row in enumerate(t["rows"]):
            row.append(f"{i:04}")
        self.source.write_text(json.dumps(self.book), encoding="utf8")
        self.command("--export-pbix", self.source, self.pbix)
        self.command("--import-pbix", self.pbix, self.dest)
        b = json.loads(self.dest.read_text("utf8"))
        sales = next(t for t in b["tables"] if t["name"] == "Vertrieb")
        row = next(r for r in sales["rows"] if r[sales["columns"].index("Artikel")] == "0000")
        self.assertEqual(row[sales["columns"].index("Monat")], "März #1")
        self.assertEqual(row[sales["columns"].index("Umsatz")], "")

    def test_only_fixed_literals_allowed(self):
        with self.assertRaises(ValueError):
            writer.table_data(dict(partitions=[dict(mode="import", source=dict(
                type="m", expression=["let", 'File.Contents("example")']))]))
        with self.assertRaises(ValueError):
            writer.extract(b"")

    @unittest.skipUnless(os.environ.get("ICRAFT_PUBLIC_SAMPLES"), "Optional Microsoft sample")
    def test_opt_in_only_visible_table_keys(self):
        samples = Path(os.environ["ICRAFT_PUBLIC_SAMPLES"])
        source = samples / "bridge-Corporate Spend.pbix"
        if not source.exists():
            source = samples / "Corporate Spend.pbix"
        self.command("--import-pbix", source, self.dest)
        public = json.loads(self.dest.read_text("utf8"))
        self.command("--import-pbix-keys", source, self.source.with_name("keys.icraft"))
        enhanced = json.loads(self.source.with_name("keys.icraft").read_text("utf8"))
        self.assertEqual((len(public["links"]), len(public["measures"])), (2, 0))
        self.assertEqual((len(enhanced["links"]), len(enhanced["measures"])), (7, 15))
        self.assertEqual([t["name"] for t in public["tables"]], [t["name"] for t in enhanced["tables"]])
        self.assertEqual(sum(len(t["rows"]) for t in enhanced["tables"]), 167093)
        for link in enhanced["links"]:
            self.assertNotEqual(link["from"], link["to"])


if __name__ == "__main__":
    unittest.main()
