# InsightCraft 1.7.1 im lokalen Einsatz

## Start und Installation

Das Windows-x64-Setup kann pro Benutzer oder für alle Benutzer installieren. Für die gemeinsame Installation ist eine Erhöhung der Rechte erforderlich. Behalte beim Aktualisieren den bisherigen Umfang bei. Starte die Anwendung über das Startmenü. Die separate Verknüpfung **InsightCraft Viewer** startet dieselbe EXE in der Leseansicht. Ein Power-BI-Konto ist nicht erforderlich.

Die ZIP-Ausgabe lässt sich in einen lokalen Ordner entpacken. Starte für eine getrennte portable Ablage die EXE mit dem ersten Argument `--portable`. Der Ordner neben dem Programm muss beschreibbar sein. Die geschützte Wiederherstellung und Verbindungsdaten sind auch dann an das Windows-Konto gebunden. Speichere eigene Berichte als Dateien und sichere sie separat.

## Der erste Bericht

1. **F1 → Beispiel und Offline-Handbuch** öffnet die Einführung. Das Übungsbeispiel hat zwei Tabellen mit fiktiven Verkaufsdaten.
2. Öffne das Beispiel und klicke in der Monatsgrafik auf eine Säule. Die drei Kennzahlen zeigen die Auswahl. Noch einmal auf denselben Monat klicken hebt den Filter auf.
3. Über **Datei → Im Viewer ansehen** kannst du den Bericht präsentieren. Wechsle mit den Pfeiltasten die Seiten. **F11** schaltet die Vollbildansicht um. **Zurücksetzen** verwirft die vorübergehende Auswahl. Beim Verlassen des Viewers werden die ursprünglichen Seiteneinstellungen wiederhergestellt.
4. Über **Strg+L** erreichst du Layout, Gruppierung, Gestaltung und Szenarien. Die [Designer-Anleitung](DESIGN17.md) beschreibt die Bedienung.
5. Lege für eigene Projekte zuerst die [Datenquellen](DATEN17.md) an und prüfe das [Modell](MODELL17.md). Das [Praxispaket](PRAXIS17.md) bietet acht weitere Berichte.

Der Viewer verhindert versehentliche Bearbeitung. Er ist keine Zugriffsbeschränkung für mitgelieferte Daten. Wer die Datei erhält, kann sie mit dem vollständigen Editor öffnen. Bei geschützten Berichten wird das Kennwort auch im Viewer abgefragt.

## Ausgabe und Druck

**Datei → Druckstudio** bereitet die Seite unabhängig von der Fensterauflösung auf. Die Vorschau zeigt die aktuelle Seite. Bei PDF und SVG bestehen die Grafiken und Buchstaben aus Pfaden. Die Schrift ist damit nicht direkt durchsuchbar. Sehr seltene Zeichen ohne passende Windows-Schrift können fehlen. Das Vektor-PDF erhält halbtransparente Flächen und Linien. Die normalen PDF- und Bildbefehle der Symbolleiste bleiben schnelle Rasterausgaben.

- PDF kann alle Seiten und einen Anhang mit Ergebniszeilen je sichtbarem Visual aufnehmen. Jeder Tabellenabschnitt wiederholt die Spaltennamen. Pro Blatt werden bis zu 30 Zeilen und sechs Spalten abgebildet. Bei mehr Spalten folgen weitere Blätter. Lange Inhalte können optisch gekürzt werden. Verwende den Datenexport für vollständige Zelltexte.
- SVG und PNG geben die aktuelle Seite aus. PNG unterstützt 640 bis 7.680 Pixel Breite bei höchstens 40 Megapixeln.
- PowerPoint erhält pro Seite eine statische PNG-Grafik in einer Folie im Format 16 zu 9. Die Folien enthalten keine Datenverbindung.
- Kopf- und Fußzeile unterstützen die Platzhalter `{name}` und `{page}`. Aufwendige Dokumente sind auf 1.024 Ausgabeseiten und 128 MiB komprimierte Seiteninhalte begrenzt. Das Präsentationsarchiv hat zusätzlich das Größenlimit des ZIP-Schreibers.
- Die Exportdateien sind unverschlüsselt. Wähle im Druckstudio einen neuen Namen.

