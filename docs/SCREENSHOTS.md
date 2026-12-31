# InsightCraft 1.7.1 in zehn Ansichten

Deutsch · [English](SCREENSHOTS.en.md)

Die Aufnahmen zeigen InsightCraft für Windows mit erfundenen Verkaufszahlen. Klicke auf ein Bild für die volle Auflösung von 1440 × 900 Pixeln. Zum Nachvollziehen lade die jeweilige `.icraft`-Datei herunter und öffne sie mit **Strg+O**.

[Vertriebsbericht](examples/sales-de.icraft) · [Datenaufbereitung](examples/query-de.icraft) · [Zielvergleich](examples/analysis-de.icraft)

## 1 · Verkaufszahlen erkunden

Im [Vertriebsbericht](examples/sales-de.icraft) stehen die sechs Monate links und die vier Regionen rechts. Nord trägt mit 31,3 % den größten Anteil zum Umsatz bei. Wähle das blaue Segment aus, um die Region einzeln zu betrachten.

[![Übersicht mit Umsatz, Kosten, Ergebnis, Monatsvergleich und vier Umsatzanteilen](dashboard.png)](dashboard.png)

## 2 · Einzelne Buchungen prüfen

Die Tabelle **Vertrieb** enthält vier Einträge pro Monat. Die erste Zeile zeigt für Januar 4.620 € Umsatz und 3.303 € Kosten. Rechts siehst du die Werkzeuge für die ausgewählte Spalte.

[![Datenansicht mit 24 Verkaufszeilen und markierter Monatsspalte](data.png)](data.png)

## 3 · Eine Abfrage nachvollziehen

Im [Abfragebeispiel](examples/query-de.icraft) stehen die vier Schritte links. Die Abfrage entfernt Leerzeichen und Duplikate, berechnet `[Umsatz] - [Kosten]` und sortiert nach dem Ergebnis. Ganz oben steht der Juni mit 2.754 € für die ID 1.

[![Vier angewandte Abfrageschritte und Vorschau des absteigend sortierten Ergebnisses](query.png)](query.png)

## 4 · Regionen mit Verkaufszahlen verbinden

Öffne im Vertriebsbericht die Modellansicht. Unten zeigt der Pfeil, wie ein Filter auf **Gebiete** über die gemeinsame Spalte **ID** auf **Vertrieb** wirkt.

[![Modellansicht mit Beziehung von Gebiete zu Vertrieb über die ID](model.png)](model.png)

## 5 · Ziele und Abweichungen vergleichen

Im [Zielvergleich](examples/analysis-de.icraft) fehlen zum Halbjahresziel von 120.000 € noch 1.400 € Umsatz. Beim Gewinn liegt das Halbjahr dagegen 1.311 € über Plan. Das Wasserfalldiagramm zeigt den Beitrag jedes Monats.

[![Tacho für den Umsatz, Trend bis Juni, Gewinn, Wasserfall und gestapelte Säulen](analysis.png)](analysis.png)

## 6 · Einen Bericht präsentieren

**Datei → Im Viewer ansehen** blendet die Bearbeitungsleisten aus. Wechsle oben die Seite oder nutze **F11** für den Vollbildmodus. **Zurücksetzen** hebt die temporäre Auswahl auf.

[![Viewer mit Seitenauswahl, Zurücksetzen, PDF und Vollbild](viewer.png)](viewer.png)

## 7 · Eine Ausgabe vorbereiten

Im **Druckstudio** kannst du alle Berichtsseiten in eine PDF-Datei schreiben. Prüfe zuerst die Vorschau. Optional lassen sich Ergebnistabellen anhängen oder Kopf- und Fußzeilen ergänzen.

[![Druckstudio mit ausgewählter PDF-Ausgabe und der Option Alle Berichtsseiten](print.png)](print.png)

## 8 · Aktualisierungen planen

Unter **Lokale Werkzeuge → Aufträge** legst du für einen gespeicherten Bericht das Aktualisierungsintervall fest. Im Bild sind fünf Minuten eingestellt. Erst der Knopf darunter aktiviert die Aktualisierung.

[![Aufträge mit Zeitintervall, Aktivierung und Speichern einer Auftragsvorlage](jobs.png)](jobs.png)

## 9 · Im dunklen Design arbeiten

Das Menüband **Daten & Ausgabe** bündelt Quellen, Aktualisierung und Exporte. Das dunkle Design ändert die Programmoberfläche. Die Berichtsseite behält ihren weißen Hintergrund.

[![Dunkle Oberfläche mit geöffnetem Menüband Daten und Ausgabe](dashboard-dark.png)](dashboard-dark.png)

## 10 · Dateien öffnen und weitergeben

Das Menü **Datei** klappt oben links auf. Die Arbeitsfläche bleibt sichtbar. Hier findest du auch **Bericht schützen**, **Kopie oder Vorlage** und die Exportbefehle.

[![Geöffnetes Dateimenü ohne graue Abdeckung über der Arbeitsfläche](file-menu.png)](file-menu.png)
