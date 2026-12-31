# InsightCraft

Deutsch · [English](README.en.md) · [Änderungen in 1.7.1](CHANGELOG.md) · [Testbericht](TESTBERICHT.md)

InsightCraft ist ein freier, lokaler Berichtsdesigner für Windows. Importiere zum Beispiel Verkaufszahlen, verbinde sie mit einer Regionstabelle und prüfe per Klick, wie sich das Ergebnis zusammensetzt. Für lokale Berichte brauchst du weder ein Konto noch Internet. Die Oberfläche unterstützt Deutsch und Englisch sowie ein helles und ein dunkles Design.

![Umsatz, Kosten und Ergebnis mit Monatsvergleich und Umsatz nach Region](docs/dashboard.png)

Du kannst den abgebildeten Bericht aus dem Release separat als `InsightCraft-1.7.1-Beispiel-Vertrieb.icraft` über **Datei → Öffnen** laden. Die Zahlen sind frei erfunden. Mit **F1 → Beispiel und Offline-Handbuch** kannst du das integrierte Beispiel auch direkt öffnen. Die acht weiteren Berichte gibt es im separaten Praxispaket.

Zum Ausprobieren des Modellexports stehen `InsightCraft-1.7.1-Modell-PBIP.zip` und `InsightCraft-1.7.1-Modell.pbit` bereit. Entpacke das ZIP vollständig. Öffne die enthaltene `InsightCraft.pbip` oder die einzelne `.pbit` über **Datei → Power BI · Import/Export → Eingebettete Daten aus PBIP/PBIT öffnen …**. Prüfe auf **Überblick** die Ergebnisse für alle Regionen. Bei 118.600 € Umsatz und 81.289 € Kosten beträgt der Gewinn 37.311 €. Das separate `InsightCraft-1.7.1-Beispiel-PBIP.zip` enthält nur die Ergebnisse je Visual.

## Installation

**Ohne Installation starten** geht mit `InsightCraft-1.7.1-Windows-x64.zip`. Entpacke die Datei vollständig und starte `InsightCraft.exe` oder verwende `InsightCraft.exe --portable` für das Profil im Unterordner `UserData`. Mehr dazu in der [Anleitung](setup/portable.md).

Starte `InsightCraft-1.7.1-Setup-x64.exe` unter Windows 10 oder 11 auf x64 mit einem OpenGL-fähigen Grafiktreiber. Wähle dein Benutzerkonto oder eine Installation für alle Benutzer mit Administratorrechten. Bei einem Update den alten Umfang beibehalten. Das Offline-Setup ist unsigniert. Windows kann einen unbekannten Herausgeber anzeigen.

Version 1.7.1 öffnet Berichte der bisherigen Versionen und speichert weiterhin Formatversion 3. Im Explorer kannst du für `.icraft` und `.ictemplate` über **Öffnen mit** InsightCraft wählen. Speichere beim Umstieg unter einem neuen Namen, weil ältere Versionen neue Abfrageschritte und Formeln unter Umständen nicht verstehen.

## Korrekturen in 1.7.1

- Manuelle Seitenfilter bleiben nach einem Achsenwechsel wirksam. Beim Duplizieren einer Vergleichskarte bleiben Ausnahmen für Klickfilter erhalten.
- Kontrolliere bei bestehenden Berichten insbesondere `DISTINCTCOUNT` auf Spalten mit Leerwerten. Ein vorhandener Leerwert zählt jetzt einmal. Lange ganzzahlige Schlüssel bleiben beim Filtern und Sortieren getrennt.
- Der Import berücksichtigt mehrzeilige CSV-Felder mit Leerraum vor den Anführungszeichen. Unlesbare Excel-Blattverweise und ODS-Formeln ohne gespeichertes Ergebnis lösen eine Fehlermeldung aus.
- Die [lokalen Aufträge](LOKAL17.md) verwenden in neuen Vorlagen einen absoluten Berichtspfad. HTML-Titel folgen der Auswahl im Browser. Ein Exportfehler schaltet die automatische Datenaktualisierung nicht mehr aus.

## Neu in 1.7.0

- **[Lokale Arbeitsabläufe](LOKAL17.md)** umfassen einen Viewer, Versionssicherung, Reparaturkopien, Zeitpläne und ein Druckstudio für Vektor-PDF, SVG, PNG und PowerPoint.
- **[Datenimport](DATEN17.md)** kombiniert Monatsordner, prüft die Datenqualität und verarbeitet große Textdateien in Blöcken. Optionale lokale Adapter ergänzen DuckDB, Parquet, Access, PDF, XLS und XLSB.
- **[Modell und Abfragen](MODELL17.md)** unterstützen weitere Beziehungsarten, berechnete Tabellen, Kalender, Parameter und Ähnlichkeitsabgleiche.
- **[Berichtsdesigner](DESIGN17.md)** bietet elf zusätzliche Diagrammansichten, Mehrfachauswahl, Ebenen, Filterziele und Was-wäre-wenn-Szenarien.
- **[Acht Praxisberichte](PRAXIS17.md)** demonstrieren typische Analysen mit synthetischen Testdaten.

### Einstieg

- **Mehrere Dateien laden.** Markiere mehrere lokale Dateien oder ziehe einen Datenordner ins Fenster. Die Vorschau zeigt die erkannten Tabellen. Quelle und Bericht sollten in getrennten Ordnern liegen.
- **Quellen gezielt aktualisieren.** Bei bestehenden Verbindungen öffnet **Aktualisieren** die Quellenauswahl. Wähle die Tabellen aus, die neue Daten bekommen sollen. Kontrolliere die Auswahl besonders bei gleichnamigen Arbeitsblättern.
- **Änderungen schützen.** Wenn eine geöffnete Berichtsdatei inzwischen von einem anderen Programm geändert oder gelöscht wurde, warnt InsightCraft beim Speichern. Verwende **Speichern unter**, um die eigenen Änderungen in einer neuen Datei zu sichern.
- **Lokal arbeiten.** SQLite ist die vorausgewählte Datenbank. Die Verarbeitung von Dateien und SQLite-Datenbanken erfolgt auf dem eigenen Rechner. ODBC bleibt eine bewusst einzurichtende Option und kann je nach Verbindung einen Server kontaktieren. Diese Ausgabe enthält weder einen Cloud-Adapter noch ein Teamportal. Du kannst einen Bericht über **Datei → Als HTML speichern** lokal im Browser ansehen.

