# Datenaufbereitung und Modellierung in 1.7.1

## Kalender und Geschäftsjahr

1. Lade eine Tabelle mit vollständig ausgefüllter Datumsspalte. Ein Kalendertag braucht einen einheitlichen Schlüssel. Entferne bei Zeitstempeln zuerst die Uhrzeit.
2. Öffne in der Modellansicht **Kalender und berechnete Tabellen**. Wähle die Ausgangstabelle und die Datumsspalte.
3. Stelle den ersten Monat des Geschäftsjahres ein und klicke auf **Kalender verknüpfen**.
4. Verwende das Feld **Datum** des Kalenders als gruppierte Achse oder **Geschäftsjahr** als Datenschnitt.

Der Kalender umfasst sämtliche Tage vom ersten bis zum letzten betroffenen Kalenderjahr, höchstens 200 Jahre. Die Schlüssel entsprechen dem ursprünglichen Zelltext. Das Feld **Datum** folgt dem Format JJJJ-MM-TT. ISO-Wochen enthalten ihr ISO-Wochenjahr. Montag ist Wochentag 1. Bei Geschäftsjahresbeginn im April zählt der 1. April 2024 zum ersten Quartal 2025.

## Berechnete Tabellen

Für eine Tabelle namens `Orders` mit den Feldern `Day` und `Qty` ergibt folgender Ausdruck eine Zeile pro Tag.

```dax
SUMMARIZE(Orders, [Day], "Total", SUM([Qty]))
```

Die Modellansicht bietet unter **Kalender und berechnete Tabellen** ein Eingabefeld für DAX-Tabellen. Gib einen Namen ein und wähle **DAX-Tabelle erstellen**. Auch `CALENDAR`, `GENERATESERIES`, `SELECTCOLUMNS` und `FILTER` lassen sich im unterstützten lokalen Umfang verwenden. Pro Ergebnis gelten höchstens 250.000 Zeilen, eine Million Zellen und 128 MiB Zelltext. Die Auswertungsgrenzen für Zwischentabellen gelten zusätzlich.

Kalender und berechnete Tabellen hängen jeweils von einer Ausgangstabelle ab. Bei deren Aktualisierung berechnet InsightCraft die Ergebnisse erneut. Ein Fehler, etwa ein ungültiges Datum, bricht die gemeinsame Aktualisierung ab. **Abfrageschritte** zeigt die gespeicherte Berechnungsregel. **Abfrage lösen** macht das Ergebnis zu einer unabhängig bearbeitbaren Tabelle. Für Bezüge auf mehrere Tabellen und Modellkennzahlen wähle bei der Erstellung **Als feste Kopie ohne Aktualisierung**. Seitenfilter beschränken die Erstellung einer Modell-Tabelle nicht.

## Beziehungen und Kennzahlen

- **Passende Spalten vorschlagen** sucht für das gewählte Tabellenpaar nach ähnlichen Schlüsselnamen. Ein Vorschlag setzt eindeutige, gefüllte Werte auf der Quellseite und passende Werte auf der Zielseite voraus. Prüfe ihn vor der Übernahme.
- **Beide Filterrichtungen** lässt Seitenfilter in beide Richtungen wirken. Die Zuordnung von Kategorien und die Suche nach eindeutigen Elternzeilen folgen weiter der Richtung von Quelle zu Ziel. Mehrdeutige aktive Filterwege weist der Editor ab.
- **Inaktiv** speichert eine alternative Beziehung. Die Modellansicht zeichnet sie gestrichelt. Zur Bearbeitung eine Beziehung in der Liste auswählen, die Optionen einstellen und **Beziehung aktualisieren** wählen.
- **n:m** erlaubt für eine direkte gruppierte Diagrammachse mehrere Kategorien je Schlüssel. Eine Wertzeile zählt pro zugeordneter Kategorie einmal. Die Gesamtsumme zählt die Wertzeile ebenfalls nur einmal und kann daher von der Summe der Gruppen abweichen. Es gelten maximal acht Millionen Zuordnungen. Mehrstufige n:m-Achsen und mehrdeutige `RELATED`-Nachschlagevorgänge sind ausgeschlossen.
- Im Editor **Modellkennzahlen** gruppiert **Ordner** die Einträge in der Auswahl. **Verwendungen** zeigt die direkten Referenzen aus weiteren Kennzahlen und Visualisierungen. Die Zeitvorlagen enthalten den gleitenden Mittelwert der Werte im Siebentagefenster.

Verknüpfe beispielsweise `Days[Day]` aktiv mit `Orders[Start]` und inaktiv mit `Orders[End]`. Diese Kennzahl gruppiert die Menge nach dem Enddatum.

