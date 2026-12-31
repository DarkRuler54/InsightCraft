"""Capture synthetic documentation fixtures in a temporary directory. Never use a profile."""
import json
import struct
from pathlib import Path
import tempfile
import subprocess
import os

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "docs"
EXE = ROOT / "target/release/InsightCraft.exe"


def fixture(en=False):
    def tr(de, eng):
        return eng if en else de

    months = tr("Jan Feb Mär Apr Mai Jun Jul Aug Sep Okt Nov Dez", "Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec").split()
    regions = tr("Nord West Süd Ost", "North West South East").split()
    sales = []
    for i, month in enumerate(months[:6]):
        for n in range(4):
            value = [3420, 3810, 4970, 5650, 5230, 6810][i] + [1200, 170, -810, -1380][n] + (i*n*89)%450
            sales.append([month,str(n+1),str(value),str(round(0.65*value + (6-i)*50))])
    tables = [
        dict(name=tr("Vertrieb","Sales"),columns=[tr("Monat","Month"),"ID",tr("Umsatz","Revenue"),tr("Kosten","Costs")],rows=sales),
        dict(name=tr("Gebiete","Markets"),columns=["ID","Region"],rows=[[str(n+1),r] for n,r in enumerate(regions)])
    ]

    def chart(kind, title, bounds, color, x=0, y=2, **options):
        return dict(kind=kind,title=title,table=0,x=x,y=y,agg=0,labels=True,color=color,order=0,bounds=bounds,options=options)

    blue,teal,ink=[44,112,189],[13,130,128],[29,60,87]
    charts=[
        chart("Card",tr("Umsatz in €","Revenue in €"),[.025,.035,.28,.31],teal),
        chart("Card",tr("Kosten in €","Costs in €"),[.36,.035,.28,.31],blue,y=3),
        chart("Card",tr("Ergebnis in €","Profit in €"),[.69,.035,.28,.31],ink,measure=tr("[Gewinn]", "[Net profit]")),
        chart("Column",tr("Umsatz und Kosten im Monatsvergleich","Monthly revenue and costs"),[.025,.405,.48,.54],teal,mode=2,detail=3),
        chart("Ring",tr("Umsatz nach Region","Revenue by region"),[.545,.405,.43,.54],blue,x=1,dimension=1),
    ]
    detail=[
        chart("Table",tr("Monatsumsatz","Monthly sales"),[.02,.04,.48,.88],teal),
        chart("Bar",tr("Kosten nach Region","Costs by region"),[.53,.04,.44,.88],blue,x=1,y=3,dimension=1)
    ]
    pages=[dict(name=tr("Überblick","Overview"),size=0,charts=charts,filters=[]),dict(name="Details",size=0,charts=detail,filters=[])]
    measures=[dict(table=0,name=tr("Gewinn","Net profit"),expression=tr("VAR Erlos = SUM([Umsatz]) RETURN Erlos - SUM([Kosten])", "VAR SalesTotal = SUM([Revenue]) RETURN SalesTotal - SUM([Costs])")),
              dict(table=0,name=tr("Marge","Margin"),expression=tr("DIVIDE([Gewinn], SUM([Umsatz])) * 100", "DIVIDE([Net profit], SUM([Revenue])) * 100"))]
    pages[0]["bookmarks"] = [dict(name=tr("Alle Regionen", "All regions"), filters=[])] + [
        dict(name=region, filters=[dict(table=1, col=1, op=0, term=region)]) for region in regions
    ]
    measures.append(dict(table=0, name=tr("Umsatz Nord", "North revenue"),
                         expression=tr('CALCULATE(SUM([Umsatz]), Gebiete[Region]="Nord")',
                                       'CALCULATE(SUM([Revenue]), Markets[Region]="North")')))
    return dict(version=3,tables=tables,measures=measures,links=[dict(**{"from":1},key=0,to=0,foreign=1)],pages=pages)


