"""Lokale Momentaufnahme sichtbarer PBIX-Felder für InsightCraft 1.7.1."""
import argparse
from contextlib import redirect_stdout, redirect_stderr
import datetime
import hashlib
import io
import json
import math
import os
from pathlib import Path
import stat
import sys
import tempfile
import zipfile

if sys.argv[1:2] == ["--desktop"] and hasattr(sys.stderr, "reconfigure"):
    sys.stderr.reconfigure(encoding="utf-8")

try:
    import pandas as pd
    from pbixray import PBIXRay
except ImportError:
    print("Python mit PBIXRay 0.15.6 und pandas erforderlich.", file=sys.stderr)
    raise SystemExit(2)

MIB = 1024 * 1024
MAX_BYTES = 128 * MIB
MAX_LAYOUT = 8 * MIB
MAX_CELLS = 4_000_000


class Invalid(Exception):
    """Diagnose ohne Pfade, Modelltexte oder Zellwerte."""


def require(test, message):
    if not test:
        raise Invalid(message)


def local(path, suffix):
    path = Path(path)
    require(path.suffix.lower() == suffix, f"Dateiendung {suffix} erforderlich.")
    require(".." not in path.parts, "Bitte Pfad ohne übergeordneten Ordner angeben.")
    path = path.absolute()
    if os.name == "nt":
        import ctypes
        require(len(path.drive) == 2 and ":" not in str(path)[2:] and
                ctypes.windll.kernel32.GetDriveTypeW(path.anchor) in (2, 3, 6),
                "Bitte ein lokales Laufwerk verwenden.")
    for item in (path, *path.parents):
        try:
            meta = item.lstat()
        except FileNotFoundError:
            continue
        require(not stat.S_ISLNK(meta.st_mode) and
                not getattr(meta, "st_file_attributes", 0) & 0x400,
                "Verknüpfungen und Umleitungen werden nicht unterstützt.")
    return path


def inspect_container(path):
    require(path.is_file() and 0 < path.stat().st_size <= 64 * MIB,
            "PBIX fehlt, ist leer oder überschreitet 64 MiB.")
    require(zipfile.is_zipfile(path), "Geschützte oder ungültige PBIX.")
    with zipfile.ZipFile(path) as archive:
        entries = archive.infolist()
        names = [entry.filename.casefold() for entry in entries]
        require(len(entries) <= 4096 and len(set(names)) == len(names)
                and sum(entry.file_size for entry in entries) <= 128 * MIB,
                "Mehrdeutige oder zu große PBIX.")
        require(not any(entry.flag_bits & 1 for entry in entries)
                and not any("encrypted" in n or "sensitivitylabel" in n for n in names),
                "Geschützte Modelle werden nicht verarbeitet.")
        require("DataModel" in archive.namelist(), "Kein eingebettetes Datenmodell.")


def identifier(name):
    require(isinstance(name, str) and name and name == name.strip()
            and name.isprintable() and len(name.encode("utf-8")) <= 4096,
            "Ungültiger Tabellen- oder Spaltenname.")
    return name


def by_name(values):
    result = {identifier(value).casefold(): value for value in values}
    require(len(result) == len(values), "Mehrdeutige Tabellen- oder Spaltennamen.")
    return result