## Wiederkehrende lokale Arbeiten

Öffne **Datei → Lokale Aufträge und Diagnose**. Für eine automatische Aktualisierung beim Öffnen muss die geöffnete Datei mit den gewünschten lokalen Quellen verbunden und gespeichert sein. Wähle das Intervall und aktiviere **Aktualisierung merken und einschalten**. InsightCraft merkt sich die Zuordnung für den genauen Pfad und Dateistand im privaten Profil. Eine extern geänderte Datei löst keine Wiederverbindung aus. Diese Funktion erlaubt nur lokale Dateien, Ordner und SQLite. Bei der Aktualisierung werden die Daten im offenen Bericht geändert. Speichern bleibt ein eigener Schritt.

Die Laufzeitmessung berechnet die Kennzahlen der sichtbaren Visuals je Seite. Sie misst Auswertungszeiten und Filteraufbau auf dem aktuellen Rechner. Der Rechenaufwand kann sich mit aktiven Filtern und durch zwischengespeicherte Spalten verändern.

Die Anwendung schreibt den absoluten Pfad zum gespeicherten Bericht in neue Vorlagen. Dadurch kannst du die Vorlage separat verschieben. Vor der Weitergabe solltest du diesen Pfad prüfen und bei Bedarf durch einen relativen Pfad ersetzen. Relative Pfade beziehen sich auf das Verzeichnis der JSON-Datei. Bei sichtbaren Visuals schlägt die Vorlage PDF und HTML vor, bei vorhandenen Tabellen zusätzlich oder ausschließlich XLSX.

Eine Auftragsvorlage ist eine JSON-Datei. Sie kann mehrere Aufträge für eigene ungeschützte Berichte enthalten. Beispiel für zwei Berichte im selben Ordner wie die Auftragsdatei.

~~~json
{
  "output": "Ausgabe",
  "reports": [
    {"report": "Vertrieb.icraft", "sources": "Quellen.json", "formats": ["pdf","xlsx","html"], "table": 1},
    {"report": "Projekt.icraft", "formats": ["pptx","png","svg"]}
  ]
}
~~~

Das optionale Feld **sources** verweist auf eine Quelldatei wie in [Datenquellen](DATEN17.md) beschrieben. ODBC ist bei diesen Aufträgen ausgeschlossen. Der getrennte Befehl für explizite Quellen **--refresh-report** unterstützt weiterhin ODBC. Ohne Quellen nutzt die Anwendung den gespeicherten Stand. Excel exportiert die vollständige Tabelle mit der angegebenen Nummer ab eins, auch ausgefilterte Zeilen. **icraft** als Format gibt den gesamten aktualisierten Bericht aus. PDF und PPTX verwenden alle Seiten, PNG und SVG die erste Seite.

~~~powershell
.\InsightCraft.exe --portable
.\InsightCraft.exe --viewer .\Vertrieb.icraft
.\InsightCraft.exe --print .\Vertrieb.icraft .\Auswertung.pdf
.\InsightCraft.exe --job .\Auftrag.json
.\InsightCraft.exe --migration-check .\Modell.pbix .\Struktur.txt
.\InsightCraft.exe --repair-copy .\Defekt.icraft .\Gerettet.icraft
~~~

Jeder Auftragslauf beginnt in einem neuen Unterverzeichnis. **InsightCraft.log** nennt pro Bericht Nummer, Ergebnis und Dauer. Bei Fehlern bleibt der Rückgabewert 2. Bereits geschriebene Formate bleiben erhalten. Die nächsten Berichte laufen weiter. Ein zusätzliches **--notify** nach dem JSON-Pfad zeigt bei einem Fehler einen lokalen Dialog an.

Das Protokoll nennt bei Fehlern nur die Kategorie. INPUT bezeichnet einen fehlenden oder nicht lesbaren Bericht, REPORT einen Fehler beim Laden oder Speichern des Berichts und REFRESH die Aktualisierung. FORMAT steht für ungültige oder doppelte Formate und TABLE für eine ungültige Tabellennummer. PRINT, HTML und XLSX betreffen die jeweilige Ausgabe, WRITE das Schreiben der Datei. Prüfe den betreffenden Bericht über die Auftragsnummer. Pfade und Zellinhalte erscheinen nicht im Protokoll.

