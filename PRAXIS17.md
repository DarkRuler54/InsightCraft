# Acht lokale Praxisberichte für InsightCraft 1.7.1

Entpacken Sie das Praxisarchiv und öffnen Sie etwa **01-Haushalt.icraft** über **Datei → Bericht öffnen**. Im Juli übersteigen die Ausgaben das Einkommen um 245 €. Wählen Sie das Lesezeichen **H2**, um nur die zweite Jahreshälfte zu sehen. Mit **Alle** kehren Sie zur Jahresansicht zurück.

Jedes Beispiel enthält drei Dateien. Die **.icraft** enthält das bearbeitbare Modell samt Daten und Lesezeichen. Die **.html** öffnet die vorberechneten Filteransichten lokal im Browser. Die **.csv** enthält die synthetischen Ausgangswerte in UTF-8 mit Semikolon als Trennzeichen. Änderungen an dieser Datei werden nicht automatisch in den Bericht übernommen.

## Fragen zum Ausprobieren

Die Vergleichswerte gelten jeweils für den gesamten Bericht ohne Filter.

| Bericht | Auswahl | Was zeigt die Auswertung? |
| --- | --- | --- |
| 01 Haushalt | Halbjahr | Bei 38.950 € Einkommen und 26.693 € Ausgaben bleiben im Jahr 12.257 € übrig. |
| 02 Lager | Lager | Der Bestand von 591 Stück ist 14.712 € wert. Bis zum Mindestbestand fehlen 95 Stück. Ein Überschuss bei einem Artikel gleicht den Fehlbestand eines anderen nicht aus. |
| 03 Vertrieb | Region | 145.740 € Umsatz ergeben 36.528 € Rohertrag und 25,06 % Marge. Die Linie zeigt die mitgelieferten Vorjahreswerte. |
| 04 Personal | Team | Das Team leistet insgesamt 15.608 Arbeitsstunden. Die Krankheitsstunden machen 3,29 % der Sollzeit aus. |
| 05 Finanzen | Quartal | Von April 2025 bis März 2026 bleiben 890 € des Kostenplans übrig. Q1 beginnt im April. |
| 06 Projekt | Team | Bei 39.640 € Istkosten beträgt der nach Phasenbudget gewichtete Fortschritt 74,8 %. Im Zeitplan stehen die Zahlen für Septembertage. |
| 07 Produktion | Linie | Von 65.352 Stück sind 1.042 Ausschuss. Die Quote beträgt 1,59 %. |
| 08 Management | Region | Wechseln Sie zwischen Ergebnis, Auslastung und Qualität. Bei 2.996 von 3.840 Stunden beträgt die Auslastung 78,02 %. Von 12.000 produzierten Stück sind 11.740 gut. |

## Im Quellprojekt nachprüfen

Mit Python ab 3.11 und der gebauten Windows-Anwendung lässt sich das Archiv neu erzeugen.

```powershell
python -X utf8 setup/scenarios.py --exe target/release/InsightCraft.exe --renders target/scenario-renders
```

Der Lauf erzeugt `target/InsightCraft-1.7.1-Praxis.zip`. Die optionale Angabe `--renders` erzeugt zusätzlich acht PNG-Vorschauen außerhalb des Archivs. Der Test ruft die Anwendung mit isolierten Profildaten auf, prüft die acht Berichte über `--check-report` und liest die Ergebnisse des HTML-Exports für jede Auswahl sowie die Gesamtansicht aus.

Die zehn Berichtsseiten ergeben in 36 Filterzuständen insgesamt 46 Seitenansichten. Python berechnet 724 Vergleichswerte aus den Ausgangszeilen unabhängig von der DAX-Auswertung. Geprüft werden Karten, Kategorien, Datenreihen und Vergleichslinien. Für Prozentwerte rechnet die Referenz mit Dezimalzahlen und rundet halbe Schritte vom Nullpunkt weg. InsightCraft arbeitet mit Gleitkommazahlen. Bei Rundungsgrenzen kann die Reihenfolge der Rechenschritte die letzte Stelle beeinflussen. Die DAX-Rundung gleicht bei einem halben Schritt wie die Spaltenformel einen einzelnen Gleitkommafehler aus. Die Auslastung verwendet `ROUND(DIVIDE(100 * SUM([Stunden]), SUM([Kapazität])), 2)`.

Der Test prüft auch den Inhalt des fertigen ZIP-Archivs. Die Bedienung mit Maus und Tastatur und die visuelle Gestaltung müssen gesondert beurteilt werden.
