"""Internal isolated writer for InsightCraft's own in-memory model exports."""
from collections import Counter
from contextlib import redirect_stdout, redirect_stderr
import base64
import io
import hashlib
import sqlite3
import json
import math
import re
import sys
import zipfile

LIMIT = 64 << 20


def require(condition):
    if not condition:
        raise ValueError("Unsupported or changed model")


def extract(raw):
    """Only decode data literals. Never evaluate or forward the supplied M."""
    require(0 < len(raw) <= LIMIT)
    with zipfile.ZipFile(io.BytesIO(raw)) as z:
        names = {"Version", "[Content_Types].xml", "Settings", "Metadata",
                 "Report/Layout", "DataModelSchema"}
        require(set(z.namelist()) == names and len(z.infolist()) == len(names))
        require(sum(x.file_size for x in z.infolist()) <= LIMIT + 8192)
        db = json.loads(z.read("DataModelSchema").decode("utf-16le"))
        layout = z.read("Report/Layout")
        require(db["name"] == "InsightCraft" and json.loads(layout.decode("utf-16le"))["sections"])
        model = db["model"]
        require(not model.get("roles") and not model.get("dataSources"))
        require(0 < len(model["tables"]) <= 128 and len(model["relationships"]) <= 2048)
        return model, layout


def table_data(t):
    part, = t["partitions"]
    require(part["mode"] == "import" and part["source"]["type"] == "m")
    code = part["source"]["expression"]
    found = re.fullmatch(r'    IC = Json.Document\(Binary.FromText\("([a-zA-Z0-9+/=]+)", BinaryEncoding.Base64\)\),', code[1])
    require(found is not None)
    names, rows, types = json.loads(base64.b64decode(found[1], validate=True))
    require(names == [c["name"] for c in t["columns"]] and len(names) == len(types))
    require(0 < len(names) <= 512 and all("#(" not in name for name in names))
    require(all(type(flag) is bool for flag in types))
    require(0 < len(rows) <= 250000)
    columns = [{"name": n, "data_type": "Double" if flag else "String"}
               for n, flag in zip(names, types)]
    result = []
    for row in rows:
        require(len(row) == len(names))
        record = {}
        for value, n, numeric in zip(row, names, types):
            require(isinstance(value, str) and "\0" not in value)
            if value == "":
                value = None
            elif numeric:
                value = float(value.strip().replace(",", "."))
                require(math.isfinite(value))
            record[n] = value
        result.append(record)
    return columns, result


def verify(data, expected, model, layout):
    """Independent decoder catches lossy conversion, broken keys or dropped rows."""
    import pandas as pd
    from pbixray import PBIXRay
    with zipfile.ZipFile(io.BytesIO(data)) as z:
        require(0 < len(data) <= LIMIT and "DataModel" in z.namelist()
                and "Connections" not in z.namelist() and z.testzip() is None
                and len(set(v.casefold() for v in z.namelist())) == len(z.namelist())
                and z.read("Report/Layout") == layout)
    with PBIXRay(io.BytesIO(data)) as check:
        require(set(check.tables) == set(expected))
        for name, rows in expected.items():
            fields = list(rows[0])
            counts = Counter(tuple(r.values()) for r in rows)
            for chunk in check.iter_table(name, columns=fields, chunk_size=4096,
                                          strings_as_categorical=False):
                for record in chunk[fields].itertuples(index=False, name=None):
                    values = tuple(None if pd.isna(v) else v for v in record)
                    require(counts[values] > 0)
                    counts[values] -= 1
            require(not any(counts.values()))
        actual = {(m.TableName, m.Name, m.Expression) for m in check.dax_measures.itertuples()}
        require(actual == {(t["name"], m["name"], m["expression"])
                           for t in model["tables"] for m in t["measures"]})
        links = {(r.FromTableName, r.FromColumnName, r.ToTableName, r.ToColumnName)
                 for r in check.relationships.itertuples()
                 if r.IsActive == 1 and r.Cardinality == "M:1"
                 and r.CrossFilteringBehavior == "Single"}
        require(links == {(r["fromTable"], r["fromColumn"], r["toTable"], r["toColumn"])
                          for r in model["relationships"]})


def seed_metadata(model, layout):
    """Preserve InsightCraft views without embedding a second model or connection."""
    from pbix_mcp.formats.metadata_schema import create_empty_metadata_db
    from pbix_mcp.builder import _get_max_id_across_tables, _FIXED_TIMESTAMP
    names = {"InsightCraft_PageFilters", "InsightCraft_VisualStyles", "InsightCraft_VisualModes"}
    views = [a for a in model["annotations"] if a["name"] in names]
    require(len(views) == len(names))
    payload = json.dumps({
        "layout": hashlib.sha256(layout).hexdigest(),
        "schema": [[t["name"], [c["name"] for c in t["columns"]]] for t in model["tables"]],
        "annotations": views
    }, ensure_ascii=False, separators=(",", ":"))
    require(len(payload.encode("utf8")) <= 4 * 1024 * 1024)
    con = sqlite3.connect(":memory:")
    try:
        con.deserialize(create_empty_metadata_db())
        with con:
            require(not con.execute("SELECT COUNT(*) FROM [Table]").fetchone()[0])
            con.execute("INSERT INTO Annotation (ID,ObjectID,ObjectType,Name,Value,ModifiedTime) "
                        "VALUES (?,1,1,'InsightCraft_ReportViews_v1',?,?)",
                        (_get_max_id_across_tables(con) + 1, payload, _FIXED_TIMESTAMP))
        return con.serialize()
    finally:
        con.close()


def create(raw):
    from pbix_mcp import __version__
    from pbix_mcp.builder import PBIXBuilder, _build_enter_data_m
    require(__version__ == "0.9.154")
    model, layout = extract(raw)

    class ReportBuilder(PBIXBuilder):
        def _build_layout(self):
            return layout

    builder = ReportBuilder("InsightCraft")
    builder._source_metadata = seed_metadata(model, layout)
    total = 0
    expected = {}
    for t in model["tables"]:
        columns, rows = table_data(t)
        total += len(rows) * len(columns)
        require(total <= 4_000_000 and t["name"] not in expected)
        # Reject the writer's empty-partition fallback on large tables.
        require(_build_enter_data_m(columns, rows) is not None)
        builder.add_table(t["name"], columns, rows)
        expected[t["name"]] = rows
    for r in model["relationships"]:
        builder.add_relationship(r["fromTable"], r["fromColumn"], r["toTable"],
                                 r["toColumn"], auto_orient=False)
    for t in model["tables"]:
        for m in t["measures"]:
            builder.add_measure(t["name"], m["name"], m["expression"])
    data = builder.build()
    require(not any(w.get("kind") == "orphan_keys" for w in builder.build_warnings))
    verify(data, expected, model, layout)
    return data


if __name__ == "__main__":
    try:
        # Keep stdout binary and avoid logging cells, field names or model text.
        with redirect_stdout(None), redirect_stderr(None):
            result = create(sys.stdin.buffer.read(LIMIT + 1))
        sys.stdout.buffer.write(result)
    except ImportError:
        raise SystemExit(3)
    except Exception:
        raise SystemExit(2)