def visible_schema(model, include_keys=False):
    require(all(frame.empty for frame in (
        model.rls, model.ols, model.tmschema_role_memberships,
        model.tmschema_column_permissions)), "Modell mit Zugriffsregeln übersprungen.")
    require(model.tmschema_model["DefaultMode"].tolist() == [0] and
            set(model.tmschema_partitions["Mode"]).issubset({0, 2}),
            "Nur lokale Importmodelle werden unterstützt.")
    require(0 < model.size <= 256 * MIB, "Modell fehlt oder überschreitet 256 MiB.")
    tables = model.tmschema_tables
    columns = model.tmschema_columns
    visible = set(tables.loc[tables["IsHidden"] == 0, "Name"])
    keys = set()
    if include_keys:
        for edge in model.relationships.itertuples(index=False):
            if (edge.IsActive == 1 and edge.Cardinality == "M:1"
                    and edge.CrossFilteringBehavior == "Single"
                    and edge.FromTableName != edge.ToTableName
                    and {edge.FromTableName, edge.ToTableName} <= visible):
                keys.update(((edge.FromTableName, edge.FromColumnName),
                             (edge.ToTableName, edge.ToColumnName)))
    hidden = columns[columns["IsHidden"] == 1]
    columns = columns[columns["IsHidden"] == 0]
    schema = {}
    for table in model.tables:
        if table not in visible:
            continue
        allowed = set(columns.loc[columns["TableName"] == table, "Name"])
        if include_keys:
            allowed.update(k for k in hidden.loc[hidden["TableName"] == table, "Name"]
                           if (table, k) in keys)
        fields = model.schema.loc[model.schema["TableName"] == table, "ColumnName"]
        fields = [name for name in fields if name in allowed]
        if fields:
            require(len(fields) <= 1024, "Über 1.024 Spalten in einer Tabelle.")
            by_name(fields)
            schema[identifier(table)] = fields
    require(0 < len(schema) <= 128, "Erwartet werden 1 bis 128 sichtbare Tabellen.")
    return schema


def decode_layout(raw, desktop=False):
    message = "Nur ein leeres, ungeschütztes InsightCraft-Layout verwenden."
    require(len(raw) <= MAX_LAYOUT and raw.lstrip().startswith(b"{"), message)
    book = json.loads(raw.decode("utf-8"))
    if desktop and book == {}:
        return None
    require(book.get("version") == 3 and not book.get("measures")
            and not any(q.get("steps") for q in book.get("queries", [])), message)
    require(book.get("pages") and (book.get("tables") or desktop), message)
    require(all(t["rows"] == [] and t["columns"] for t in book["tables"]), message)
    return book


def prepare(schema, layout):
    names = by_name(schema)
    pages = [{"name": "Seite 1", "size": 0, "charts": [], "filters": []}]
    links, tables = [], []
    if layout:
        pages, links = layout["pages"], layout["links"]
        for old in layout["tables"]:
            name = names.pop(identifier(old["name"]).casefold(), None)
            require(name, "Layouttabelle fehlt im sichtbaren Modell.")
            fields = by_name(schema[name])
            ordered = [fields.pop(key, None) for key in by_name(old["columns"])]
            require(all(ordered), "Layoutspalte fehlt im sichtbaren Modell.")
            tables.append({"name": name, "columns": ordered + list(fields.values()), "rows": []})
    for name in names.values():
        tables.append({"name": name, "columns": schema[name], "rows": []})
    return {"version": 3, "pages": pages, "links": links, "tables": tables}


def cell(value):
    if pd.isna(value):
        return ""
    if isinstance(value, datetime.datetime):
        if value.time() == datetime.time() and not getattr(value, "nanosecond", 0):
            return value.date().isoformat()
        return value.isoformat()
    if isinstance(value, float):
        require(math.isfinite(value), "Ungültiger Zahlenwert.")
        if abs(value) < 2**53 and value.is_integer():
            return str(int(value))
    require(not isinstance(value, (bytes, bytearray, memoryview)), "Binärdaten übersprungen.")
    text = str(value)
    require("\x00" not in text and len(text.encode("utf-8")) <= MIB,
            "Ungültiger oder zu langer Zellwert.")
    return text


def populate(model, book):
    cells, size = 0, 0
    for table in book["tables"]:
        fields = table["columns"]
        for chunk in model.iter_table(table["name"], columns=fields,
                                      chunk_size=4096, strings_as_categorical=False):
            cells += len(fields) * len(chunk)
            require(cells <= MAX_CELLS, "Mehr als vier Millionen Zellen.")
            for values in chunk[fields].itertuples(index=False, name=None):
                row = [cell(v) for v in values]
                size += sum(len(s.encode("utf-8")) + 3 for s in row)
                require(size <= MAX_BYTES, "Zu viele Daten für den Export.")
                table["rows"].append(row)
    require(cells, "Keine gespeicherten Zeilen verfügbar.")