def analytics_fixture(en=False):
    b = fixture(en)
    profit = "[Net profit]" if en else "[Gewinn]"
    variance = "Variance to plan" if en else "Planabweichung"
    b["measures"].append(dict(table=0, name=variance, expression=f"{profit} - 6000"))
    def visual(kind, mode, title, bounds, color, **options):
        return dict(kind=kind, title=title, table=0, x=0, y=2, agg=0, labels=True,
                    color=color, order=0, bounds=bounds, options=dict(mode=mode, **options))
    teal, blue, ink = [9, 130, 120], [51, 112, 184], [39, 81, 132]
    b["pages"] = [dict(name="Ziele und Entwicklung", size=0, filters=[], charts=[
        visual("Card", 6, "Umsatz und Halbjahresziel", [.02,.04,.32,.42], teal, target=120000),
        visual("Line", 9, "Umsatz im letzten Monat", [.36,.04,.30,.42], blue, target=24000),
        visual("Card", 0, "Gewinn im Zeitraum", [.68,.04,.30,.42], ink, measure=profit),
        visual("Column", 5, "Gewinn gegenüber Monatsplan", [.02,.50,.46,.46], teal, measure=f"[{variance}]"),
        visual("Column", 7, "Umsatz nach Gebiets-ID", [.50,.50,.48,.46], blue, detail=1),
    ]), dict(name="Anteile", size=0, filters=[], charts=[
        visual("Column", 8, "Anteile nach Gebiets-ID", [.02,.04,.56,.91], blue, detail=1),
        visual("Ring", 0, "Umsatz nach Region", [.60,.04,.38,.91], teal, dimension=1)
    ])]
    b["pages"][1]["charts"][1]["x"] = 1
    if en:
        for page, title, labels in zip(b["pages"], ["Targets and trends", "Shares"], [
            ["Revenue and half-year target", "Last month's revenue", "Profit for the period",
             "Profit vs. monthly plan", "Revenue by market ID"],
            ["Shares by market ID", "Revenue by region"]
        ], strict=True):
            page["name"] = title
            for chart, label in zip(page["charts"], labels, strict=True):
                chart["title"] = label
    return b


def query_fixture(en=False):
    book = fixture(en)
    table = book["tables"][0]
    cols = table["columns"]
    result = "Profit" if en else "Ergebnis"
    book["queries"] = [dict(columns=cols.copy(), steps=[
        {"Trim": {"field": cols[0]}},
        "Unique",
        {"Calculate": {"name": result, "expr": f"[{cols[2]}] - [{cols[3]}]"}},
        {"Sort": {"field": result, "ascending": False}},
    ])]
    cols.append(result)
    for row in table["rows"]:
        row.append(str(int(row[2]) - int(row[3])))
    table["rows"].sort(key=lambda row: int(row[-1]), reverse=True)
    return book


EXAMPLES = {"sales": fixture, "analysis": analytics_fixture, "query": query_fixture}


def examples():
    for lang in ("de", "en"):
        for key, make in EXAMPLES.items():
            yield f"examples/{key}-{lang}.icraft", make(lang == "en")


# Only these captures belong in the public archives. Retain the original image URLs.
VIEWS = {
    "dashboard": [], "dashboard-dark": ["--dark", "--tools"],
    "analysis": [], "model": ["--model"], "data": ["--data"],
    "query": ["--query"], "viewer": ["--viewer"], "print": ["--studio"],
    "jobs": ["--jobs"], "file-menu": ["--file"],
}


def captures():
    for en in (False, True):
        for view, flags in VIEWS.items():
            name = {"dashboard": "dashboard-light", "dashboard-dark": "dashboard"}.get(view, view) if en else view
            yield name + ("-en" if en else ""), en, view, (["--en"] if en else []) + flags


def main(views=None):
    (OUT / "examples").mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory(dir=ROOT / "target") as tmp:
        env = dict(os.environ, LOCALAPPDATA=tmp, APPDATA=tmp)
        for relative, report in examples():
            test = Path(tmp) / Path(relative).name
            test.write_text(json.dumps(report, ensure_ascii=False), encoding="utf-8")
            subprocess.run([EXE, "--check-report", test], check=True, cwd=tmp, timeout=45, env=env)
            test.replace(OUT / relative)
        for name, en, view, flags in captures():
            if views is not None and view not in views:
                continue
            key = view if view in EXAMPLES else "sales"
            lang = "en" if en else "de"
            title = {"sales": ("Vertrieb", "Sales"), "query": ("Abfrage", "Query"),
                     "analysis": ("Analyse", "Analysis")}[key][en]
            p = Path(tmp) / f"{title} 2026.icraft"
            p.write_bytes((OUT / f"examples/{key}-{lang}.icraft").read_bytes())
            dest = OUT / f"{name}.png"
            # A minimized window can yield only the title bar on Windows.
            # Validate the new capture before replacing the documentation.
            for attempt in range(3):
                capture = Path(tmp) / f"{name}-{attempt}.png"
                subprocess.run([EXE, "--screenshot", capture, *([p] if view != "file-menu" else []), *flags],
                               check=True, cwd=tmp, timeout=45, env=env)
                header = capture.read_bytes()[:24]
                if header.startswith(b"\x89PNG\r\n\x1a\n") and len(header) == 24:
                    width, height = struct.unpack_from(">II", header, 16)
                    if width >= 1000 and height >= 650:
                        capture.replace(dest)
                        print(dest.name, width, height)
                        break
            else:
                raise RuntimeError(f"Unable to capture a full-size preview for {name}")


if __name__=="__main__":
    main()