## Vom ersten Import zur Kennzahl

Speichere die drei Verkaufszeilen als `Vertrieb.csv` und ziehe die Datei ins Fenster.

```csv
Region;Umsatz;Kosten
Nord;120;80
Süd;100;75
Nord;50;40
```

1. Prüfe die Vorschau und wähle **Laden**. Öffne **Neue Spalte**, nenne sie `Ergebnis` und berechne `[Umsatz] - [Kosten]`. In der ersten Zeile steht jetzt **40**.
2. Erstelle in der Berichtsansicht ein Säulendiagramm mit `Region` als Kategorie. Lege unter **Erstellen** die dynamische Kennzahl `SUM([Umsatz]) - SUM([Kosten])` fest. Du erhältst **50** für Nord und **25** für Süd. Ein Klick auf eine Kategorie filtert die Seite. Ein zweiter Klick hebt die Auswahl auf.
3. Speichere den Bericht als `.icraft`. Ändere in der CSV den ersten Umsatz von 120 auf 130 und speichere die CSV. Wähle **Daten & Ausgabe → Quellen aktualisieren** und anschließend **Auswahl aktualisieren**. Die berechnete Spalte beginnt jetzt mit **50**, die Säule für Nord steigt auf **60**.
4. Über **Strg+K** erreichst du Befehle per Suche. Unter **Abfrageschritte** kannst du Transformationen prüfen, verschieben und entfernen. Eine Aktualisierung spielt die Schritte erneut ab und ersetzt manuelle Zeilenänderungen. Nach dem Öffnen einer gespeicherten Datei kannst du die Quelle erneut zuweisen oder dein eigenes Verbindungsprofil laden.

## Daten und Analysen

| Aufgabe | Möglichkeiten |
| --- | --- |
| Dateien laden | CSV, TSV, TXT, JSON, JSONL, XML, ZIP, ODS sowie sichtbare XLSX-Blätter. Excel-Formeln vor dem Import neu berechnen und speichern. |
| Daten vorbereiten | Sortieren, filtern, Leerzeichen entfernen, Texte ersetzen, Duplikate entfernen, Spalten umbenennen, berechnen und löschen. |
| Rechnen | Spaltenformeln mit Feldbezügen, Prozenten, Rundung und Datumsfunktionen. Dynamische Kennzahlen berechnen Gruppen und Gesamtergebnisse im aktuellen Filterkontext. |
| Modellieren | Gerichtete Beziehungen, Prüfung auf fehlende und doppelte Schlüssel, Kategorien aus verknüpften Tabellen. |
| Berichte gestalten | Mehrere Seiten, Diagramme, Kennzahlkarten, Texte, Matrix, Datenschnitte, Kombination aus Säulen und Linie, bedingte Farben und Offline-Weltkarte mit Koordinaten. |
| Details untersuchen | Datum nach Jahr, Quartal, Monat und Tag gliedern. Strg+Klick öffnet die nächste Datumsebene, Umschalt+Klick zeigt die zugrunde liegenden Zeilen unterstützter Auswertungen. |
| Exportieren | CSV oder XLSX mit Spaltenauswahl und explizitem Datenumfang. PNG oder PDF für die aktuelle Seite, PDF zusätzlich für alle Seiten. Rasterausgabe in Fensterauflösung. |

![Modellansicht mit Schlüsselfeldern und gerichteter Verknüpfung](docs/model.png)

Für eine pro Gruppe neu berechnete Marge in Prozent eignet sich `DIVIDE(SUM([Umsatz]) - SUM([Kosten]); SUM([Umsatz])) * 100`. Der Ausdruck kann direkt am Visual stehen oder als benannte Modellkennzahl gespeichert werden. In Ausdrücken sind unter anderem `AVERAGE`, `COUNT`, `MEDIAN` und `DISTINCTCOUNT` verfügbar.

### Zahlen, Datumsangaben und Text prüfen

- **Zahlen.** Die automatische Erkennung versteht unter anderem `1.234.567,89`, `1,234,567.89`, `1 200,50 €` und `($125.00)`. Der letzte Wert entspricht −125. Eine einzelne Interpunktion zählt als Dezimalzeichen. `1,234` bedeutet daher 1,234. Schreibe eintausendzweihundertvierunddreißig als `1234` oder gib im M-Editor die Kultur ausdrücklich an. Fehlerhaft gruppierte Ziffernfolgen wie `1 2 3` werden nicht als Zahl erkannt.
- **Datum.** Am eindeutigsten ist `2026-04-03`. Auch `03.04.2026`, Zeitangaben und eindeutige Schreibweisen wie `12/31/2026` werden erkannt. Für `03/04/2026` brauchst du eine explizite Kultur, beispielsweise `en-US` für den 4. März oder `en-GB` für den 3. April. Bei Zeitstempeln gilt der angegebene Kalendertag.
- **JSON.** Die Objektliste muss eindeutige Schlüssel pro Objekt enthalten. Die importierten Zahlentexte bleiben einschließlich langer Kennungen und Nachkommastellen erhalten. Verwende für Kennungen den Textvergleich. Rechenoperationen nutzen Gleitkommazahlen.
- **Excel.** Textfolgen wie `_x0041_` bleiben beim Export und erneuten Import erhalten. Datumsspalten behalten ihren Kalendertag auch kurz vor Mitternacht. Zeitangaben können Millisekunden enthalten, Zeitdauern im Format `[h]:mm:ss` auch Stunden über 24.

### Datenbanken und Aktualisierung

**Datenbank abfragen** verarbeitet eine einzelne lesende `SELECT`-Abfrage. Für SQLite nutzt InsightCraft die Windows-Bibliothek. Für SQL Server, PostgreSQL, MySQL und weitere ODBC-Quellen brauchst du einen passenden 64-Bit-Treiber, einen DSN oder eine Treiber-Verbindungszeichenfolge und ein Konto mit reinen Leserechten. Der Treiber muss den Lesezugriff bestätigen. Prüfe deine Treiber- und Serverkonfiguration vor dem Einsatz. Der [Testbericht](TESTBERICHT.md) nennt die tatsächlich geprüften Anbindungen.

