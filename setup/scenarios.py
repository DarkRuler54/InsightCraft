"""Eight local dashboards with independent numerical checks against the Windows binary."""
import argparse
import csv
from decimal import Decimal, ROUND_HALF_UP
import json
import math
import os
from pathlib import Path
import subprocess
import tempfile
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parents[1]
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text("utf8"))["package"]["version"]
BASENAME = f"InsightCraft-{VERSION}-Praxis"
TEAL, NAVY, BLUE = [7, 127, 116], [27, 55, 85], [35, 101, 175]
VIOLET, OCHRE = [98, 79, 165], [178, 79, 34]
MONTHS = "Jan Feb Mär Apr Mai Jun Jul Aug Sep Okt Nov Dez".split()


def data(columns, rows):
    return [dict(zip(columns.split(), row, strict=True)) for row in rows]


def sum_field(rows, col):
    return sum(r[col] for r in rows)


def metric(name, formula, expected):
    return name, formula, expected


def total(col):
    return metric("Summe " + col, f"SUM([{col}])", lambda rs: sum_field(rs, col))


def delta(name, positive, negative):
    return metric(name, f"SUM([{positive}]) - SUM([{negative}])",
                  lambda rs: sum(r[positive] - r[negative] for r in rs))


def rounded_ratio(a, b, places=2):
    # DAX increases the absolute value of a tie (Python round uses ties-to-even).
    return float((Decimal(a) / Decimal(b)).quantize(Decimal(1).scaleb(-places), rounding=ROUND_HALF_UP))


def percent(name, numerator, denominator):
    return metric(name, f"ROUND(DIVIDE(100 * SUM([{numerator}]), SUM([{denominator}])), 2)",
                  lambda rs: rounded_ratio(100 * sum_field(rs, numerator), sum_field(rs, denominator)))


def graph(kind, title, field, series, **extras):
    return kind, title, field, series, extras