def serialize(book, handle):
    encoder = json.JSONEncoder(ensure_ascii=False, separators=(",", ":"), allow_nan=False)
    size = 0
    for part in encoder.iterencode(book):
        encoded = part.encode("utf-8")
        size += len(encoded)
        require(size <= MAX_BYTES, "Ergebnis überschreitet 128 MiB.")
        handle.write(encoded)


def save(book, destination):
    # Publish only a complete file. Neither operation replaces an existing target.
    tmp = None
    try:
        with tempfile.NamedTemporaryFile(dir=destination.parent, delete=False) as handle:
            tmp = Path(handle.name)
            serialize(book, handle)
        if os.name == "nt":
            os.rename(tmp, destination)
            tmp = None
        else:
            os.link(tmp, destination)
    finally:
        if tmp is not None:
            tmp.unlink(missing_ok=True)


def add_metadata(model, book):
    """Fixed, read-only projection of visible model elements for the native importer."""
    tables = book["tables"]
    indexes = {t["name"]: i for i, t in enumerate(tables)}
    fields = {(t["name"], col): (i, j) for i, t in enumerate(tables)
              for j, col in enumerate(t["columns"])}
    seen, graph, links = set(), {}, []
    edges = model.relationships
    require(len(edges) <= 2048, "Zu viele Beziehungen.")
    for r in edges.itertuples(index=False):
        if (r.IsActive != 1 or r.Cardinality != "M:1" or
                r.CrossFilteringBehavior != "Single"):
            continue
        dim = fields.get((r.ToTableName, r.ToColumnName))
        fact = fields.get((r.FromTableName, r.FromColumnName))
        if dim is None or fact is None or (dim[0], fact[0]) in seen:
            continue
        start, key = dim
        end, foreign = fact
        visited, todo = set(), [end]
        while todo:
            node = todo.pop()
            if node not in visited:
                visited.add(node)
                todo.extend(graph.get(node, ()))
        if start in visited:
            continue
        records = tables[start]["rows"]
        if len({row[key] for row in records}) != len(records):
            continue
        graph.setdefault(start, []).append(end)
        seen.add((start, end))
        links.append({"from": start, "key": key, "to": end, "foreign": foreign})
    book["links"] = links
    # The public dax_measures projection in the pinned PBIXRay version omits
    # IsHidden. Never fall back to it when the visibility filter is unavailable.
    book["pbix_measures"] = pending = []
    db = getattr(model._metadata.source, "_db", None)
    if db is None:
        return
    frame = db.query("""
        SELECT t.Name AS Owner, m.Name AS Name, m.Expression AS Expression
        FROM [Measure] m JOIN [Table] t ON t.ID = m.TableID
        WHERE m.IsHidden = 0 AND t.IsHidden = 0 AND length(m.Expression) <= 4096
        ORDER BY m.ID LIMIT 256""")
    for item in frame.itertuples(index=False):
        if (item.Owner in indexes and isinstance(item.Name, str) and item.Name.isprintable()
                and isinstance(item.Expression, str) and len(item.Expression.encode("utf-8")) <= 4096):
            pending.append(dict(table=indexes[item.Owner], name=item.Name,
                                expression=item.Expression))