Die regelmäßige Aktualisierung ist optional. Der Schalter im Dialog für die Quellen gilt für die Sitzung. Unter **Datei → Lokale Aufträge und Diagnose** kannst du eine lokale Aktualisierung beim Öffnen mit dauerhaftem Intervall einrichten. Die Anwendung verwirft bei einem Fehler die gesamte betroffene Aktualisierung. Optional kannst du ein getrenntes Verbindungsprofil speichern.

## Analysebeispiel und Berichtsbausteine

Öffne `InsightCraft-1.7.1-Analyse.icraft` für die Bearbeitung oder `InsightCraft-1.7.1-Analyse.html` für die Ansicht im Browser. Beide Beispiele verwenden synthetische Daten.

![Zielerreichung, letzter Monatsumsatz, Gewinn, Wasserfall und gestapelte Umsätze](docs/analysis.png)

Im HTML-Bericht filtert ein Klick auf eine verknüpfte Kategorie alle Seiten. Über **Daten** wechselst du zur sortierbaren Tabelle. Bei großen Datenreihen, Karten und ungeeigneten Werten zeigt der Browser die Ergebnisse tabellarisch. **Weitere Zeilen** lädt jeweils bis zu 150 weitere Zeilen. Zum Drucken werden die gefilterten Tabellenzeilen der aktiven Seite berücksichtigt. Sind mehr als 150.000 zusätzliche Tabellenzellen nötig, erscheint ein Hinweis. Schränke dann die Auswahl weiter ein.

### Zielwerte und Entwicklungen sichtbar machen

Unter **Visualisierungen → Erstellen** stehen fünf weitere Darstellungen zur Verfügung.

| Darstellung | Verwendung |
| --- | --- |
| Wasserfall | Prüfe, wie sich positive und negative Beiträge zur Gesamtsumme addieren. |
| Tacho | Setze optional einen festen Zielwert für die Kennzahl. |
| KPI | Vergleiche die letzte Kategorie mit dem Ziel oder dem Vorwert. Die Reihenfolge folgt der Quelle, bei Datumsgruppen der Zeitachse. |
| Gestapelt | Wähle als Legende ein Feld aus der Wertetabelle mit bis zu zwölf Werten. Positive und negative Beiträge erscheinen getrennt. |
| 100 % | Vergleiche die Anteile je Kategorie. Diese Ansicht erfordert nichtnegative Werte. |

Ein Klick auf ein Segment filtert nach der Kategorie. Beim Transfer in Modell-PBIP, PBIT und Daten-PBIX bleiben feste Zielwerte statisch. Die Thin-PBIX überträgt keinen Zielwert. Prüfe Kennzahlen, Zuordnungen und Layout im Zielsystem.

### Ranglisten und Datenqualität im M-Editor

Die acht neuen Vorlagen decken Spaltenprofil, Rangliste, Top 10, jede zweite Zeile, leere Anfangszeilen, Spaltenpräfixe, Quartile und den häufigsten Wert ab. Die folgende Abfrage wählt aus der oben angelegten Tabelle die zwei umsatzstärksten **Zeilen**. Für eine Rangliste je Region gruppiere zuerst nach Region.

~~~powerquery
let
    TopN = 2,
    Ranked = Table.AddRankColumn(CurrentTable, "Rang", {"Umsatz", Order.Descending},
        [RankKind = RankKind.Competition])
in
    Table.FirstN(Ranked, TopN)
~~~

`Competition` vergibt bei Gleichstand die Ränge 1, 1, 3, `Dense` die Ränge 1, 1, 2 und `Ordinal` die Ränge 1, 2, 3. Führende `let`-Konstanten können Zahlen, Texte, Datumswerte und einfache Listen enthalten. Beim Laden werden ihre Werte in die gespeicherten Schritte eingesetzt. Für spätere Parameteränderungen kannst du den M-Entwurf im Bericht speichern.

- `Table.Profile` liefert je Spalte Extremwerte, Anzahlen und für numerische Spalten Mittelwert und Stichprobenstreuung. Leere Zellen zählen als eigener Wert. `List.Mode` und `List.Percentile` ergänzen Gruppierungen. Letzteres nimmt ein einzelnes Perzentil zwischen 0 und 1 an.
- `Table.MinN` und `Table.MaxN` wählen nach Sortierschlüsseln aus. `Table.FirstN`, `Table.LastN`, `Table.Skip` und `Table.RemoveLastN` verarbeiten mit `each` zusammenhängende Zeilen bis zur ersten Abweichung.
- `Table.RemoveRows` und `Table.AlternateRows` entfernen Zeilenbereiche oder wiederkehrende Zeilen. `Table.PrefixColumns` und `Table.TransformColumnNames` ändern Überschriften. `Table.Buffer` arbeitet mit den bereits lokal geladenen Tabellen.

### Zeiträume und Zahlungen in DAX

Unter **Modellkennzahlen → Zeitverlauf und Zahlungen** findest du sechs Vorlagen. Bei einem Geschäftsjahr bis 30. Juni berechnet `TOTALYTD(SUM([Umsatz]), [Datum], "6/30")` den Umsatz seit dem 1. Juli. Verwende dafür eine Datumsspalte mit zusammenhängenden Tageswerten.

`CALENDAR`, `DATEVALUE` und Datumsliterale wie `dt"2026-07-01"` arbeiten mit Kalendertagen. Zeitfunktionen wie `DATESYTD` liefern auch virtuelle Tabellen für Variablen und Iteratoren. Hinzu kommen `KEEPFILTERS` mit Tabellen und `TREATAS`, `FIRSTNONBLANK`, `LASTNONBLANK`, deren VALUE-Varianten, `COUNTAX`, `GEOMEANX`, `CONTAINS` und `ISEMPTY`. Für Zahlungen mit unregelmäßigen Terminen stehen `XIRR` und `XNPV` bereit. Lokale Kennzahlen liefern weiterhin Zahlen oder leere Werte.

### Lokale HTML-Ausgabe

Unter **Datei → Als HTML speichern** lassen sich zwei Auswahlfelder kombinieren. Wechsle zwischen unterstützten SVG-Diagrammen und Ergebnislisten. Pro Feld sind bis zu 64 Werte möglich, insgesamt höchstens 512 Kombinationen einschließlich **Alle**. Dieselbe Auswahl kannst du auf der Kommandozeile für einen ungeschützten Bericht mit der Tabelle `Vertrieb` und den Spalten `Region` und `Produkt` angeben.