def cases():
    household = data("Monat Halbjahr Einnahmen Wohnen Alltag Reisen", [
        (m, "H1" if i < 6 else "H2", 3150 + 300 * (i == 5) + 850 * (i == 10),
         1120 + 60 * (i > 7), expenses, holiday)
        for i, (m, expenses, holiday) in enumerate(zip(
            MONTHS, [870, 690, 745, 840, 770, 930, 825, 765, 690, 918, 850, 1250],
            [0, 0, 120, 420, 0, 100, 1450, 620, 0, 0, 0, 160], strict=True))])
    spent = metric("Gesamtausgaben", "SUM([Wohnen])+SUM([Alltag])+SUM([Reisen])",
                   lambda rs: sum(r["Wohnen"] + r["Alltag"] + r["Reisen"] for r in rs))
    savings = metric("Rücklage", "SUM([Einnahmen]) - [Gesamtausgaben]",
                     lambda rs: sum_field(rs, "Einnahmen") - spent[2](rs))
    yield "01-Haushalt", household, "Halbjahr", [
        ("Haushaltsbuch", "Privat  /  Jahresbudget 2026",
         [("Einnahmen in €", total("Einnahmen")), ("Ausgaben in €", spent), ("Übrig in €", savings)],
         graph("Column", "Ausgaben und Einkommen in €", "Monat", spent, second="Einnahmen"),
         graph("Column", "Monatliche Rücklage in €", "Monat", savings, conditional=True))]

    stock = data("Artikel Lager Anfang Zugang Abgang Minimum Preis", [
        ("Adapter", "West", 132, 15, 96, 80, 14), ("Kabel", "Nord", 215, 84, 105, 150, 6),
        ("Sensor", "West", 85, 24, 64, 70, 29), ("Regler", "Süd", 58, 12, 14, 30, 45),
        ("Akku", "Nord", 140, 16, 95, 90, 39), ("Relais", "Süd", 70, 35, 19, 50, 11),
        ("Netzteil", "West", 80, 16, 44, 60, 35), ("Display", "Süd", 45, 28, 27, 50, 84)])
    def units(r):
        return r["Anfang"] + r["Zugang"] - r["Abgang"]
    count = metric("Endbestand", "SUM([Anfang])+SUM([Zugang])-SUM([Abgang])",
                   lambda rs: sum(map(units, rs)))
    value = metric("Bestandswert", "SUMX(([Anfang]+[Zugang]-[Abgang])*[Preis])",
                   lambda rs: sum(units(r)*r["Preis"] for r in rs))
    reorder = metric("Bestellbedarf", "SUMX(IF([Minimum]>[Anfang]+[Zugang]-[Abgang],"
                     "[Minimum]-[Anfang]-[Zugang]+[Abgang],0))",
                     lambda rs: sum(max(0, r["Minimum"] - units(r)) for r in rs))
    yield "02-Lager", stock, "Lager", [
        ("Material", "Lager  /  Nachschub im Juni",
         [("Vorrat in Stück", count), ("Warenwert in €", value), ("Nachbestellen in Stück", reorder)],
         graph("Column", "Bestand und Mindestmenge", "Artikel", count, second="Minimum"),
         graph("Bar", "Fehlende Stück je Artikel", "Artikel", reorder, color=OCHRE, ranked=True))]

    regions = ["Nord", "West", "Süd", "Ost"]
    sales = data("Monat Region Umsatz Kosten Vorjahr Plan Stunden Kapazität Menge Defekt", [
        (month, region, amount, amount * 7 // 10 + 140 * k + m * 36,
         4250 + k*330 + (m+1)*270, 4600 + k*450 + m*320, 95 + (m*15 + k*19) % 62,
         160, 420 + 17*m + 25*k, 3 + (m*3 + k*4) % 17)
        for m, month in enumerate(MONTHS[:6]) for k, region in enumerate(regions)
        for amount in [[4360, 4780, 5220, 4620, 5750, 6830][m] + 440*k + (m*k*76) % 530]])
    gain = delta("Rohertrag", "Umsatz", "Kosten")
    margin = metric("Ertragsmarge", "ROUND(100 * DIVIDE([Rohertrag], SUM([Umsatz])), 2)",
                    lambda rs: rounded_ratio(100 * gain[2](rs), sum_field(rs, "Umsatz")))
    yoy = delta("Veränderung", "Umsatz", "Vorjahr")
    sales_page = ("Vertrieb", "Vertrieb  /  Januar bis Juni 2026",
                  [("Umsatz in €", total("Umsatz")), ("Rohertrag in €", gain), ("Marge in %", margin)],
                  graph("Column", "Umsatz und Vorjahr in €", "Monat", total("Umsatz"), second="Vorjahr"),
                  graph("Bar", "Zum Vorjahr in €", "Region", yoy, ranked=True))
    yield "03-Vertrieb", sales, "Region", [sales_page]

    people = data("Monat Team Soll Arbeit Urlaub Krankheit", [
        (month, team, hours, hours - days - sick, days, sick)
        for m, month in enumerate(MONTHS[:6])
        for k, team in enumerate(["Service", "Technik", "Logistik", "Support"])
        for hours, days, sick in [(160*(3+k), 8 * (2 + (3*m+k) % 9), 8 * ((m+2*k) % 5 + 1))]])
    absence = percent("Krankheitsquote", "Krankheit", "Soll")
    yield "04-Personal", people, "Team", [
        ("Kapazität", "Personal  /  Arbeitszeit im ersten Halbjahr",
         [("Arbeitsstunden", total("Arbeit")), ("Urlaubsstunden", total("Urlaub")), ("Krankenstand in %", absence)],
         graph("Column", "Arbeitszeit und Soll in Stunden", "Monat", total("Arbeit"), second="Soll"),
         graph("Bar", "Krankenstand nach Team in %", "Team", absence, ranked=True, color=VIOLET))]

    budget = data("Monat Quartal Plan Ist", [
        (MONTHS[(m+3)%12], "Q"+str(1+m//3), p, p+diff)
        for m, (p, diff) in enumerate(zip([18200, 17500, 18300, 19900, 19500, 19100,
                                           21000, 24500, 25800, 18200, 18400, 19800],
                                          [320, -210, 900, -820, -940, 70, 460, -580, 840, 400, -920, -410], strict=True))])
    diff = delta("Restbudget", "Plan", "Ist")
    yield "05-Finanzen", budget, "Quartal", [
        ("Budget", "Finanzen  /  April 2025 bis März 2026",
         [("Kostenplan in €", total("Plan")), ("Istkosten in €", total("Ist")), ("Budgetrest in €", diff)],
         graph("Column", "Istkosten und Plan in €", "Monat", total("Ist"), second="Plan"),
         graph("Column", "Budgetrest je Quartal in €", "Quartal", diff, conditional=True))]

    projects = data("Phase Team Start Ende Budget Kosten Fertig", [
        ("Konzept", "Produkt", 1, 5, 6000, 6400, 100), ("Entwurf", "Produkt", 4, 12, 9200, 8300, 100),
        ("Pilot", "Technik", 9, 18, 18800, 17850, 92), ("Schulung", "Service", 14, 20, 3800, 2240, 64),
        ("Test", "Technik", 16, 24, 7200, 3800, 60), ("Einführung", "Service", 23, 28, 6800, 970, 16),
        ("Abnahme", "Produkt", 28, 30, 2100, 80, 0)])
    progress = metric("Fortschritt", "ROUND(DIVIDE(SUMX([Fertig]*[Budget]), SUM([Budget])), 1)",
                      lambda rs: rounded_ratio(sum(r["Fertig"]*r["Budget"] for r in rs), sum_field(rs, "Budget"), 1))
    yield "06-Projekt", projects, "Team", [
        ("Einführung", "Projekt  /  Einführung im September",
         [("Budget in €", total("Budget")), ("Istkosten in €", total("Kosten")), ("Fortschritt in %", progress)],
         graph("Column", "Zeitplan in Kalendertagen", "Phase", total("Start"), second="Ende", style=11),
         graph("Bar", "Fortschritt pro Phase in %", "Phase", total("Fertig"), color=VIOLET))]

    production = data("Woche Linie Menge Defekt Soll", [
        ("KW "+str(12+w), line, 1500+75*k+66*w+((k+1)*(w+2)*57)%360, 10+(k*15+w*7)%46, 1760+k*70+50*w)
        for w in range(8) for k, line in enumerate(["Fräsen", "Pressen", "Schweißen", "Montage"])])
    scrap = percent("Ausschussquote", "Defekt", "Menge")
    good = delta("Gutmenge", "Menge", "Defekt")
    yield "07-Produktion", production, "Linie", [
        ("Ausbringung", "Produktion  /  Werk 01",
         [("Gutmenge in Stück", good), ("Ausschuss in Stück", total("Defekt")), ("Ausschuss in %", scrap)],
         graph("Column", "Gutmenge und Soll in Stück", "Woche", good, second="Soll"),
         graph("Bar", "Ausschuss nach Linie in Stück", "Linie", total("Defekt"), ranked=True, style=4, color=OCHRE))]

    utilization = percent("Auslastung", "Stunden", "Kapazität")
    yield "08-Management", sales, "Region", [
        ("Ergebnis", "01  /  Ergebnis im ersten Halbjahr", sales_page[2],
         graph("Column", "Umsatz und Plan in €", "Monat", total("Umsatz"), second="Plan"),
         graph("Ring", "Rohertrag nach Region", "Region", gain)),
        ("Auslastung", "02  /  Personaleinsatz",
         [("Einsatz in Stunden", total("Stunden")), ("Kapazität in Stunden", total("Kapazität")), ("Auslastung in %", utilization)],
         graph("Line", "Auslastung im Halbjahr in %", "Monat", utilization, average=True),
         graph("Bar", "Reserve in Stunden", "Region", delta("Reserve", "Kapazität", "Stunden"), ranked=True)),
        ("Qualität", "03  /  Qualität",
         [("Produziert in Stück", total("Menge")), ("Gutmenge in Stück", good), ("Ausschuss in %", scrap)],
         graph("Area", "Ausschuss im Halbjahr in %", "Monat", scrap, color=VIOLET),
         graph("Bar", "Gutmenge nach Region", "Region", good, ranked=True))]


def compose(rows, selector, pages):
    columns = list(rows[0])
    table = dict(name="Daten", columns=columns, rows=[[str(r[c]) for c in columns] for r in rows])
    report = dict(version=3, tables=[table], measures=[], links=[], pages=[])
    metrics = {}
    choices = sorted({row[selector] for row in rows})
    bookmarks = [dict(name="Alle", filters=[])] + [
        dict(name=name, filters=[dict(table=0, col=columns.index(selector), op=0, term=name)])
        for name in choices]
    for i, (name, title, cards, left, right) in enumerate(pages):
        charts = []
        report["pages"].append(dict(name=name, size=0, filters=[], bookmarks=bookmarks, charts=charts))

        def add(kind, label, coords, color, axis=None, measure=None, **options):
            chart = dict(kind=kind, table=0, x=columns.index(axis) if axis else None, y=None,
                         title=label, bounds=coords, color=color, labels=True, order=0, agg=0,
                         options=options, design={})
            if measure:
                metric_name, formula, _ = measure
                metrics[metric_name] = formula
                options["measure"] = f"[{metric_name}]"
            charts.append(chart)
            return chart

        add("Text", title, [.024, .022, .68, .081], NAVY)
        if len(pages) > 1:
            following = pages[(i + 1) % len(pages)][0]
            button = add("Text", f"→  {following}", [.763, .022, .22, .081], TEAL)
            button["design"]["target_page"] = following
        for n, (heading, measure) in enumerate(cards):
            add("Card", heading, [.02 + .327*n, .131, .305, .236],
                [TEAL, BLUE, NAVY][n], measure=measure)
        for n, (kind, heading, axis, measure, settings) in enumerate([left, right]):
            secondary = settings.get("second")
            bounds = [[.02, .409, .54, .553], [.588, .409, .392, .553]][n]
            chart = add(kind, heading, bounds, settings.get("color", [TEAL, BLUE][n]), axis, measure)
            chart["design"].update(style=settings.get("style", 0), average=settings.get("average", False),
                                   sync=len(pages) > 1 and axis == selector)
            if secondary:
                # A line near a column top may obscure its value label.
                chart["labels"] = secondary == "Einnahmen"
                chart["options"].update(mode=2, detail=columns.index(secondary))
            if settings.get("conditional"):
                chart["options"].update(conditional=True, threshold=0)
            if settings.get("ranked"):
                chart["order"] = 1
    report["measures"] = [dict(table=0, name=n, expression=f, folder="Bericht") for n, f in metrics.items()]
    return report


def check_export(path, rows, selector, pages):
    """Compare every exported cell against Python sums, grouping and ratios."""
    text = path.read_text(encoding="utf-8")
    payload = json.loads(text.split('id="results">', 1)[1].split("</script>", 1)[0])
    totals = [0, 0, 0]  # selector states, per-state page count, numeric checks
    views = payload["views"]
    choices = [None] + sorted({r[selector] for r in rows})
    if [v["label"] for v in views] != choices:
        raise ValueError(f"{path.name}: incomplete selector output")
    for view in views:
        selected = view["label"]
        subset = [r for r in rows if selected is None or r[selector] == selected]
        totals[0] += 1
        for page, (name, _, cards, left, right) in zip(view["pages"], pages, strict=True):
            totals[1] += 1
            context = (path.name, name, selected)
            charts = [c for c in page["charts"] if c["kind"] != "text"]
            if page["name"] != name or len(charts) != 5:
                raise ValueError(f"Incorrect page {context}")

            def verify(raw, expected, label):
                value = float(str(raw).replace(",", "."))
                if not math.isclose(value, expected, rel_tol=1e-10, abs_tol=1e-8):
                    raise ValueError(f"{context} {label}: {value} differs from {expected}")
                totals[2] += 1

            for chart, (label, (_, _, formula)) in zip(charts[:3], cards, strict=True):
                if chart["kind"] != "card" or len(chart["rows"]) != 1:
                    raise ValueError(f"{context}: missing card {label}")
                verify(chart["rows"][0][1], formula(subset), label)
            for chart, (kind, label, field, series, opts) in zip(charts[3:], (left, right), strict=True):
                grouped = {}
                for row in subset:
                    grouped.setdefault(row[field], []).append(row)
                cells = chart["rows"]
                if chart["visual"] != kind or len(cells) != len(grouped) or {r[0] for r in cells} != set(grouped):
                    raise ValueError(f"{context}: incorrect categories for {label}")
                for key, raw, *extra in cells:
                    verify(raw, series[2](grouped[key]), f"{label} {key}")
                    if "second" in opts:
                        verify(extra[0], sum_field(grouped[key], opts["second"]), f"{label} {key} line")
                    elif extra:
                        raise ValueError(f"{context}: unexpected metric {extra}")
    return totals


def build(exe: Path, destination: Path, renders: Path | None = None):
    exe = exe.resolve(strict=True)
    destination = destination.resolve()
    destination.parent.mkdir(exist_ok=True, parents=True)
    counts = [0, 0, 0]
    with tempfile.TemporaryDirectory(dir=destination.parent) as temp:
        stage = Path(temp)
        contents = [ROOT / "PRAXIS17.md"]
        env = dict(os.environ, LOCALAPPDATA=temp, APPDATA=temp)

        def run(*args):
            subprocess.run([exe, *args], cwd=temp, check=True, timeout=90, env=env)

        for name, rows, selector, pages in cases():
            report = compose(rows, selector, pages)
            raw = json.dumps(report, ensure_ascii=False, indent=2).encode("utf-8")
            source, web, table = [stage / f"{name}.{ext}" for ext in ["icraft", "html", "csv"]]
            source.write_bytes(raw)
            with table.open("w", encoding="utf-8-sig", newline="") as stream:
                writer = csv.DictWriter(stream, fieldnames=list(rows[0]), delimiter=";")
                writer.writeheader()
                writer.writerows(rows)
            run("--check-report", source)
            run("--export-web", source, web, "--selector", "Daten", selector)
            checked = check_export(web, rows, selector, pages)
            counts = [a + b for a, b in zip(counts, checked, strict=True)]
            if renders:
                renders.mkdir(parents=True, exist_ok=True)
                output = stage / f"{name}.png"
                run("--print", source, output)
                if output.read_bytes()[:8] != b"\x89PNG\r\n\x1a\n":
                    raise ValueError(f"Invalid rendering for {name}")
                output.replace(renders / output.name)
            if source.read_bytes() != raw:
                raise ValueError(f"Source changed: {name}")
            contents.extend([source, web, table])
            print(name, "passed", checked)
        if len(contents) != 25:
            raise RuntimeError("Missing practice report")
        temp_zip = stage / "checked.zip"
        with zipfile.ZipFile(temp_zip, "w") as archive:
            for file in contents:
                archive.writestr(zipfile.ZipInfo(BASENAME + "/" + file.name), file.read_bytes(),
                                 compress_type=zipfile.ZIP_DEFLATED, compresslevel=9)
        with zipfile.ZipFile(temp_zip) as archive:
            if archive.testzip() is not None or len(archive.namelist()) != len(contents):
                raise ValueError("Invalid archive")
            for file in contents:
                if archive.read(BASENAME + "/" + file.name) != file.read_bytes():
                    raise ValueError(f"Damaged archive member: {file.name}")
        temp_zip.replace(destination)
    print(f"8 reports, {counts[0]} selector states, {counts[1]} pages, {counts[2]} independent numerical checks.")
    return destination


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--exe", type=Path, default=ROOT / "target/release/InsightCraft.exe")
    cli.add_argument("--archive", type=Path, default=ROOT / "target" / f"{BASENAME}.zip")
    cli.add_argument("--renders", type=Path)
    opt = cli.parse_args()
    build(opt.exe, opt.archive, opt.renders)

