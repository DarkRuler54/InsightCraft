# InsightCraft 1.7.1

Mit InsightCraft kannst du unter Windows Berichte aus lokalen Dateien erstellen, filtern und als PDF, Bild oder Präsentation ausgeben. Die Arbeit mit lokalen Daten funktioniert offline und ohne Konto. Die Oberfläche gibt es auf Deutsch und Englisch.

![Vertriebsbericht mit Umsatz, Kosten und Gewinn](dashboard.png)

## Was sich in 1.7.1 ändert

- Seitenfilter bleiben beim Achsenwechsel erhalten. Duplizierte Karten übernehmen die Ausnahmen für Klickfilter.
- Beim Filtern und Sortieren bleiben benachbarte große ganzzahlige Schlüssel unterscheidbar.
- `DISTINCTCOUNT` zählt einen vorhandenen Leerwert einmal. Prüfe Kennzahlen, die leere Felder enthalten.
- Der CSV-Import verarbeitet mehrzeilige Felder mit Leerraum vor den Anführungszeichen. Fehlerhafte Excel-Blattverweise und fehlende ODS-Formelergebnisse werden gemeldet.
- Ein Exportfehler schaltet die automatische Aktualisierung nicht mehr ab.

![Zielvergleich mit Wasserfall und gestapelten Säulen](analysis.png)

## Welche Datei brauche ich?

- **Windows x64** · `InsightCraft-1.7.1-Setup-x64.exe` für die Installation oder `InsightCraft-1.7.1-Windows-x64.zip` zum Entpacken und Starten.
- **Zum Ausprobieren** · `InsightCraft-1.7.1-Screenshots.zip` enthält 20 Aufnahmen und sechs bearbeitbare Beispielberichte. Öffne `examples/sales-de.icraft` mit **Strg+O**. Acht weitere Beispiele stehen in `InsightCraft-1.7.1-Praxis.zip`.
- **Quellcode** · `InsightCraft-1.7.1-Source.zip` enthält das Projekt, die Handbücher und die Build-Anleitung. In `SHA256SUMS.txt` stehen die Prüfsummen.

Das Setup ist unsigniert. Die Prüfung unter Windows 11 umfasste auch Installation, Upgrade von 1.7.0 und Deinstallation ohne Administratorrechte. Windows 10 wurde nicht separat getestet. Die Unterstützung für Power-BI-Dateien, DAX und M ist begrenzt.

[Alle Screenshots ansehen](SCREENSHOTS.md)