~~~powershell
$App = Join-Path $env:ProgramFiles "InsightCraft\InsightCraft.exe"
& $App --export-web ".\Vertrieb.icraft" ".\Auswertung.html" --selector Vertrieb Region --selector Vertrieb Produkt | Out-Host
~~~

## PBIX und Datenverbindungen

### PBIX mit eingebetteten Daten

Für den experimentellen Export benötigst du die [optionale Python-Umgebung](bridge/README.md) mit PBIXRay und `pbix-mcp` 0.9.154 aus [requirements-export.txt](bridge/requirements-export.txt). Die Installation der Pakete ist separat. Das Erzeugen der PBIX läuft anschließend lokal und offline.

1. Öffne den Bericht und wähle **Datei → Power BI · Import/Export**.
2. Aktiviere **Modellexport mit allen Datenzeilen** und **Ausgewählte lokale Python-Umgebung ausführen**.
3. Klicke auf **PBIX mit Daten speichern …**, wähle die vertrauenswürdige `python.exe` und einen neuen lokalen Dateinamen.

Der Export schreibt ein VertiPaq-Importmodell für unterstützte Tabellen, Beziehungen und Kennzahlen. Es gelten Obergrenzen von 128 nichtleeren Tabellen, 250.000 Zeilen je Tabelle und vier Millionen Zellen insgesamt. Der Adapter kann große Tabellen auch unter diesen Grenzen ablehnen. Die PBIX darf höchstens 64 MiB groß sein. PBIXRay liest die erzeugte Datei vor der Ausgabe zur Kontrolle wieder ein. Die Prüfung umfasst Zeilenwerte, Kennzahlformeln und Beziehungen. **Alle gespeicherten Zeilen, auch ausgefilterte, sind enthalten.** Die Datei ist unverschlüsselt. Verbindungsdefinitionen, Anmeldedaten aus Verbindungen und Berechtigungen werden nicht übertragen. Prüfe Feldtypen, Formeln, Beschriftungen und sensible Inhalte. Für das Vertriebsbeispiel wurden 140 Werte mit Power BI Desktop abgeglichen. Fremde Layouts und Berechnungen separat prüfen.

Beim Erstellen der PBIX legt der Adapter vorübergehend SQLite-Metadatendateien mit eingebetteten Datenwerten im Windows-Temp-Ordner an. Bei regulärem Abschluss werden sie entfernt. Nach einem Abbruch können Dateien zurückbleiben. Beim regulären Rückimport eigener Daten-PBIX aus 1.6 übernimmt InsightCraft unterstützte Filter, Lesezeichen und Gestaltungseinstellungen aus den Zusatzinformationen, wenn der gespeicherte Layout-Hash zum Bericht passt. Bei fremden oder veränderten Dateien können diese Angaben fehlen. Bewahre die `.icraft`-Datei auf. Für den Austausch eigener Modelle mit diesen Zusatzinformationen eignen sich auch Modell-PBIP und PBIT.

Die Datei `InsightCraft-1.7.1-Modell.pbix` enthält den Beispielbericht mit Daten. Zum Einlesen in InsightCraft verwende **PBIX mit Daten** und die [Importanleitung](bridge/README.md). Der Standardimport beschränkt sich auf sichtbare Felder. Für eigene, freigegebene Berichte kann **Auch ausgeblendete Beziehungsschlüssel einlesen** zusätzlich die Schlüssel aktiver, einseitig filternder 1:n-Beziehungen zwischen sichtbaren Tabellen übernehmen. **Diese Schlüssel werden im Bericht sichtbar und können vertrauliche Werte enthalten.** Prüfe sie vor einer Weitergabe.

Das folgende Beispiel nutzt die installierte Anwendung und die zuvor eingerichtete Python-Umgebung im Benutzerprofil. Gib den vollständigen Pfad zum Interpreter und einen neuen Zielnamen an. Öffne kennwortgeschützte Berichte direkt in der Anwendung. Der letzte Befehl verwendet die erweiterte Schlüsselübernahme. Verwende für den Standardimport `--import-pbix`.

~~~powershell
$App = Join-Path $env:ProgramFiles "InsightCraft\InsightCraft.exe"
$Python = Join-Path $env:LOCALAPPDATA "InsightCraft\pbix-env\Scripts\python.exe"
& $App --export-pbix ".\Vertrieb.icraft" ".\Vertrieb.pbix" $Python | Out-Host
& $App --import-pbix-keys ".\Vertrieb.pbix" ".\Vertrieb-Import.icraft" $Python | Out-Host
~~~

### Verbindungen wiederherstellen

1. Richte deine Datei-, SQLite- oder ODBC-Quellen ein. Auch übernommene DirectQuery-Dashboards werden unterstützt.
2. Wähle **Daten & Ausgabe → Quellen aktualisieren → Profil speichern …** und speichere eine neue lokale `.icconnect`-Datei. Bewahre sie getrennt vom Bericht und privat auf.
3. Öffne später den passenden Bericht mit demselben Windows-Konto. Wähle unter **Quellen aktualisieren** den Befehl **Eigenes Profil laden und aktualisieren …**. Tabellen und Spalten müssen mit Namen und Reihenfolge zum Profil passen. Bestätige die Abfrage nur für ein selbst erstelltes Profil.

Das Profil kann Pfade, SQL, Live-Filter und vollständige ODBC-Verbindungszeichenfolgen einschließlich Kennwörtern enthalten. Windows schützt es mit DPAPI für dein Konto. Beim Laden ersetzt die Anwendung die Verbindungen und fragt die Quellen nach Bestätigung sofort ab. Das kann externe Datenbankserver kontaktieren. Das Öffnen des Berichts allein liest kein Profil und startet keine Abfrage. Bitte keine Profile veröffentlichen.

### Berechnungen und Datenaufbereitung