```dax
CALCULATE(SUM(Orders[Qty]), USERELATIONSHIP(Orders[End], Days[Day]))
```

Für den vorübergehenden Wechsel der Filterrichtung unterstützt die lokale DAX-Teilmenge `CROSSFILTER` mit `None`, `OneWay` oder `Both`. Die Modifikatoren sind für Filterargumente in `CALCULATE` und `CALCULATETABLE` vorgesehen. Verwende bei einem Wechsel der Datumsachse eine eigene Kennzahl auf der Werttabelle mit äußerem `CALCULATE`. Verschachtelte Wechsel in weiteren Filter- oder Zeilenkontexten sind eingeschränkt. Eigenständige Parametertabellen ohne aktive Verbindung unterstützen `SELECTEDVALUE` und `HASONEVALUE`. Für eine Skalierung per Datenschnitt eignet sich etwa `SUM([Qty]) * SELECTEDVALUE(Factors[P], 1)`.

Der externe Modellexport setzt aktive einseitige 1:n-Verbindungen mit eindeutigen Schlüsseln voraus. Auch eine eingeschränkte HTML-Ausgabe verlangt einseitige, eindeutige Beziehungen. Sichere das lokale Original als eigene .icraft-Datei. Ältere Versionen können neue Optionen ignorieren oder neue Berechnungen ablehnen.

## M-Editor und Datenquellen

**Abfrageabhängigkeiten** zeigt die Eingaben und Ergebnisse in Aktualisierungsreihenfolge. Beim Aktualisieren werden umsortierte Spalten über eindeutige Namen zugeordnet. Eine unerwartete Änderung der Spaltenzahl bei gewöhnlichen Quelldateien führt zu einem Hinweis auf fehlende und hinzugekommene Felder.

**Abfrageschritte → M-Editor → Parameter und Quelltext im Bericht** bietet zusätzliche Optionen.

- **Parameter aus let lesen** erkennt führende Konstanten. Ändere die Werte in M-Schreibweise und übernimm sie in den Entwurf. Die Änderung wirkt nach Vorschau und Laden.
- **Entwurf merken** bewahrt auch einen unfertigen Text im Bericht auf. **Beim Laden vollständiges Skript mit Kommentaren behalten** speichert ein vollständiges Skript explizit mit. Speichere anschließend den Bericht. Bei angehängten Teilskripten steht die Entwurfsfunktion zur Verfügung.
- Beim Aktualisieren laufen die gespeicherten Abfrageschritte. Originaltext und Entwurf lösen keine eigenständige Ausführung aus. Falls der Originaltext von den aktuellen Schritten abweicht, zeigt der Editor zuerst die aktuellen Schritte an.
- Entwürfe, Kommentare und Konstanten können vertrauliche Angaben enthalten. Sie werden bei aktivierter Aufbewahrung auch in die Berichtsvorlage übernommen. Entferne gespeicherte Skripte und prüfe die Schritte vor dem Weitergeben. Pro Skript gelten 256 KiB.
- Die Ergebnisvorschau enthält alle Zeilen in Seiten zu je 20 Einträgen. Das Feld **Ab Zeile** springt zu einer bestimmten Position. Lange Zellen werden gekürzt dargestellt.

**Ähnliche Texte zuordnen** ist beim Verknüpfen mit einer weiteren Tabelle für **Alle links** und **Nur Treffer** mit direkter Felderweiterung verfügbar. Der lokale Abgleich verwendet den auf die längere Zeichenfolge normierten Levenshtein-Abstand, ignoriert Leerraum und Großschreibung und übernimmt nur den eindeutig besten Treffer oberhalb oder genau auf der gewählten Schwelle. Gleichstände und leere Schlüssel bleiben ohne Treffer. Prüfe die Vorschau. Die Ergebnisse können von Power Query abweichen. Pro Schlüssel gelten höchstens 128 normalisierte Zeichen, pro Vergleichslauf höchstens 250.000 linke und 100.000 rechte Zeilen sowie ein Rechenlimit von 40 Millionen Vergleichsschritten. Filtere große Tabellen vor dem Abgleich.

## Hinweise zur Auswertung ab 1.7.1

DISTINCTCOUNT zählt einen vorhandenen Leerwert einmal. Die Folge A, leer, leer, A, B liefert damit 3. Große vorzeichenbehaftete ganzzahlige Schlüssel in einfacher Dezimalschreibweise bleiben beim Filtern im Modell sowie beim Sortieren und bei der Rangfolge in Abfragen unterscheidbar. Rechenausdrücke verwenden weiterhin Gleitkommazahlen. Verwende für Kennungen mit führenden Nullen Text und vermeide arithmetische Umwandlungen der Schlüssel.
