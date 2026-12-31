# InsightCraft

**Lokale Datenanalyse und interaktive Berichte für Windows** · Version 1.7.1 · [MIT-Lizenz](LICENSE)

Deutsch · [English](README.en.md) · [Screenshots](docs/SCREENSHOTS.md) · [Handbuch](HANDBUCH.md) · [Release 1.7.1](docs/RELEASE.md)

Wie viel Gewinn bleibt nach sechs Monaten, und welche Region trägt am meisten zum Umsatz bei? Mit InsightCraft kannst du Tabellen verbinden, Kennzahlen berechnen und die Antwort im Bericht erkunden. Lokale Dateien lassen sich offline und ohne Konto auswerten.

[![Vertriebsbericht mit drei Kennzahlen, Monatsvergleich und Umsatzanteilen der vier Regionen](docs/dashboard.png)](docs/dashboard.png)

**Selbst ausprobieren** · Öffne [sales-de.icraft](docs/examples/sales-de.icraft) über **Datei → Bericht öffnen**. Klicke im Ringdiagramm auf **Nord** und beobachte die Kennzahlen. Ein zweiter Klick hebt die Auswahl auf. Für alle Regionen zusammen ergeben 118.600 € Umsatz abzüglich 81.289 € Kosten einen Gewinn von **37.311 €**.

## Start unter Windows

Wähle unter **Releases → v1.7.1** eine der beiden Windows-Ausgaben. Du brauchst ein x64-System und einen OpenGL-fähigen Grafiktreiber.

| Variante | Datei und erster Schritt |
| --- | --- |
| Installation | `InsightCraft-1.7.1-Setup-x64.exe` starten. Für dein eigenes Konto brauchst du keine Administratorrechte. Bei einem Upgrade den bisherigen Installationsbereich beibehalten. |
| Ohne Installation | `InsightCraft-1.7.1-Windows-x64.zip` vollständig entpacken und `InsightCraft.exe` starten. Für ein Profil im Programmordner siehe [portabler Betrieb](setup/portable.md). |

Das Setup ist unsigniert. Windows kann einen unbekannten Herausgeber anzeigen. Die [Tests](TESTBERICHT.md) umfassen Windows 11 mit Standardkonto. Ein eigener Test unter Windows 10 steht noch aus.

## Vom Datensatz zum Bericht

| [Daten aufbereiten](docs/query.png) | [Tabellen verbinden](docs/model.png) |
| --- | --- |
| [![Vier Abfrageschritte bereinigen die Zeilen und berechnen das Ergebnis](docs/query.png)](docs/query.png) | [![Die Gebiete filtern den Vertrieb über die gemeinsame ID](docs/model.png)](docs/model.png) |
| **[Ziele prüfen](docs/analysis.png)** | **[Im Viewer präsentieren](docs/viewer.png)** |
| [![Tacho für das Halbjahresziel und Wasserfall für die Abweichung vom Gewinnplan](docs/analysis.png)](docs/analysis.png) | [![Umsatz und Ergebnis in der Leseansicht ohne Bearbeitungsleisten](docs/viewer.png)](docs/viewer.png) |

[Alle zehn Ansichten mit Beispieldateien](docs/SCREENSHOTS.md) · [Dunkles Design](docs/dashboard-dark.png) · [Dateimenü](docs/file-menu.png) · [Druckstudio](docs/print.png)

## Weiterarbeiten

- **[Erster Bericht](HANDBUCH.md)** · CSV importieren, eine berechnete Spalte anlegen und die Quelle aktualisieren. Mit **Strg+K** suchst du Befehle, mit **F1** öffnest du die lokale Hilfe.
- **[Datenimport](DATEN17.md) und [Modellierung](MODELL17.md)** · Monatsdateien kombinieren, Beziehungen einrichten und Kennzahlen definieren.
- **[Berichtsdesign](DESIGN17.md) und [Praxisberichte](PRAXIS17.md)** · Filter, Diagramme und Szenarien mit Beispieldaten ausprobieren.
- **[Lokale Werkzeuge](LOKAL17.md)** · Berichte sichern, Aktualisierungen planen und Seiten als PDF, SVG, PNG oder PowerPoint ausgeben.

**Beim Teilen beachten** · Ein ungeschützter Bericht enthält auch ausgefilterte Daten. Der Viewer bietet eine Leseansicht und ersetzt keine Zugriffskontrolle. Mehr zum [Datenschutz](DATENSCHUTZ.md).

**Power-BI-Austausch** · InsightCraft verwendet das eigene Format `.icraft`. Der Austausch mit PBIX, PBIP und PBIT sowie die Unterstützung für DAX und M decken Teilbereiche ab. Für bestimmte PBIX-Vorgänge ist ein [optionaler lokaler Adapter](bridge/README.md) nötig.

## Entwicklung

[Windows-Build und Tests](setup/README.md) · [Änderungsprotokoll](CHANGELOG.md) · [Testbericht](TESTBERICHT.md) · [Drittanbieter](THIRD_PARTY.txt)