- Mit `RANKX(ALLSELECTED([Region]), SUM([Umsatz]), , DESC, DENSE)` erhält die umsatzstärkste ausgewählte Region Rang 1. Gleichstände teilen sich einen Rang. `TREATAS` in `CALCULATE` überträgt ausgewählte Werte auch ohne Beziehung auf Zielfelder. `IN` und `CONTAINSROW` prüfen die Zugehörigkeit zu einer Wertemenge.
- `UNION`, `EXCEPT`, `INTERSECT` und `DISTINCT` verarbeiten Tabellen. Eine Gruppierung verwendet eine Quelltabelle. Für `UNION` über verschiedene Quellen kannst du mit `SELECTCOLUMNS` passende Spalten zusammenstellen.
- Zu den neuen Kalenderfunktionen gehören unter anderem `PREVIOUSDAY`, `NEXTDAY`, `PARALLELPERIOD`, Anfangs- und Endbestände, `NETWORKDAYS` mit Feiertagen und ISO-Kalenderwochen mit `WEEKNUM`. Textvergleiche mit Platzhaltern und `CONCATENATEX` sind für Zwischenergebnisse bis 1 MiB verfügbar. Kennzahlen liefern weiterhin Zahlen oder leere Werte.
- Im M-Editor kann `Table.AggregateTableColumn` nach `Table.NestedJoin` mit `LeftOuter` oder `Inner` bis zu 32 Aggregationen berechnen. `Table.Join` unterstützt auch `RightSemi` und `RightAnti`. Nutze `GroupKind.Local` für unmittelbar aufeinanderfolgende Gruppen sowie `List.First`, `List.Last` und `List.StandardDeviation`.
- `Json.Document` verarbeitet lokale Zellinhalte bis 256 KiB. Mit `Table.ExpandListColumn` und `Table.ExpandRecordColumn` kannst du sie in einfache Werte aufteilen. Auch `Text.Split` lässt sich mit einer Listenerweiterung kombinieren.
- Du kannst Tabellen transponieren und Kopfzeilen herauf- oder herabstufen. Das folgende Beispiel erzeugt aus vorhandenen Monatswerten eigene Spalten. Die Namen der Pivotspalten und heraufgestufte Überschriften bleiben im Abfrageschema gespeichert. Unerwartete Überschriften stoppen eine Aktualisierung.

~~~text
let
    S = CurrentTable,
    P = Table.Pivot(S, List.Distinct(S[Monat]), "Monat", "Umsatz", List.Sum)
in
    P
~~~

## Power BI, Berichte und Modellierung

### Welcher Power-BI-Export passt?

Öffne **Datei → Power BI · Import/Export**. Behalte die ursprüngliche `.icraft`-Datei. Die Übertragung kann Visuals vereinfachen und Datentypen ändern. Prüfe Summen, Filter und Feldzuordnungen im Zielsystem.

| Ziel | Auswahl | Inhalt |
| --- | --- | --- |
| Ergebnisse weitergeben | **Projektordner wählen …** mit ausgeschaltetem Modellexport | PBIP mit einer Ergebnistabelle je Visual. Auch einzelne Detailwerte können sichtbar sein. |
| Datenmodell weiterbearbeiten | **Modellexport mit allen Datenzeilen** aktivieren und **Projektordner wählen …** | PBIP mit allen Tabellen, Beziehungen und Kennzahlen für unterstützte Modelle. |
| Modell als einzelne Datei | Modellexport aktivieren und **PBIT mit Daten speichern …** wählen | Experimentelle PBIT mit denselben eingebetteten Daten. |
| Importmodell direkt als PBIX | Modellexport und Python-Ausführung aktivieren, dann **PBIX mit Daten speichern …** wählen | Experimentelle PBIX mit eingebetteten Daten. Zusätzliche Python-Pakete erforderlich. |
| Vorhandenes Modell in Power BI verwenden | **Thin-PBIX mit Liveverweis erstellen …** | Experimentelle PBIX mit Bericht und Verweis auf ein bestehendes Modell. Keine eingebetteten Tabellen. |

**Die PBIT und das PBIP mit Modellexport enthalten sämtliche gespeicherten Zeilen unverschlüsselt, auch ausgefilterte Daten.** Das Berichtskennwort und Zugriffsrechte gelten für diese Ausgaben nicht. Für eine leere Vorlage in InsightCraft verwende **Kopie oder Vorlage**. Das eingebettete Modell liest eine Momentaufnahme. Die ursprünglichen Abfragen und Verbindungen werden nicht eingerichtet. InsightCraft speichert Lesezeichen für den Rückimport als Zusatzinformationen im Modell.

Verwende für den Modellexport eindeutige Namen und eindeutige Schlüssel auf der Eins-Seite jeder Beziehung. Ein Unterschied allein in der Großschreibung reicht nicht. Belege alle Visuals vollständig und nutze die ursprüngliche Datumsebene. Seitenfilter unterstützen Gleichheit und numerische Größer- oder Kleiner-Vergleiche. Beziehungsschlüssel bleiben Text. Prüfe die automatisch gewählten Typen der anderen Spalten, insbesondere bei Datumswerten und Kennungen.

**Eingebettete Daten aus PBIP/PBIT öffnen …** liest eigene Modellexporte ab 1.4. Wähle die `.pbip` im vollständigen Projektordner oder die `.pbit`. Die eingebetteten Tabellen und ihre erzeugten M-Ausdrücke müssen in der erwarteten Form erhalten sein. Für fremde Projekte und reine Ergebnisausgaben nutze den Strukturimport. Der Rückimport ersetzt keine Sicherung.

Für eine **Thin-PBIX** benötigst du eine eigene vertrauenswürdige PBIX mit genau einer unterstützten `pbiServiceLive`-Verbindung. Das Zielmodell muss die verwendeten Tabellen, Felder und benannten Kennzahlen bereits bereitstellen. Verwende Spaltenaggregationen oder Verweise wie `[Gewinn]`. Für eigene Formeln im Visual und Zeilenzählungen lege zuerst passende Kennzahlen in beiden Modellen an. Das Öffnen in Power BI kann Microsoft kontaktieren. Eine Prüfung in Power BI Desktop oder gegen einen produktiven Dienst steht aus.

### Das Live-Dashboard als Berichtsseite verwenden