def add_views(model, book, source):
    """Bind indices by name. Discard legacy views after external changes to the report."""
    db = getattr(model._metadata.source, "_db", None)
    if db is None:
        return
    records = db.query("SELECT Value FROM [Annotation] WHERE ObjectType=1 AND ObjectID=1 "
                       "AND Name='InsightCraft_ReportViews_v1' AND length(Value)<=4194304 LIMIT 2")
    if len(records) != 1:
        return
    data = json.loads(records.iloc[0, 0])
    with zipfile.ZipFile(source) as z:
        if (z.getinfo("Report/Layout").file_size > 2 * MAX_LAYOUT or
                data["layout"] != hashlib.sha256(z.read("Report/Layout")).hexdigest()):
            return
    original = data["schema"]
    tables = book["tables"]
    by_table = {t["name"]: i for i, t in enumerate(tables)}
    if len(original) != len(tables) or {name for name, _ in original} != set(by_table):
        return
    mapping = []
    for name, cols in original:
        index = by_table[name]
        fields = {c: j for j, c in enumerate(tables[index]["columns"])}
        if len(cols) != len(fields) or set(cols) != set(fields):
            return
        mapping.append([(index, fields[c]) for c in cols])
    def remap(filters):
        for f in filters:
            i, j = f["table"], f["col"]
            require(type(i) is int and type(j) is int and i >= 0 and j >= 0,
                    "Ungültiger Filterindex.")
            f["table"], f["col"] = mapping[i][j]
    annotations = data["annotations"]
    item = next(a for a in annotations if a["name"] == "InsightCraft_PageFilters")
    pages = json.loads(item["value"])
    for _, filters, bookmarks in pages:
        remap(filters)
        for marker in bookmarks:
            remap(marker["filters"])
    item["value"] = json.dumps(pages, ensure_ascii=False)
    book["pbix_views"] = annotations


def extract(source, layout, semantic=False, include_keys=False):
    source = local(source, ".pbix")
    inspect_container(source)
    with redirect_stdout(None), redirect_stderr(None), PBIXRay(str(source)) as model:
        book = prepare(visible_schema(model, semantic and include_keys), layout)
        populate(model, book)
        if semantic:
            add_metadata(model, book)
            add_views(model, book, source)
    return book


def convert(source, output, layout=None):
    output = local(output, ".icraft")
    require(not output.exists() and output.parent.is_dir(), "Neuen Zielnamen im vorhandenen Ordner wählen.")
    if layout:
        path = local(layout, ".icraft")
        require(path.is_file() and path.stat().st_size <= MAX_LAYOUT,
                "Layout fehlt oder überschreitet 8 MiB.")
        layout = decode_layout(path.read_bytes())
    book = extract(source, layout)
    save(book, output)
    return len(book["tables"]), sum(len(t["rows"]) for t in book["tables"])


def main():
    if sys.argv[1:2] in (["--desktop"], ["--desktop-model"], ["--desktop-keys"]):
        try:
            require(len(sys.argv) == 3, "Ein lokaler PBIX-Pfad erforderlich.")
            layout = decode_layout(sys.stdin.buffer.read(MAX_LAYOUT + 1), desktop=True)
            result = extract(sys.argv[2], layout, semantic=sys.argv[1] != "--desktop",
                             include_keys=sys.argv[1] == "--desktop-keys")
            with io.BytesIO() as data:
                serialize(result, data)
                sys.stdout.buffer.write(data.getvalue())
            return 0
        except Invalid as exc:
            print(exc, file=sys.stderr)
        except Exception:
            print("PBIX-Datenmodell oder Layout nicht lesbar.", file=sys.stderr)
        return 2
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", help="Eigene, ungeschützte und vertrauenswürdige PBIX")
    parser.add_argument("output", help="Neue unverschlüsselte .icraft")
    parser.add_argument("--layout", help="Optionales leeres Layout aus --import-layout")
    args = parser.parse_args()
    try:
        count, rows = convert(args.source, args.output, args.layout)
    except Invalid as exc:
        print(exc, file=sys.stderr)
        return 2
    except Exception:
        print("Import fehlgeschlagen. Dateiformat, Modell und Zielordner prüfen.", file=sys.stderr)
        return 2
    print(f"{count} Tabellen, {rows} Zeilen. Unverschlüsselte Momentaufnahme erstellt.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
