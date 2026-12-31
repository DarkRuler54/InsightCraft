"""Offline unit tests and optional integration with Microsoft's public samples."""
import datetime
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
import zipfile

import import_pbix as bridge


class BridgeTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)

    def test_cells(self):
        self.assertEqual(bridge.cell(datetime.datetime(2025, 6, 1)), "2025-06-01")
        self.assertEqual(bridge.cell(2.0), "2")
        self.assertEqual(bridge.cell(bridge.pd.NA), "")
        self.assertEqual(bridge.cell("München"), "München")
        with self.assertRaises(bridge.Invalid):
            bridge.cell(float("inf"))

    def test_layout_order_and_scope(self):
        layout = bridge.prepare({"Sales": ["Units", "City"]}, None)
        layout["connection"] = "excluded"
        safe = bridge.decode_layout(json.dumps(layout).encode())
        schema = {"Country": ["Name"], "Sales": ["City", "Price", "Units"]}
        report = bridge.prepare(schema, safe)
        self.assertEqual(report["tables"][0]["columns"], ["Units", "City", "Price"])
        self.assertNotIn("connection", report)
        with self.assertRaises(bridge.Invalid):
            bridge.prepare({"Sales": ["City"]}, safe)
        layout["tables"][0]["rows"].append(["1", "Bonn"])
        with self.assertRaises(bridge.Invalid):
            bridge.decode_layout(json.dumps(layout).encode())
        self.assertIsNone(bridge.decode_layout(b"{}", desktop=True))

    def test_visible_keys_and_measures_only(self):
        from types import SimpleNamespace
        import sqlite3
        conn = sqlite3.connect(":memory:")
        self.addCleanup(conn.close)
        conn.executescript("""
            CREATE TABLE [Table] (ID, Name, IsHidden);
            INSERT INTO [Table] VALUES (1, 'Orders', 0), (2, 'Internal', 1);
            CREATE TABLE Measure (ID, TableID, Name, Expression, IsHidden);
            INSERT INTO Measure VALUES (1, 1, 'Sales', 'SUM([Value])', 0),
                (2, 1, 'Private', '7', 1), (3, 2, 'Internal', '42', 0);""")
        db = SimpleNamespace(query=lambda sql: bridge.pd.read_sql_query(sql, conn))
        edges = bridge.pd.DataFrame([
            ('Orders', 'City', 'Areas', 'ID', 1, 'M:1', 'Single'),
            ('Areas', 'ID', 'Orders', 'City', 1, 'M:1', 'Single'),
            ('Orders', 'Hidden', 'Shop', 'ID', 1, 'M:1', 'Single'),
            ('Orders', 'City', 'Shop', 'ID', 0, 'M:1', 'Single'),
            ('Orders', 'City', 'Shop', 'ID', 1, 'M:1', 'Both')],
            columns=['FromTableName', 'FromColumnName', 'ToTableName', 'ToColumnName',
                     'IsActive', 'Cardinality', 'CrossFilteringBehavior'])
        model = SimpleNamespace(relationships=edges,
                                _metadata=SimpleNamespace(source=SimpleNamespace(_db=db)))
        book = bridge.prepare({"Orders": ["Value", "City"], "Areas": ["ID"], "Shop": ["ID"]}, None)
        bridge.add_metadata(model, book)
        self.assertEqual(book["links"], [{"from": 1, "key": 0, "to": 0, "foreign": 1}])
        self.assertEqual(book["pbix_measures"], [{"table": 0, "name": "Sales",
                                                  "expression": "SUM([Value])"}])
        book["tables"][1]["rows"] = [["A"], ["A"]]
        model.relationships = edges.iloc[[0]]
        model._metadata.source = SimpleNamespace()
        bridge.add_metadata(model, book)
        self.assertFalse(book["links"] or book["pbix_measures"])

    def test_protected_or_missing_model_rejected_before_decoder(self):
        source = self.root / "private.pbix"
        with patch.object(bridge, "PBIXRay") as decoder:
            for entry in ("EncryptedPackage", "Report/Layout"):
                with zipfile.ZipFile(source, "w") as archive:
                    archive.writestr(entry, b"")
                with self.assertRaises(bridge.Invalid):
                    bridge.extract(source, None)
            decoder.assert_not_called()

    def test_no_overwrite_and_no_partial_output(self):
        target = self.root / "old.icraft"
        target.write_bytes(b"old")
        with self.assertRaises(FileExistsError):
            bridge.save({}, target)
        self.assertEqual(target.read_bytes(), b"old")
        with patch.object(bridge, "MAX_BYTES", 1), self.assertRaises(bridge.Invalid):
            bridge.save({}, self.root / "new.icraft")
        self.assertEqual(list(self.root.iterdir()), [target])

    @unittest.skipUnless(os.getenv("ICRAFT_PUBLIC_SAMPLES"), "Optionale Microsoft-Beispiele")
    def test_public_samples(self):
        directory = Path(os.environ["ICRAFT_PUBLIC_SAMPLES"])
        script = Path(bridge.__file__).read_text(encoding="utf-8")
        for stem, expected in [("Revenue Opportunities", (6, 1432)),
                               ("Corporate Spend", (9, 167093))]:
            if not (directory / (stem + ".pbix")).exists():
                stem = "bridge-" + stem
            source = directory / (stem + ".pbix")
            output = self.root / (stem + ".icraft")
            layout = directory / (stem + ".layout.icraft")
            self.assertEqual(bridge.convert(source, output, layout), expected)
            result = subprocess.run(
                [sys.executable, "-I", "-B", "-c", script, "--desktop", str(source)],
                input=layout.read_bytes(), capture_output=True, timeout=90, check=True)
            self.assertEqual(result.stdout, output.read_bytes())
            self.assertFalse(result.stderr)
            tables = json.loads(result.stdout)["tables"]
            self.assertFalse(any(t["name"].startswith("LocalDateTable_") for t in tables))


if __name__ == "__main__":
    unittest.main()
