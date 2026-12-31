"""Local reader acceptance through the packaged executable. Optional test extras: xlwt, pywin32."""
from pathlib import Path
import tempfile
import struct
import zipfile
import json
import subprocess
import sys
import unittest
import duckdb

ROOT=Path(__file__).resolve().parents[1]
EXE=ROOT/"target/release/InsightCraft.exe"

# Minimal BIFF12 test data generated in memory without an Excel installation.
sheets = {'Grüße': [['Ort', 'Umsatz', 'Marge'], ['München', 134.5, -1.25], ['Brüssel', 121.0, 12.5]], 'Monate': [['Monat', 'Quartal'], ['März', 'Q1'], ['Juni', 'Q2']], 'Status': [['Artikel', 'Gelistet', 'Kommentar'], ['A-001', True, 'Umsatz über Plan 🎯 ' * 7], ['A-002', False, ''], ['A-001', False, 'Zürich']]}
strings = ['Artikel', 'A-001', 'A-002', 'Zürich']

def u(*n):
    return struct.pack('<' + 'I' * len(n), *n)

def text(s):
    return u(len(s.encode('utf-16-le')) // 2) + s.encode('utf-16-le')

def var(n):
    return bytes([n]) if n < 128 else bytes([n & 127 | 128]) + var(n >> 7)

def rec(n, buf=b''):
    return var(n) + var(len(buf)) + buf

def sheet(rows):
    b = rec(129) + rec(148, u(0, len(rows) - 1, 0, len(rows[0]) - 1)) + rec(145)
    for i, row in enumerate(rows):
        b += rec(0, u(i, 0) + struct.pack('<HHB', 300, 0, 0) + u(1, 0, len(row) - 1))
        for j, cell in enumerate(row):
            if cell in strings:
                b += rec(7, u(j, 0, strings.index(cell)))
                continue
            if type(cell) == bool:
                b += rec(4, u(j, 0) + bytes([cell]))
                continue
            b += rec(6, u(j, 0) + text(cell)) if type(cell) == str else rec(5, u(j, 0) + struct.pack('<d', cell))
    return b + rec(146) + rec(130)

def workbook(path):
    ns = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships/'

    def relations(rels):
        return '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">' + ''.join((f'<Relationship Id="rId{i}" Type="{ns}{typ}" Target="{target}"/>' for i, (typ, target) in enumerate(rels, 1))) + '</Relationships>'
    book = rec(131) + rec(143) + b''.join((rec(156, u(0, i) + text(f'rId{i}') + text(name)) for i, name in enumerate(sheets, 1))) + rec(144) + rec(132)
    with zipfile.ZipFile(path, 'w', compression=zipfile.ZIP_DEFLATED) as z:
        z.writestr('[Content_Types].xml', '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="bin" ContentType="application/vnd.ms-excel.worksheet"/><Override PartName="/xl/sharedStrings.bin" ContentType="application/vnd.ms-excel.sharedStrings"/><Override PartName="/xl/workbook.bin" ContentType="application/vnd.ms-excel.sheet.binary.macroEnabled.main"/></Types>')
        z.writestr('_rels/.rels', relations([('officeDocument', 'xl/workbook.bin')]))
        z.writestr('xl/_rels/workbook.bin.rels', relations([('worksheet', f'worksheets/sheet{i}.bin') for i in range(1, len(sheets) + 1)] + [('sharedStrings', 'sharedStrings.bin')]))
        z.writestr('xl/workbook.bin', book)
        z.writestr('xl/sharedStrings.bin', rec(159, u(5, len(strings))) + b''.join((rec(19, b'\x00' + text(t)) for t in strings)) + rec(160))
        for i, rows in enumerate(sheets.values(), 1):
            z.writestr(f'xl/worksheets/sheet{i}.bin', sheet(rows))

def pdf_sample():
    ops=b"1 w 40 400 240 80 re S 160 400 m 160 480 l S 40 440 m 280 440 l S BT /F 12 Tf 50 455 Td (City) Tj 120 0 Td (Value) Tj -120 -40 Td (Berlin) Tj 120 0 Td (25) Tj ET"
    objects=[b"<</Type/Catalog/Pages 2 0 R>>",b"<</Type/Pages/Count 1/Kids[3 0 R]>>",
             b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 400 500]/Resources<</Font<</F 4 0 R>>>>/Contents 5 0 R>>",
             b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>",
             b"<</Length %d>>\nstream\n"%len(ops)+ops+b"\nendstream"]
    data=b"%PDF-1.4\n"
    offsets=[]
    for n,obj in enumerate(objects,1):
        offsets.append(len(data))
        data+=b"%d 0 obj\n"%n+obj+b"\nendobj\n"
    start=len(data)
    data+=b"xref\n0 6\n0000000000 65535 f \n"+b"".join(b"%010d 00000 n \n"%n for n in offsets)
    return data+b"trailer\n<</Size 6/Root 1 0 R>>\nstartxref\n%d\n%%%%EOF\n"%start