1. Öffne **Daten & Ausgabe → DirectQuery** und verbinde eine Datenbank. Ein Beispiel für eine passende Abfrage ist `SELECT Region, Stadt, Umsatz FROM Vertrieb`.
2. Wähle **Live-Dashboard**, die beiden Gruppierungen `Region` und `Stadt` sowie die Summe von `Umsatz`. Ein Klick filtert beide Diagramme und die Kennzahl in der Datenbank. Für die geöffnete DirectQuery-Ansicht kannst du eine Aktualisierung alle 15 Sekunden, jede Minute oder alle fünf Minuten einstellen.
3. Klicke auf **Als Berichtsseite übernehmen**. Lass **Nur Momentaufnahme** ausgeschaltet, um während der Sitzung weiter in der Datenbank zu filtern. Klicke auf der neuen Seite in den unveränderten Diagrammen erst eine Region, dann eine Stadt an. Die drei Ergebnisse werden jeweils gemeinsam ersetzt. Die Abfragen laufen nacheinander und können bei gleichzeitigen Änderungen verschiedene Datenstände erfassen.
4. Über der Seite kannst du die Auswahl einzeln entfernen, **Zurücksetzen** oder **Neu abfragen** wählen. Das Zurücksetzen behält die beim Übernehmen aktiven Filter bei. Reguläre Seitenfilter wirken lokal. **Trennen** beendet die Verbindung für alle Tabellen dieses Dashboards einschließlich verbundener Kopien. Die aktuellen Ergebnisse bleiben erhalten.

Mit **Nur Momentaufnahme** bleibt die Seite von Anfang an lokal. In beiden Fällen speichert die Berichtsdatei nur die letzten Ergebnisse dieser Abfragen. Nach dem Wiederöffnen kannst du für eine zuvor verbundene Live-Seite ein passendes eigenes Verbindungsprofil laden.

### Kennzahlen über Gruppen berechnen

Wähle unter **Modellkennzahlen → Virtuelle Tabellen** die Gruppierung `Region`, die Wertspalte `Umsatz` und Top N **1**. **Top-N-Summe** fügt einen Ausdruck in den Editor ein. Mit den unveränderten drei CSV-Zeilen ergibt diese Variante auf einer ungefilterten Kennzahlkarte **170** für Nord.

```text
VAR g = SUMMARIZE('Vertrieb', [Region], "Gesamt", SUM([Umsatz]))
RETURN SUMX(TOPN(1, g, [Gesamt], DESC), [Gesamt])
```

`TOPN` berücksichtigt alle Gruppen mit Gleichstand am letzten Platz. Bis zu acht Sortierkriterien sind möglich. `CALCULATETABLE`, `ADDCOLUMNS`, `SELECTCOLUMNS` und `FILTER` können Zwischentabellen weiterverarbeiten. `SUMMARIZECOLUMNS` gruppiert vorhandene Kombinationen der Quellzeilen. Pro Zwischentabelle gelten maximal 250.000 Zeilen und 32 berechnete Spalten. Die Tabelle besteht nur während der Berechnung. Die fertige Kennzahl liefert eine Zahl oder einen leeren Wert.

`LOOKUPVALUE` sucht per exaktem Textschlüssel auch ohne Beziehung. `ISINSCOPE` und `ISFILTERED` helfen bei kontextabhängigen Auswertungen. Für Verteilungen gibt es unter anderem `MEDIANX`, `PERCENTILEX.INC` und `STDEVX.S`.

### Fehler bei der Datenaufbereitung behandeln

Unter **Abfrageschritte → M-Editor → Vorlagen für Prüfung und Umwandlung** erhältst du bearbeitbare Entwürfe. Im CSV-Beispiel legt dieser Ausdruck eine Zahlenspalte an. Bei einer ungültigen Zahl bleibt das Feld leer.

```text
Table.AddColumn(CurrentTable, "Geprüft",
    each try Number.FromText([Umsatz], "de-DE") otherwise null, type number)
```

`try … otherwise` gilt für unterstützte Einzelwertumwandlungen. Die Formate `de-DE`, `en-US` und `en-GB` sind verfügbar. Direkt nach `Table.TransformColumnTypes` kannst du `Table.RemoveRowsWithErrors` oder `Table.ReplaceErrorValues` verwenden. Filter verstehen Klammern, `and`, `or`, `not` und `List.Contains`. Weitere Beispiele sind `Date.AddMonths`, `Date.EndOfQuarter`, `Text.Proper` und `List.Median` in Gruppierungen.

Mehrere Schritte dürfen dieselbe frühere Tabelle verwenden. Definiere die Schritte der Reihe nach und verwende alle im Ergebnis. Die Grenzen liegen bei 256 KiB Skripttext und 256 erzeugten Schritten. Gleichzeitige Zwischenergebnisse dürfen zusammen höchstens acht Millionen Zellen und 256 MiB Zelltext belegen.

## Berichte, Abfragen und Dashboards

**Auswahl speichern und weitergeben**. Öffne im Beispiel das Filterfenster und klicke unter **Lesezeichen** auf **Nord**. Die Kennzahlen und Diagramme zeigen die Werte dieser Region. Mit **Alle Regionen** erhältst du wieder den Gesamtbericht. Um die Auswahl auf einer anderen Seite zu untersuchen, verwende **Mit Filtern zu …** oder Strg+Klick auf deren Seitenreiter. Die zusätzlichen Filter gelten zusammen mit den dortigen Filtern. Strg+Z macht die Änderung rückgängig. Bis zu 64 Lesezeichen pro Seite speichern die Filterauswahl. Beim Löschen eines dafür benötigten Felds entfallen betroffene Lesezeichen.

**Kennzahlen über Tabellen hinweg**. Im Beispiel verbindet `Gebiete[ID]` die Regionen mit `Vertrieb[ID]`. Die Kennzahl `Umsatz Nord` berechnet `CALCULATE(SUM([Umsatz]), Gebiete[Region]="Nord")`. Im Ausdruckseditor lassen sich verknüpfte Felder und Kennzahlen auswählen. `RELATED` ermittelt einen Wert auf der eindeutigen Seite, `RELATEDTABLE` die zugehörigen Datensätze. Ein Beispiel für eine Mengenbewertung mit einer verbundenen Preistabelle ist `SUMX(Vertrieb, [Menge] * RELATED(Preise[Preis]))`. Eindeutige Schlüssel und gerichtete Beziehungspfade werden benötigt. Rangfolgen mit `RANKX`, `VALUES`, Datumsfenster mit `DATESBETWEEN` und `DATESINPERIOD` sowie weitere Statistik- und Datumsfunktionen sind enthalten. Bei `RANKX` wird eine einzelne Spalte über `ALL`, `ALLSELECTED` oder `VALUES` unterstützt. Kennzahlen liefern Zahlen oder einen leeren Wert.

**Tabellen verknüpfen**. Öffne den M-Editor unter **Abfrageschritte** und nutze den Assistenten für lokale Tabellen. Auf der Tabelle Vertrieb kannst du die Region für jede Buchung ergänzen.

