"""Black-box checks against the release EXE. Uses only synthetic local data."""
import base64
import csv
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
import zipfile

from preview import EXE, ROOT, fixture, analytics_fixture


class Workflows(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory(dir=ROOT / "target")
        self.addCleanup(temp.cleanup)
        self.work = Path(temp.name)
        self.source = self.work / "Vertrieb Ä.icraft"
        self.book = fixture()
        self.source.write_text(json.dumps(self.book, ensure_ascii=False), encoding="utf-8")

    def command(self, *args, expected=0):
        result = subprocess.run([EXE, *args], cwd=self.work, timeout=30, capture_output=True)
        self.assertEqual(result.returncode, expected, (args[0], result.stderr[:500]))

    def views(self, report, *options):
        destination = self.work / report.with_suffix(".html").name
        self.command("--export-web", report, destination, *options)
        html = destination.read_text("utf-8")
        payload = html.split('<script type="application/json" id="results">', 1)[1]
        return json.loads(payload.split("</script>", 1)[0])["views"]

    def test_dual_selector_and_extended_visual_round_trip(self):
        self.source.write_text(json.dumps(analytics_fixture()), encoding="utf-8")
        flags = ["--selector", "Gebiete", "Region", "--selector", "Vertrieb", "Monat"]
        self.command("--export-web", self.source, self.work / "duplicate.html", *flags[:3], *flags[:3], expected=2)
        self.command("--export-web", self.source, self.work / "third.html", *flags, *flags[:3], expected=2)
        views = self.views(self.source, *flags)
        self.assertEqual(len(views), 35)
        self.assertEqual([c["mode"] for p in views[0]["pages"] for c in p["charts"]], [6, 9, 0, 5, 7, 8, 0])
        self.assertEqual(views[0]["pages"][0]["charts"][0]["rows"][0][1], "118600")
        self.assertEqual(views[0]["pages"][0]["charts"][0]["target"], 120000)
        project, template = self.work / "Model", self.work / "Template.pbit"
        self.command("--export-model", self.source, project)
        self.command("--export-pbit", self.source, template)
        for src in (project / "InsightCraft.pbip", template):
            result = self.work / (src.stem + ".icraft")
            self.command("--import-embedded", src, result)
            self.assertEqual(self.views(result, *flags), views)

    def test_project_and_layout(self):
        project = self.work / "Power BI"
        self.command("--export-pbip", self.source, project)
        self.command("--export-pbip", self.source, project, expected=2)
        model = json.loads((project / "Results.SemanticModel/model.bim").read_text("utf-8"))
        self.assertEqual(len(model["model"]["tables"]), 7)
        for t, expected in zip(model["model"]["tables"], (118600, 81289, 37311)):
            expression = t["partitions"][0]["source"]["expression"]
            data = json.loads(base64.b64decode(expression[1].split('"')[1], validate=True))
            self.assertEqual(data[0][1], expected)
        target = self.work / "layout.icraft"
        self.command("--import-layout", project / "InsightCraft.pbip", target)
        layout = json.loads(target.read_text("utf-8"))
        self.assertEqual([len(page["charts"]) for page in layout["pages"]], [5, 2])
        self.assertFalse(any(t["rows"] for t in layout["tables"]))
        # A visual snapshot cannot be mistaken for an export of all source rows.
        bad = self.work / "no-embedded-data.icraft"
        self.command("--import-embedded", project / "InsightCraft.pbip", bad, expected=2)
        self.assertFalse(bad.exists())

    def test_model_and_template_restore_data_filters_bookmarks_and_measures(self):
        page = self.book["pages"][0]
        page["filters"] = page["bookmarks"][1]["filters"]
        # The operator's connection state must be ignored, even when supplied as JSON.
        self.book["bindings"] = [{"Odbc": ["PWD=local-fixture", "SELECT fixture_only"]}]
        self.source.write_text(json.dumps(self.book), encoding="utf-8")
        original = self.source.read_bytes()
        project, template = self.work / "Modell Ü", self.work / "Daten Ü.pbit"
        self.command("--export-model", self.source, project)
        self.command("--export-pbit", self.source, template)
        model = json.loads((project / "Results.SemanticModel/model.bim").read_text("utf-8"))
        with zipfile.ZipFile(template) as archive:
            self.assertIsNone(archive.testzip())
            self.assertNotIn("Connections", archive.namelist())
            self.assertNotIn("DataModel", archive.namelist())
            self.assertEqual(json.loads(archive.read("DataModelSchema").decode("utf-16le")), model)
        self.assertNotIn("local-fixture", json.dumps(model))
        self.assertNotIn("fixture_only", json.dumps(model))
        self.assertNotIn("dataSources", model["model"])
        self.assertEqual(len(model["model"]["tables"]), len(self.book["tables"]))
        expected = self.views(self.source)[0]["pages"]
        self.assertEqual(expected[0]["charts"][4]["rows"], [["Nord", "37090"]])
        for src in (project / "InsightCraft.pbip", template):
            with self.subTest(format=src.suffix):
                result = self.work / f"return-{src.suffix[1:]}.icraft"
                self.command("--import-embedded", src, result)
                self.command("--check-report", result)
                recovered = json.loads(result.read_text("utf-8"))
                for key in ("tables", "links", "measures"):
                    self.assertEqual(recovered[key], self.book[key])
                self.assertNotIn("bindings", recovered)
                self.assertEqual(recovered["pages"][0]["filters"], page["filters"])
                self.assertEqual(recovered["pages"][0]["bookmarks"], page["bookmarks"])
                # Check all seven visual results on the filtered and unfiltered pages.
                actual = self.views(result)[0]["pages"]
                for pages in (expected, actual):
                    self.assertEqual([len(p["charts"]) for p in pages], [5, 2])
                self.assertEqual([c["rows"] for p in actual for c in p["charts"]],
                                 [c["rows"] for p in expected for c in p["charts"]])
                result.write_bytes(b"existing report")
                self.command("--import-embedded", src, result, expected=2)
                self.assertEqual(result.read_bytes(), b"existing report")
        self.assertEqual(self.source.read_bytes(), original)
        for flag, target, sentinel in (("--export-model", project, project / "InsightCraft.pbip"),
                                       ("--export-pbit", template, template)):
            before = sentinel.read_bytes()
            self.command(flag, self.source, target, expected=2)
            self.assertEqual(sentinel.read_bytes(), before)

    def test_embedded_import_rejects_modified_m_and_corrupt_rows(self):
        project = self.work / "Model"
        self.command("--export-model", self.source, project)
        model_file = project / "Results.SemanticModel/model.bim"
        schema = json.loads(model_file.read_text("utf-8"))
        code = schema["model"]["tables"][1]["partitions"][0]["source"]["expression"]
        literal = code[1].split('"')[1]
        names, rows, types = json.loads(base64.b64decode(literal, validate=True))
        rows[0].pop()
        broken = base64.b64encode(json.dumps([names, rows, types]).encode()).decode()
        for index, value in ((-1, '    File.Contents("missing-local-fixture.csv")'),
                             (1, code[1].replace(literal, broken))):
            previous, code[index] = code[index], value
            model_file.write_text(json.dumps(schema), encoding="utf-8")
            output = self.work / "rejected.icraft"
            self.command("--import-embedded", project / "InsightCraft.pbip", output, expected=2)
            self.assertFalse(output.exists())
            code[index] = previous

    def test_thin_export_rebuilds_connection_and_excludes_rows(self):
        reference = self.work / "reference.pbix"
        target = self.work / "thin.pbix"
        catalog = "12345678-1000-4011-2020-666688888888"
        link = dict(ConnectionType="pbiServiceLive", PbiServiceModelId=42,
                    PbiModelVirtualServerName="sobe_wowvirtualserver",
                    PbiModelDatabaseName=catalog, ConnectionString="PWD=discard-this",
                    Other="discard-this")
        with zipfile.ZipFile(reference, "w") as archive:
            archive.writestr("Connections", json.dumps({"Connections": [link]}))
        self.book["tables"][0]["rows"][0][0] = "private-cell"
        self.source.write_text(json.dumps(self.book), encoding="utf-8")
        self.command("--export-thin", self.source, reference, target)
        with zipfile.ZipFile(target) as archive:
            self.assertIsNone(archive.testzip())
            self.assertTrue({"DataModel", "DataModelSchema", "DataMashup"}.isdisjoint(archive.namelist()))
            links = json.loads(archive.read("Connections"))["Connections"]
            self.assertEqual(len(links), 1)
            self.assertEqual(links[0]["PbiModelDatabaseName"], catalog)
            self.assertEqual(links[0]["PbiServiceModelId"], 42)
            for entry in archive.namelist():
                data = archive.read(entry)
                for marker in ("private-cell", "discard-this"):
                    for encoding in ("utf-8", "utf-16le"):
                        self.assertNotIn(marker.encode(encoding), data)
        result = self.work / "thin.icraft"
        self.command("--import-layout", target, result)
        layout = json.loads(result.read_text("utf-8"))
        self.assertEqual([len(p["charts"]) for p in layout["pages"]], [5, 2])
        self.assertFalse(any(t["rows"] for t in layout["tables"]))
        before = target.read_bytes()
        self.command("--export-thin", self.source, reference, target, expected=2)
        self.assertEqual(before, target.read_bytes())

    def test_thin_export_requires_one_valid_live_model(self):
        reference = self.work / "reference.pbix"
        target = self.work / "thin.pbix"
        item = dict(ConnectionType="pbiServiceLive", PbiServiceModelId=42,
                    PbiModelVirtualServerName="server", PbiModelDatabaseName="12345678-1111-2222-3333-444455556666")
        cases = {
            "missing": ([], False),
            "ambiguous": ([item, item], False),
            "embedded": ([item], True),
            "invalid catalog": ([dict(item, PbiModelDatabaseName="missing")], False),
            "other protocol": ([dict(item, ConnectionType="odbc")], False),
        }
        for case, (links, embedded) in cases.items():
            with self.subTest(case=case):
                with zipfile.ZipFile(reference, "w") as archive:
                    archive.writestr("Connections", json.dumps({"Connections": links}))
                    if embedded:
                        archive.writestr("DataModel", "local")
                self.command("--export-thin", self.source, reference, target, expected=2)
                self.assertFalse(target.exists())

    def test_audience_union_protects_totals_and_selector(self):
        allowed = {"Nord", "Süd"}
        audience = json.dumps(sorted(allowed), ensure_ascii=False)
        views = self.views(self.source, "--selector", "Gebiete", "Region",
                           "--audience-any", "Gebiete", "Region", audience)
        self.assertEqual(len(views), 3)
        self.assertEqual({v["label"] for v in views[1:]}, allowed)
        for view in views:
            scope = {view["label"]} if view["label"] is not None else allowed
            ids = {key for key, name in self.book["tables"][1]["rows"] if name in scope}
            total = sum(int(r[2]) for r in self.book["tables"][0]["rows"] if r[1] in ids)
            charts = view["pages"][0]["charts"]
            self.assertEqual(int(charts[0]["rows"][0][1]), total)
            self.assertEqual({r[0] for r in charts[4]["rows"]}, scope)
            self.assertEqual({r[0] for r in view["pages"][1]["charts"][1]["rows"]}, scope)

    def test_audience_union_rejects_ambiguous_or_empty_grants(self):
        target = self.work / "denied.html"
        for value in ([], ["Nord", "Nord"], ["Nord", ""], ["Nord", "missing"], [1], "Nord"):
            self.command("--export-web", self.source, target, "--audience-any", "Gebiete", "Region",
                         json.dumps(value), expected=2)
            self.assertFalse(target.exists())
        self.command("--export-web", self.source, target, "--audience-any", "Gebiete", "Region",
                     '["Nord"]', "--audience", "Gebiete", "Region", "West", expected=2)
        self.assertFalse(target.exists())

    def test_refresh_and_publish(self):
        original = self.source.read_bytes()
        manifest = self.work / "sources.json"
        updated = self.work / "new.icraft"
        sources = []
        for index, item in enumerate(self.book["tables"]):
            filename = f"data-{index}.csv"
            sources.append(dict(table=item["name"], path=filename))
            with (self.work / filename).open("w", newline="", encoding="utf-8") as stream:
                writer = csv.writer(stream, delimiter=";")
                writer.writerow(item["columns"])
                if index == 0:
                    item["rows"][0][2] = str(int(item["rows"][0][2]) + 500)
                writer.writerows(item["rows"])
        manifest.write_text(json.dumps(sources), encoding="utf-8-sig")
        self.command("--refresh-report", self.source, manifest, updated)
        self.assertEqual(self.source.read_bytes(), original)
        self.assertNotIn(b"data-0.csv", updated.read_bytes())
        self.command("--check-report", updated)
        self.assertEqual(len(json.loads(updated.read_text("utf-8"))["pages"][0]["bookmarks"]), 5)
        html = self.work / "new.html"
        self.command("--export-web", updated, html)
        self.assertIn(b"37811", html.read_bytes())
        self.command("--refresh-report", self.source, manifest, updated, expected=2)
        (self.work / "data-1.csv").write_bytes(b"Bad;Name\n0;0")
        failed = self.work / "invalid.icraft"
        self.command("--refresh-report", self.source, manifest, failed, expected=2)
        self.assertFalse(failed.exists())

    def test_local_refresh_across_twelve_periods_and_both_selectors(self):
        # A local workbook equivalent refreshed every month. Use integer cents as oracle.
        source = self.source
        original = source.read_bytes()
        manifest = self.work / "Quellen.json"
        manifest.write_text(json.dumps([{"table": "Vertrieb", "path": "Monat Ä.csv"}]), "utf8")
        for i in range(12):
            rows = [r[:] for r in self.book["tables"][0]["rows"]]
            for j, r in enumerate(rows):
                r[2] = str(int(r[2]) + (i + 1) * (j + 1))
            with (self.work / "Monat Ä.csv").open("w", encoding="utf-8-sig", newline="") as stream:
                writer = csv.writer(stream, delimiter=";")
                writer.writerow(["Monat", "ID", "Umsatz", "Kosten"])
                writer.writerows(rows)
            out = self.work / f"Jahr Ä {i:02}.icraft"
            self.command("--refresh-report", source, manifest, out)
            self.command("--check-report", out)
            views = self.views(out, "--selector", "Gebiete", "Region", "--selector", "Vertrieb", "Monat")
            self.assertEqual(len(views), 35)
            months = [None] + sorted({r[0] for r in rows})
            regions = {name: key for key, name in self.book["tables"][1]["rows"]}
            for view in views:
                region = regions.get(view["label"])
                month = months[view["keys"][1]]
                selected = [r for r in rows if (not region or r[1] == region) and (not month or r[0] == month)]
                sales = sum(int(r[2]) for r in selected)
                costs = sum(int(r[3]) for r in selected)
                cards = view["pages"][0]["charts"][:3]
                self.assertEqual([int(c["rows"][0][1]) for c in cards], [sales, costs, sales-costs])
            self.assertNotIn("Monat Ä.csv", out.read_text("utf8"))
            source = out
        self.assertEqual(self.source.read_bytes(), original)

    def test_readonly_inputs_and_unicode_folder_preserve_originals(self):
        folder = self.work / "Analyse München #1"
        folder.mkdir()
        report = folder / "Daten & Kosten 東京.icraft"
        initial = self.source.read_bytes()
        report.write_bytes(initial)
        report.chmod(0o444)
        try:
            self.command("--check-report", report)
            target = folder / "Erlöse & Ausgaben.html"
            self.command("--export-web", report, target)
            first = target.read_bytes()
            self.command("--export-web", report, target, expected=2)
            self.assertEqual(target.read_bytes(), first)
            self.assertEqual(report.read_bytes(), initial)
            self.assertEqual({p.name for p in folder.iterdir()}, {report.name, target.name})
        finally:
            report.chmod(0o666)

    def test_incomplete_files_fail_without_an_export(self):
        for i, contents in enumerate([b"", b"{}", b"null", self.source.read_bytes()[:130], b'{"version":9000}']):
            broken = self.work / f"broken {i}.icraft"
            html = self.work / f"broken {i}.html"
            broken.write_bytes(contents)
            self.command("--check-report", broken, expected=2)
            self.command("--export-web", broken, html, expected=2)
            self.assertFalse(html.exists())
            self.assertEqual(broken.read_bytes(), contents)

    def test_related_measure_and_audience(self):
        self.book["pages"][0]["charts"][0]["options"]["measure"] = "[Umsatz Nord]"
        self.source.write_text(json.dumps(self.book), encoding="utf-8")
        expected = sum(int(r[2]) for r in self.book["tables"][0]["rows"] if r[1] == "1")
        for region in ("Nord", "West"):
            path = self.work / f"{region}.html"
            self.command("--export-web", self.source, path, "--audience", "Gebiete", "Region", region)
            self.assertEqual(str(expected) in path.read_text("utf-8"), region == "Nord")
        self.book["tables"][1]["rows"].append(["1", "West"])
        self.source.write_text(json.dumps(self.book), encoding="utf-8")
        target = self.work / "ambiguous.html"
        self.command("--export-web", self.source, target, "--audience", "Gebiete", "Region", "West", expected=2)
        self.assertFalse(target.exists())


if __name__ == "__main__":
    unittest.main()
