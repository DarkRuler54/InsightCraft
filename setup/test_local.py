"""Black-box tests, including independently measured Power BI Desktop values."""
import copy
import json
import operator
from pathlib import Path
import tempfile
import unittest
from xml.etree import ElementTree as ET
import zipfile

from test_workflows import Workflows as _Base
from preview import ROOT

class Local(unittest.TestCase):
    setUp = _Base.setUp
    command = _Base.command
    views = _Base.views
    def test_powerbi_35_groups_and_four_measures(self):
        chart=copy.deepcopy(self.book["pages"][0]["charts"][2])
        chart["options"]["measure"]="[Marge]"
        self.book["pages"][0]["charts"]=self.book["pages"][0]["charts"][:3]+[chart]
        self.source.write_text(json.dumps(self.book),encoding="utf-8")
        out=self.work/"compare.html"
        self.command("--export-web",self.source,out,"--selector","Gebiete","Region","--selector","Vertrieb","Monat")
        data=json.loads(out.read_text("utf-8").split('id="results">')[1].split('</script>')[0])
        ref={(r,m):results for r,m,*results in json.loads((ROOT/"docs/reference17.json").read_text("utf-8"))}
        self.assertEqual(len(ref),35)
        for view in data["views"]:
            key=tuple(data["dimensions"][i]["values"][k] for i,k in enumerate(view["keys"]))
            expected=ref.pop(key)
            actual=[v["total"] for v in view["pages"][0]["charts"]]
            self.assertEqual(len(actual),4)
            for x,y in zip(actual,expected):
                self.assertAlmostEqual(x,y,places=8)
        self.assertFalse(ref)
    def test_int64_model_filters_and_blank_counts(self):
        # Crossing the f64 precision boundary must not merge two order IDs.
        ids = ([-2**63+i for i in (0, 1, 2, 511, 512, 513, 1023)]
               + [-2**53+i for i in range(-4, 4)]
               + [2**53+i for i in range(-4, 4)]
               + [2**63-i for i in (1024, 513, 512, 511, 3, 2, 1)])
        rows = [[str(x), ["A", "", "", "A", "B"][i%5], str(i+1)]
                for i, x in enumerate(ids)]
        table = dict(name="Orders", columns=["Id", "Customer", "Price"], rows=rows)
        cards = []
        for measure in ("SUM([Price])", "DISTINCTCOUNT([Customer])",
                        "DISTINCTCOUNTNOBLANK([Customer])"):
            chart = copy.deepcopy(self.book["pages"][0]["charts"][0])
            chart.update(title="Orders", options={"measure": measure})
            cards.append(chart)
        count = 0
        for op, compare in [(11, operator.eq), (12, operator.ne),
                            (2, operator.gt), (3, operator.lt)]:
            pages, expected = [], []
            for i, x in enumerate(ids):
                selected = [r for r in rows if compare(int(r[0]), x)]
                if not selected:
                    continue
                expected.append([sum(int(r[2]) for r in selected),
                                 len({r[1] for r in selected}),
                                 len({r[1] for r in selected if r[1]})])
                pages.append(dict(name=f"P{i}", size=0, charts=cards,
                                  filters=[dict(table=0, col=0, op=op, term=str(x))]))
            report = self.work / f"ID-{op}.icraft"
            doc = dict(version=3, links=[], tables=[table], pages=pages)
            raw = json.dumps(doc).encode()
            report.write_bytes(raw)
            output = self.views(report)[0]["pages"]
            self.assertEqual([[c["total"] for c in p["charts"]] for p in output], expected)
            self.assertEqual(report.read_bytes(), raw)
            count += 3 * len(output)
        self.assertEqual(count, 354)
    def test_publication_formats(self):
        for suffix in ["svg","pptx","pdf","png"]:
            out=self.work/("März."+suffix)
            self.command("--print",self.source,out)
            data=out.read_bytes()
            self.command("--print",self.source,out,expected=2)
            self.assertEqual(out.read_bytes(),data)
            if suffix=="svg":
                self.assertTrue(ET.fromstring(data).tag.endswith("svg"))
                self.assertNotIn(b"<script",data)
            if suffix=="pptx":
                with zipfile.ZipFile(out) as z:
                    self.assertIsNone(z.testzip())
                    for n in z.namelist():
                        if n.endswith((".xml",".rels")): ET.fromstring(z.read(n))
                    self.assertEqual(len([s for s in z.namelist() if s.endswith(".png")]),2)
            if suffix=="pdf":
                self.assertIn(b"/Count 2",data)
                self.assertTrue(data.endswith(b"%%EOF\n"))
            if suffix=="png":
                self.assertEqual(int.from_bytes(data[16:20],"big"),1920)
    def test_repair_keeps_original_and_recovers_intact_tables(self):
        self.book["links"][0]["key"]=42
        data=json.dumps(self.book).encode()
        self.source.write_bytes(data)
        out=self.work/"Kopie.icraft"
        self.command("--check-report",self.source,expected=2)
        self.command("--repair-copy",self.source,out)
        self.command("--check-report",out)
        self.assertEqual(json.loads(out.read_bytes())["tables"],self.book["tables"])
        self.assertEqual(self.source.read_bytes(),data)
    def test_folder_named_like_workbook_or_archive(self):
        for suffix in ("zip", "xlsx", "ods"):
            with self.subTest(suffix=suffix):
                folder=self.work/("Daten."+suffix)
                folder.mkdir()
                (folder/"A.csv").write_text("Monat;ID;Umsatz;Kosten\nJan;1;100;30\n")
                manifest=self.work/"sources.json"
                manifest.write_text(json.dumps([{"table":"Vertrieb","path":folder.name}]))
                out=self.work/(suffix+".icraft")
                self.command("--refresh-report",self.source,manifest,out)
                self.assertEqual(json.loads(out.read_bytes())["tables"][0]["rows"],[["Jan","1","100","30"]])
    def test_folder_reload_then_job(self):
        source_folder=self.work/"Eingang"
        source_folder.mkdir()
        (source_folder/"A.csv").write_text("Monat;ID;Umsatz;Kosten\nJan;1;100;30\n")
        manifest=self.work/"sources.json"
        manifest.write_text('[{"table":"Vertrieb","path":"Eingang"}]')
        plan=self.work/"job.json"
        plan.write_text(json.dumps({"output":"output","reports":[{"report":self.source.name,"formats":["xlsx","icraft","html"],"sources":"sources.json"}]}))
        for i in range(2):
            self.command("--job",plan)
            run=max((self.work/"output").iterdir())
            self.assertIn("OK",(run/"InsightCraft.log").read_text())
            self.assertEqual(len(json.loads((run/"Report-1.icraft").read_bytes())["tables"][0]["rows"]),i+1)
            (source_folder/"B.csv").write_text("ID;Kosten;Umsatz;Monat\n1;30;120;Feb\n")
        self.assertEqual(len(list((self.work/"output").iterdir())),2)
    def test_failed_input_does_not_prevent_next_job(self):
        plan=self.work/"job.json"
        plan.write_text(json.dumps({"output":"output","reports":[{"report":"missing.icraft","formats":["xlsx"]},{"report":self.source.name,"formats":["icraft"]}]}))
        self.command("--job",plan,expected=2)
        run=next((self.work/"output").iterdir())
        self.assertIn("ERROR",(run/"InsightCraft.log").read_text())
        self.assertTrue((run/"Report-2.icraft").exists())
    def test_job_diagnostics_do_not_publish_paths_or_write_invalid_requests(self):
        plan=self.work/"Aufträge.json"
        tasks=[{"report": self.source.name, "formats": fmt, "table": number}
               for fmt,number in [(["icraft","xlsx"],99),(["icraft","wrong"],1),
                                  (["icraft","icraft"],1),(["xlsx"],1)]]
        plan.write_text(json.dumps({"output":"output","reports":tasks}),encoding="utf-8-sig")
        self.command("--job",plan,expected=2)
        run=next((self.work/"output").iterdir())
        log=(run/"InsightCraft.log").read_text("utf-8")
        self.assertIn("ERROR TABLE",log)
        self.assertEqual(log.count("ERROR FORMAT"),2)
        self.assertNotIn(self.source.name,log)
        self.assertNotIn(str(self.work),log)
        self.assertEqual(sorted(f.name for f in run.iterdir()),["InsightCraft.log","Report-4.xlsx"])
    def test_bom_report_check_export_repair_and_dynamic_titles(self):
        page=self.book["pages"][0]
        page["name"]="Übersicht {filter}"
        page["charts"][0]["title"]="{page} · {filter}"
        self.source.write_text(json.dumps(self.book,ensure_ascii=False),encoding="utf-8-sig")
        before=self.source.read_bytes()
        self.command("--check-report",self.source)
        views=self.views(self.source,"--selector","Gebiete","Region")
        self.assertEqual(len(views),5)
        names=[v["pages"][0]["charts"][0]["title"] for v in views[1:]]
        self.assertEqual(set(names),{page["name"]+" · "+r[1] for r in self.book["tables"][1]["rows"]})
        dest=self.work/"Kopie.icraft"
        self.command("--repair-copy",self.source,dest)
        self.command("--check-report",dest)
        self.assertEqual(self.source.read_bytes(),before)
        self.assertEqual(json.loads(dest.read_bytes())["tables"],self.book["tables"])
    def test_preflight_has_accurate_count(self):
        out=self.work/"model.pbit"
        self.command("--export-pbit",self.source,out)
        summary=self.work/"migration.txt"
        self.command("--migration-check",out,summary)
        self.assertIn("7 Visuals",summary.read_text("utf-8"))
    def test_offline_adapter_never_executes_from_report(self):
        self.command("--import-local",self.source,self.work/"unsafe.icraft",Path("untrusted.exe"),expected=2)
        self.command("--import-local",self.source,self.work/"unsafe.icraft",expected=2)
    def test_more_than_128_selector_combinations(self):
        b=self.book
        b["tables"][0]["rows"]=[[str(i),str(1+i%4),"2","1"] for i in range(32)]
        self.source.write_text(json.dumps(b))
        self.assertEqual(len(self.views(self.source,"--selector","Gebiete","Region","--selector","Vertrieb","Monat")),165)

del _Base
if __name__=="__main__":
    unittest.main()