class Adapters(unittest.TestCase):
    def setUp(self):
        area=tempfile.TemporaryDirectory(dir=ROOT/"target")
        self.addCleanup(area.cleanup)
        self.work=Path(area.name)
    def check(self,path,fail=False):
        target=self.work/"check.icraft"
        original=path.read_bytes()
        result=subprocess.run([EXE,"--import-local",path,target,sys.executable],timeout=90,capture_output=True)
        self.assertEqual(original,path.read_bytes())
        self.assertEqual(result.returncode,2 if fail else 0,result.stderr)
        if fail:
            self.assertFalse(target.exists())
            return
        table=json.loads(target.read_bytes())["tables"][0]
        self.assertEqual(table["columns"],["City","Value"])
        self.assertEqual(table["rows"][0][0],"Berlin")
        self.assertEqual(float(table["rows"][0][1]),25)
    def test_db(self):
        file=self.work/"Daten für März.duckdb"
        with duckdb.connect(str(file)) as db:
            db.execute("CREATE TABLE sales AS SELECT 'Berlin' AS City,25 AS \"Value\"")
        self.check(file)
    def test_parquet(self):
        file=self.work/"Tabelle.parquet"
        with duckdb.connect() as db:
            db.execute("COPY (SELECT 'Berlin' AS City,25 AS \"Value\") TO ? (FORMAT PARQUET)",[str(file)])
        self.check(file)
    def test_xls(self):
        import xlwt
        file=self.work/"März.xls"
        wb=xlwt.Workbook()
        sheet=wb.add_sheet("März")
        for i,row in enumerate([["City","Value"],["Berlin",25]]):
            for j,value in enumerate(row):sheet.write(i,j,value)
        wb.save(str(file))
        self.check(file)
    def test_pdf(self):
        file=self.work/"Übersicht.pdf"
        file.write_bytes(pdf_sample())
        self.check(file)
    def test_access(self):
        from win32com.client import Dispatch
        file=self.work/"Daten.accdb"
        catalog=Dispatch("ADOX.Catalog")
        catalog.Create("Provider=Microsoft.ACE.OLEDB.12.0;Data Source="+str(file))
        conn=catalog.ActiveConnection
        conn.Execute("CREATE TABLE Sales (City TEXT(80), [Value] INTEGER)")
        conn.Execute("INSERT INTO Sales VALUES ('Berlin',25)")
        conn.Close()
        del catalog,conn
        self.check(file)
    def test_xlsb_workbook(self):
        # BIFF12 strings, numbers, booleans and shared strings across three sheets.
        file=self.work/"Erträge.xlsb"
        workbook(file)
        original=file.read_bytes()
        target=self.work/"Import.icraft"
        subprocess.run([EXE,"--import-local",file,target,sys.executable],timeout=90,check=True)
        tables=json.loads(target.read_bytes())["tables"]
        self.assertEqual(len(tables),len(sheets))
        values={t["name"]:[t["columns"]]+t["rows"] for t in tables}
        expected={s:[[str(cell) for cell in row] for row in rows] for s,rows in sheets.items()}
        self.assertEqual(values,expected)
        subprocess.run([EXE,"--check-report",target],timeout=60,check=True)
        self.assertEqual(original,file.read_bytes())
    def test_invalid_xlsb(self):
        file=self.work/"Defekt.xlsb"
        file.write_bytes(b"not a workbook")
        self.check(file,True)
if __name__=="__main__":
    unittest.main()
