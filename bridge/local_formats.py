"""Read local files using optional readers. Invoked by the user, never by a report."""
from pathlib import Path
import math
import sys
import json

def value(x):
    if x is None or isinstance(x, float) and not math.isfinite(x):
        return ""
    if isinstance(x, (list, tuple, dict)):
        return json.dumps(x, ensure_ascii=False, default=str)
    return str(x)

def read_tables(path):
    suffix = path.suffix.casefold()
    if suffix in (".xlsx", ".xls", ".xlsb", ".ods"):
        from python_calamine import CalamineWorkbook
        with CalamineWorkbook.from_path(str(path)) as wb:
            for i, name in enumerate(wb.sheet_names):
                sheet = wb.get_sheet_by_index(i)
                if sheet.width * sheet.height > 8_000_000:
                    raise ValueError("sheet size")
                if sheet.height:
                    rows = iter(sheet.to_python())
                    yield name, next(rows), rows
    elif suffix in (".parquet", ".duckdb"):
        import duckdb
        with duckdb.connect(str(path) if suffix == ".duckdb" else ":memory:",
                read_only=suffix == ".duckdb",
                config={"allow_unsigned_extensions": "false", "autoinstall_known_extensions": "false",
                        "autoload_known_extensions":"false","threads": "4","memory_limit":"768MB",
                        "enable_external_access":str(suffix != ".duckdb").lower()}) as db:
            if suffix == ".parquet":
                if any(c in str(path) for c in "*?[]"):
                    raise ValueError("glob")
                db.execute("SELECT * FROM read_parquet(?)", [str(path)])
                yield path.stem, [c[0] for c in db.description], iter(db.fetchone, None)
            else:
                tables = db.execute("SELECT schema_name,table_name FROM duckdb_tables() WHERE NOT internal ORDER BY 1,2").fetchall()
                for schema, name in tables:
                    target = ".".join('"' + x.replace('"', '""') + '"' for x in (schema,name))
                    db.execute("SELECT * FROM " + target)
                    yield name, [c[0] for c in db.description], iter(db.fetchone, None)
    elif suffix == ".pdf":
        import pdfplumber
        with pdfplumber.open(path) as pdf:
            for page in pdf.pages:
                for i, rows in enumerate(page.extract_tables(),1):
                    if len(rows) > 1:
                        yield f"{path.stem} · {page.page_number}.{i}", rows[0], rows[1:]
                page.close()
    elif suffix in (".mdb",".accdb"):
        import pyodbc
        from contextlib import closing
        if any(c in str(path) for c in ";{}"):
            raise ValueError("path")
        with closing(pyodbc.connect("DRIVER={Microsoft Access Driver (*.mdb, *.accdb)};DBQ=" + str(path) + ";READONLY=TRUE;",readonly=True)) as db:
            names=[row.table_name for row in db.cursor().tables(tableType="TABLE")]
            for name in names:
                if "]" in name:
                    raise ValueError("name")
                cur=db.cursor().execute("SELECT * FROM [" + name + "]")
                yield name,[c[0] for c in cur.description],cur
    else:
        raise ValueError("extension")

def export(path):
    result=[]
    cells=0
    for name, headings, rows in read_tables(path):
        if not 0 < len(headings) <= 512 or len(result)>=128:
            raise ValueError("size")
        cols=[]
        for i,col in enumerate(headings,1):
            base=value(col).strip() or f"F{i}"
            label=base
            n=1
            while label in cols:
                n+=1
                label=f"{base} ({n})"
            cols.append(label)
        records=[]
        for row in rows:
            cells+=len(cols)
            if cells>8_000_000 or len(row)!=len(cols):
                raise ValueError("row size")
            records.append([value(x) for x in row])
        result.append(dict(name=name,columns=cols,rows=records))
    if not result:
        raise ValueError("empty")
    return result

if __name__=="__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    json.dump(export(Path(sys.argv[1])),sys.stdout,ensure_ascii=False,separators=(",",":"))