```text
let
    S = CurrentTable,
    J = Table.NestedJoin(S, {"ID"}, #"Gebiete", {"ID"}, "Zuordnung", JoinKind.LeftOuter)
in
    Table.ExpandTableColumn(J, "Zuordnung", {"Region"}, {"Region"})
```

Die neue Ergebnistabelle bleibt an beide Eingabetabellen gebunden. Aktualisiere die Eingaben, um auch mehrstufige Abfragen neu zu berechnen. Änderungen werden gemeinsam übernommen. Bei einem Fehler bleiben die bisherigen Daten erhalten. Wenn du eine abgeleitete Tabelle direkt bearbeiten willst, löse ihre Abfrage. Dabei gehen deren Schritte verloren.

- `Table.Join` bietet innere, linke, rechte, vollständige sowie linke Semi- und Anti-Joins. Schlüssel werden als exakter Zelltext verglichen. Auf `Table.NestedJoin` muss unmittelbar `Table.ExpandTableColumn` folgen.
- `Table.Combine` fügt Tabellen nach Spaltennamen an. `Table.Pivot` benötigt explizite Spaltenwerte und unterstützt optional Summe, Mittelwert, Minimum und Maximum. `Table.Unpivot` und `Table.UnpivotOtherColumns` führen die Gegenrichtung aus.
- Bedingungen, Textverkettung und ausgewählte Textfunktionen stehen in berechneten Ausdrücken bereit. Pro Umformung gelten maximal 250.000 Zeilen, 1.024 Spalten, vier Millionen Zellen und 128 MiB Zelltext.