Für einen Tagesplan enthält die Veröffentlichung **Schedule-InsightCraft.ps1**. Standardmäßig wird keine Aufgabe registriert. Die folgende Vorschau prüft die Pfade ohne Registrierung. Nur wenn die tägliche Ausführung gewünscht ist, das letzte Argument weglassen. Die Aufgabe läuft mit den Rechten des angemeldeten Benutzers. Ein bereits vorhandener gleichnamiger Auftrag wird nicht überschrieben. Entferne selbst registrierte Aufträge bei Bedarf in der Windows-Aufgabenplanung.

~~~powershell
.\Schedule-InsightCraft.ps1 -Name Monatsreport -Plan .\Auftrag.json -Program .\InsightCraft.exe -At 08:15 -WhatIf
~~~

## Vorversionen und Reparatur

Bei eingeschalteter Versionssicherung behält InsightCraft vor dem Überschreiben des aktuell geöffneten Berichts die letzten fünf Vorgänger im geschützten lokalen Profil. Wiederholtes Speichern eines unveränderten Dateiinhalts belegt keinen weiteren Platz. Auch nach einem Schreibfehler bleiben die bisherigen Sicherungen erhalten. **Datei → Vorversionen und Reparatur** stellt eine Kopie unter neuem Namen her. Darüber lassen sich auch Sicherungen eines beschädigten Berichts am bisherigen Speicherort suchen. Bei einem beschädigten Modell mit noch lesbaren Tabellen kann die Reparatur eine eigene Datei aus den intakten Tabellen erstellen. Prüfe die geretteten Werte. Verlorene Datenbytes und Kennwörter lassen sich damit nicht rekonstruieren.

## Austausch und zusätzliche Formate

**Datei → Migrationsprüfung und Datenadapter** zeigt vor dem Strukturimport einen Bericht über erkannte Seiten, Felder, Visuals und Auslassungen. Eine PBIX mit binärem Modell kann leer erscheinende Tabellen in der Strukturansicht haben. Für tatsächliche Daten verwende den separaten PBIX-Import. Prüfe alle Berechnungen und Filter nach der Übernahme. Eigene DAX- und M-Funktionen decken Teilmengen ab.

XLS, XLSB, DuckDB, Parquet, PDF-Tabellen sowie MDB und ACCDB sind als optionale Datenimporte verfügbar. Verwende eigene vertrauenswürdige Dateien. Bei Access braucht es zusätzlich den lokalen Microsoft-Access-Treiber. PDF setzt erkennbare Tabellenlinien und Text voraus. Eingescannte Seiten erfordern eine vorgeschaltete Texterkennung. Diese Zusatzimporte liefern Momentaufnahmen. Die erste Zeile eines Arbeitsblatts bzw. einer erkannten PDF-Tabelle wird als Überschrift verwendet. Pro Import gelten maximal acht Millionen Zellen und 256 MiB übertragener JSON-Text.

Die Adapter befinden sich im Installationsordner unter **Tools\PBIX** und im Quellcode unter **bridge**. Für die Einrichtung ist eine lokale Python-Umgebung nötig. Die App installiert keine Pakete selbst. Mit lokalen Wheel-Dateien in **Wheels** können die benötigten Bibliotheken offline eingerichtet werden.

~~~powershell
python -m venv .\IC-Adapter
.\IC-Adapter\Scripts\python.exe -m pip install --no-index --find-links .\Wheels -r .\Tools\PBIX\requirements-local.txt
.\InsightCraft.exe --import-local .\Daten.parquet .\Auswertung.icraft (Resolve-Path .\IC-Adapter\Scripts\python.exe).Path
.\InsightCraft.exe --import-local .\Daten.csv .\Auswertung-CSV.icraft
~~~

Das getrennte PBIX-Paket ist in **Tools\PBIX\README.md** bzw. im Quellcode unter **bridge/README.md** dokumentiert. Bei einem fremden Bericht niemals ungeprüft eine mitgelieferte Programmdatei als Interpreter wählen.