**Ergebnisse als Power-BI-Projekt ausgeben**. Lass den Modellexport ausgeschaltet. Wähle **Datei → Power BI · Import/Export → Projektordner wählen …**. Im neuen Unterordner `InsightCraft-PBIP` liegt `InsightCraft.pbip`. Den gesamten Ordner zusammenhalten. Entpacke das Beispiel-ZIP vor dem Öffnen vollständig. In Power BI Desktop zum Einlesen der eingebetteten Ergebnisse **Aktualisieren** wählen. Übertragen werden Seiten, Positionen, Titel und berechnete Ergebnisse. Jede Datenvisualisierung nutzt eine eigene importierbare Ergebnistabelle. Spezialdarstellungen wie Karte und Matrix werden vereinfacht als Tabelle übertragen. Die ursprünglichen Abfragen, Datenverbindungen, Beziehungen, DAX-Formeln, Lesezeichen, Zugriffsrechte und Interaktionen werden dabei nicht nachgebildet. Der Export enthält auch potenziell vertrauliche Detailwerte im Klartext. Obergrenzen sind 256 Seiten, 1.024 Visuals und 64 MiB pro Projekt. Die [Microsoft-Dokumentation zu Berichten](https://learn.microsoft.com/en-us/power-bi/developer/projects/projects-report) und [semantischen Modellen](https://learn.microsoft.com/en-us/power-bi/developer/projects/projects-dataset) beschreibt die Projektformate.

**Lokale Stapelverarbeitung.** Mit `--refresh-report` können geplante Aufgaben mehrere Quellen in einem Durchlauf aktualisieren. Die [Anleitung zur Stapelverarbeitung](setup/README.md) beschreibt die separat zu schützende Zuordnungsdatei.

## Weitere Funktionen

**Datei** öffnet ein schmales Menü unter dem Reiter. Der restliche Bericht bleibt unverändert sichtbar. Öffnen mit Alt+F, schließen mit Esc oder einem Klick daneben.

![Geöffnetes Dateimenü ohne Abdunklung](docs/file-menu.png)

### Modellkennzahlen und DAX-Ausdrücke

Wähle ein aggregierendes Visual und öffne **Erstellen → Modellkennzahlen**. Speichere den Ausdruck `SUM([Umsatz]) - SUM([Kosten])` unter dem Namen `Gewinn`. Weitere Visuals können `[Gewinn]` verwenden. Eine zweite Kennzahl für die Marge kann darauf aufbauen.

```text
VAR UmsatzGesamt = SUM([Umsatz])
RETURN DIVIDE([Gewinn], UmsatzGesamt, 0) * 100
```

Der lokale Auswerter unterstützt unter anderem `IF`, `SWITCH`, `SUMX`, `FILTER`, `CALCULATE`, `KEEPFILTERS`, `ALLSELECTED`, `REMOVEFILTERS`, `TOTALYTD` und `SAMEPERIODLASTYEAR`. Verwende für verwandte Tabellen qualifizierte Feldnamen. Zeitvergleiche nutzen zusammenhängende Zeiträume. Einfache Vergleichsfilter in `CALCULATE` ersetzen Filter auf derselben Spalte. Komplexere Bedingungen schränken die vorhandene Auswahl weiter ein. Bis zu 256 Modellkennzahlen und 4.096 Bytes je Formel sind vorgesehen.

### M-Editor und Datenaufbereitung

Öffne **Abfrageschritte → M-Editor**. `CurrentTable` ist die Eingabetabelle. Das folgende Beispiel verwendet die CSV aus der Kurzanleitung.

```text
let
    Quelle = CurrentTable,
    Nord = Table.SelectRows(Quelle, each [Region] = "Nord"),
    Vorschau = Table.FirstN(Nord, 20)
in
    Vorschau
```

Der Editor kann unterstützte Ausdrücke prüfen, als Schritte übernehmen und als M-Text exportieren. Dazu gehören Typumwandlung, Gruppierung, Sortierung, Auswahl, Ersetzen, Auffüllen, Index, Teilen und Zusammenführen von Spalten. Nach dem Wiederöffnen die Quelle neu zuweisen, um frühere Schritte erneut auszuführen. Gespeichert werden die Schritte. Über den M-Editor können Entwürfe und Kommentare optional im Bericht gespeichert werden. Externe Datenquellen im Skript und beliebige M-Funktionen sind ausgeschlossen. Das Einlesen der Daten erfolgt über die Anwendung.

### DirectQuery

Unter **Daten & Ausgabe → DirectQuery** eine SQLite-Datei oder eine der unterstützten ODBC-Verbindungen auswählen. Verwende ein einzelnes `SELECT`, das sich als Unterabfrage eignet, beispielsweise `SELECT Region, Stadt, Umsatz FROM Vertrieb`. Eindeutige Spaltennamen oder Aliase verwenden. Gruppiere nach Region und summiere Umsatz. Ein Klick auf eine Region sendet die Auswahl an die Datenbank. Die nächste Gruppierung lässt sich beispielsweise auf Stadt umstellen.

Es werden bis zu 5.000 Ergebnisgruppen angezeigt. Die Datenbank verarbeitet die Quellzeilen. **Ergebnis in Bericht übernehmen** speichert eine gruppierte Tabelle und ein Diagramm mit einer in der Sitzung aktualisierbaren Abfrage. Normale Interaktionen mit dem übernommenen Diagramm arbeiten mit dieser Tabelle. Die DirectQuery-Ansicht hat eine eigene Verbindung. Prüfe Zahlenformate, NULL-Werte und Datentypen des verwendeten Treibers.

### Power BI importieren

- **Datei → Power BI · Import/Export → Struktur importieren** öffnet unterstützte Layouts aus PBIX, PBIT, PBIP und PBIR. Verfügbare Modellinformationen aus DataModelSchema, model.bim und einem Teil von TMDL können Beziehungen und geeignete Kennzahlen ergänzen. Ein Drag-and-drop einer PBIX-Datei verwendet diesen Strukturimport.
- Für **PBIX mit Daten** die [optionale lokale Python-Brücke](bridge/README.md) mit PBIXRay einrichten. Wähle die vertrauenswürdige PBIX-Datei und die dazugehörige Python-Umgebung aus. **Nur Tabellen** ist hilfreich, wenn die Feldzuordnung im Layout nicht passt. Die Brücke übernimmt sichtbare gespeicherte Werte geeigneter ungeschützter Importmodelle. Der reguläre Datenimport und `--import-pbix` berücksichtigen außerdem unterstützte sichtbare Kennzahlen und aktive, einseitig filternde 1:n-Beziehungen zwischen sichtbaren Feldern. **Nur Tabellen, ohne Layout** und der eigenständige Python-Konverter lassen die Übernahme von Beziehungen und Kennzahlen aus dem PBIX-Modell aus. Ausgeblendete Felder und nicht unterstützte Modellteile können fehlen. Kennzeichnungen, Berechtigungen und Zugriffsregeln werden nicht übertragen.
- Prüfe Daten, Layout, Filter und Kennzahlen nach dem Umstieg. Speichere das Ergebnis als eigene Datei. InsightCraft unterstützt Teilmengen von DAX und M. Die Funktionen des Power BI Service sind nur teilweise abgedeckt.

### Einzelne Seiten als HTML speichern

Unter **Datei → Als HTML speichern** eine oder alle Seiten auswählen. Die HTML-Datei enthält vorab berechnete Ergebnisse, SVG-Diagramme und sortierbare Listen. Sie öffnet sich ohne Server im Browser. Die Daten werden beim Öffnen nicht nachgeladen. Zwei Auswahlfelder erzeugen bis zu 512 Kombinationen einschließlich „Alle“.

Für eine eingeschränkte Ausgabe vor dem Berechnen **Daten für eine Zielgruppe einschränken** und einen exakten Wert wählen. Die Einschränkung folgt den gerichteten Beziehungen. Ein Browserfilter ersetzt diese Einschränkung nicht. Die HTML-Datei ist unverschlüsselt. Alle enthaltenen Ergebnisse, Titel und Texte sind auslesbar.

### Grenzen

Die [Importgrenzen](DATEN17.md) hängen vom Dateiformat ab. Textdateien dürfen bis zu 1 GiB umfassen, JSON bis 256 MiB. Pro importierter Tabelle gelten höchstens zehn Millionen Zeilen, 512 Spalten und 40 Millionen Datenzellen. Berichte dürfen bis zu 2 GiB groß sein. Der Arbeitsspeicherbedarf kann deutlich höher liegen. Auf der Karte werden bis zu 12.000 Koordinatenpunkte angezeigt. Diagramme können Kategorien zusammenfassen oder die sichtbare Auswahl begrenzen.

## Speichern und Weitergeben

**Ein ungeschützter Bericht enthält alle übernommenen Datenzeilen im Klartext, auch ausgefilterte Zeilen.** Der Standardordner ist `%LOCALAPPDATA%\InsightCraft\Berichte`. Mit **Bericht schützen** speicherst du eine kennwortgeschützte Fassung. Verwahre das Kennwort separat. Die automatische Wiederherstellung legt standardmäßig alle 60 Sekunden einen geänderten Arbeitsstand für das eigene Windows-Konto ab. Lege zusätzlich eigene Sicherungen an.

Unter **Kopie oder Vorlage** kannst du eine leere Vorlage oder eine vereinfachte Ergebniskopie der aktuellen Seite erstellen. Überprüfe vor der Weitergabe insbesondere Einzelpunkte, Koordinaten, Beschriftungen, feste Werte in Abfrageschritten und Gruppen außerhalb des sichtbaren Ausschnitts. Mehr dazu in den [Datenschutzhinweisen](DATENSCHUTZ.md).

## Entwickeln und testen

Erforderlich sind Rust für `x86_64-pc-windows-msvc`, Visual Studio C++ Build Tools und das Windows SDK. Im Projektordner ausführen.

```powershell
cargo build --locked
cargo test --locked
cargo run --locked
```

Die [Build-Anleitung](setup/README.md) beschreibt Release, Vorschauen, Setup und Quellarchiv. Für das Setup sind zusätzlich Python ab 3.11 und Inno Setup 7 einschließlich deutscher Sprachdatei nötig.

Mit `cargo test --locked import_workflow_tests` prüfst du lokale Import- und Exportabläufe. Die Tests erzeugen temporäre Beispieldateien, lesen unter anderem UTF-16-Tabellen und Windows-1252-Text, ändern die Quelldatei und kontrollieren die Werte nach dem erneuten Laden. Weitere Fälle decken doppelte JSON-Schlüssel, lange Kennungen, Excel-Zeiten und die Ablehnung von Netzwerkpfaden ab.

## Lizenz

InsightCraft steht unter der [MIT-Lizenz](LICENSE). Die [Hinweise zu Drittanbietern](THIRD_PARTY.txt) dokumentieren Bibliotheken und Werkzeuge. Die Offline-Karte verwendet gemeinfreie Landumrisse von [Natural Earth](https://www.naturalearthdata.com/downloads/110m-physical-vectors/110m-land/).
