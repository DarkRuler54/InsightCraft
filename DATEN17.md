# Datenquellen in InsightCraft 1.7.1

## Einen Monatsordner einrichten

Lege für die Quelldaten einen eigenen Ordner an. Speichere Berichte, Exporte und Auftragsdateien außerhalb dieses Ordners.

1. Speichere in `Umsatz/01.csv` die Zeilen `Monat;Umsatz` und `Januar;10`. Lege in `Umsatz/02.csv` die Zeilen `Monat;Umsatz` und `Februar;20` an.
2. Ziehe den Ordner in das Fenster oder wähle **Daten abrufen → Ordner**. Die Vorschau zeigt eine gemeinsame Tabelle mit zwei Zeilen. Vergleiche bei Bedarf die Spaltentypen unter **Datenqualität**.
3. Wähle **Laden** und bilde auf einer Kennzahlenkarte die Summe von `Umsatz`. Sie beträgt 30.
4. Lege in `Umsatz/03.csv` die Zeilen `Monat;Umsatz` und `März;30` an. Wähle **Aktualisieren → Auswahl aktualisieren** für die verbundene Tabelle. Die Karte zeigt jetzt 60. Beim nächsten Aktualisieren ohne weitere Änderung bleibt sie bei 60.
5. Speichere den Bericht. Bei Bedarf lässt sich die Verbindung separat als eigenes Windows-Profil sichern. Für das automatische Laden beim nächsten Öffnen des gespeicherten Berichts wähle **Lokale Aktualisierung → Aktualisierung merken und einschalten**. Diese Option ist standardmäßig ausgeschaltet. Über **Quellen aktualisieren → Ordner zuweisen** kannst du eine Verbindung auch neu einrichten.

Beim Aktualisieren durchsucht InsightCraft die oberste Ebene des Ordners erneut. Neue Dateien kommen hinzu, entfernte Dateien fallen weg. Die Reihenfolge folgt den Dateinamen. Es werden alle passenden Dateien einbezogen, auch versehentlich abgelegte Dubletten. Versteckte Dateien, Unterordner, Verknüpfungen, Windows-Systemdateien sowie temporäre Office-Dateien mit dem Präfix `~$` werden übersprungen.

Die Spaltennamen müssen übereinstimmen, ihre Reihenfolge darf variieren. Dateien mit einer einzelnen Tabelle werden unabhängig vom Blattnamen kombiniert. Bei mehreren Tabellen müssen die Namen und die Anzahl der Blätter in allen Dateien übereinstimmen. Eine fehlerhafte Datei oder eine veränderte Spaltenstruktur stoppt die gesamte Aktualisierung. Nach einer Korrektur lässt sie sich wiederholen. Um einzelne Dateien als getrennte Tabellen zu laden, markiere die Dateien gemeinsam und ziehe die Auswahl ins Fenster.

## Die Vorschau auswerten

**Datenqualität** zeigt pro Spalte leere Werte, unterschiedliche nicht leere Werte, Zahlen, Datumsangaben und sonstige Texte. Bei verschiedenen Typen nennt die Anzeige die erste Datenzeile, die vom häufigsten Typ abweicht. Bei Gleichstand zählt der zuerst beobachtete Typ. Der Test untersucht bis zu 10.000 Zeilen, 100.000 Zellen und 8 MiB Text. Die tatsächlich untersuchte Zeilenzahl steht über der Tabelle. Eine gemischte Spalte kann zum Beispiel bewusst alphanumerische Artikelnummern enthalten. Die Prüfung verändert keine Werte.

## Direkt unterstützte Formate

| Quelle | Verhalten |
| --- | --- |
| CSV, TSV, TXT | Erste befüllte Zeile als Kopfzeile. UTF-8, Windows-1252 und UTF-16 mit Byte Order Mark. Anführungszeichen, Zeilenumbrüche innerhalb von Feldern und die optionale erste Zeile `sep=;` werden berücksichtigt. |
| XLSX | Sichtbare Arbeitsblätter. Berechne Formeln in Excel und speichere die Mappe vor dem Import. Makros und externe Datenverbindungen sind ausgeschlossen. |
| ODS | Liest gespeicherte Werte, Text, Datumsangaben und begrenzt wiederholte Zellen und Zeilen aus `content.xml`. Formatierungen und Formelberechnung werden nicht übernommen. Die Vorschau kann auch ausgeblendete Tabellen oder Zeilen enthalten. |
| JSON | Liste von Objekten. Verschachtelte Objekte ergeben Feldnamen wie `Kunde.Ort`. Listen bleiben als JSON-Text erhalten. Im M-Editor können sie gezielt erweitert werden. |
| JSONL und NDJSON | Ein vollständiges Objekt je befüllter Zeile. Verschachtelte Objekte wie bei JSON. |
| XML | Wiederholte gleichnamige Datensätze direkt unter dem Wurzelelement. Attribute als `@id`, Unterfelder als `Adresse.Ort`. Mehrdeutige Feldnamen und DTDs werden abgewiesen. |
| ZIP | Einzelne Tabellen oder Arbeitsmappen der aufgeführten Formate. Archiveinträge werden im Speicher gelesen. Weitere verschachtelte ZIP-Archive werden übersprungen. Nur unverschlüsselte ZIP32-Archive mit gespeicherten oder Deflate-komprimierten Einträgen und UTF-8-Namen. |

Der native Ordnerimport umfasst die Formate in dieser Tabelle. Die optionalen Konverter für weitere Datenformate werden getrennt aufgerufen. Für Datenbanken stehen SQLite und ausdrücklich eingerichtete ODBC-Verbindungen zur Verfügung. Beim Excel-Export werden die Spaltenbreiten an die Überschriften und die ersten 256 Datenzeilen angepasst. Die farbige Kopfzeile bleibt beim Scrollen sichtbar und die Filter sind direkt in Excel verfügbar.

## Ordner über die Kommandozeile aktualisieren

Lege die Datei `quellen.json` neben den Unterordner `Umsatz`. Das Feld `table` bezeichnet den Tabellennamen im Bericht. Relative Pfade beziehen sich auf den Speicherort von `quellen.json`.

```json
[{"table":"Umsatz","path":"Umsatz"}]
```

```powershell
.\InsightCraft.exe --refresh-report .\Bericht.icraft .\quellen.json .\Aktuell.icraft
```

Das Ziel muss neu sein. Bei einer Mappe mit mehreren Tabellen gib zusätzlich `sheet` an. Für einzeln zugewiesene XLSX-, ODS- und ZIP-Dateien ist dieser Name erforderlich. Die Befehlszeile setzt einen Bericht ohne Kennwort voraus.

## Größen und Arbeitsspeicher

| Bereich | Obergrenze |
| --- | --- |
| CSV, TSV oder TXT | 1 GiB je Datei |
| JSON, JSONL oder NDJSON | 256 MiB je Datei |
| XML, XLSX, ODS oder ZIP | 128 MiB je Datei und 128 MiB entpackte Teile pro Archiv |
| Mehrfachauswahl oder Ordner | 2 GiB Quelldateien und 60 Millionen Datenzellen gesamt. Bis zu 1.024 Dateien je Ordner |
| Einzelne importierte Tabelle | 10 Millionen Zeilen, 512 Spalten, 40 Millionen Datenzellen |
| SQL-Ergebnistabelle | Wie beim direkten Tabellenimport, zusätzlich 512 MiB Zelltext |
| Bericht | 2 GiB serialisierte Berichtsdaten |
| Einzelnes Visual | Bis zu 250.000 Kategorien oder Einzelpunkte. Je nach Darstellung gelten kleinere Anzeigegrenzen. |
| XLSX-Ausgabe | 1.048.575 Datenzeilen pro Blatt, 127 MiB XML des Blatts und 64 MiB fertige Arbeitsmappe |

Diese Werte sind Schutzgrenzen. Der verfügbare Arbeitsspeicher, die Struktur der Daten, Zwischentabellen, Abfrageschritte, Sicherungskopien und die Grenzen der Zielformate können den nutzbaren Umfang deutlich früher einschränken. Insbesondere DAX-Zwischentabellen, M-Umformungen und Power-BI-Exporte behalten eigene Grenzen. Eine knappe CSV-Datei mit Millionen sehr kurzer Zellen benötigt im Arbeitsspeicher ein Vielfaches der Dateigröße.

Große Textdateien werden für UTF-8 und Windows-1252 blockweise verarbeitet. Bei UTF-16 wird die ganze Datei zum Umwandeln eingelesen. Die fertigen Tabellen liegen im Arbeitsspeicher. Größere Importe, Ordner, ZIP und ODS laufen im Hintergrund. Bei Abbruch verwirft die Oberfläche das Ergebnis sofort. Ein laufender Lese- oder Entpackvorgang kann bis zur nächsten Abbruchprüfung weiterlaufen.

Häufig berechnete Zahlen werden als zusammenhängende Spalten gespeichert und bei großen Tabellen parallel auf bis zu acht Threads umgewandelt. Für einfache Kennzahlenkarten werden Filter und Werte direkt spaltenweise verarbeitet. Text- und Datumsfilter verwenden bei höchstens 4.096 verschiedenen Werten ein Wörterbuch mit kompakten numerischen Zuordnungen. Bei Tabellenänderungen wird die jeweilige Zuordnung neu aufgebaut. Der Bericht behält die Originaltexte.

## Belastungstest reproduzieren

```powershell
cargo test --release --locked import::local_sources_tests::ten_million_rows_real_csv_and_card -- --exact --ignored --nocapture
```

Der Test erzeugt nacheinander CSV-Dateien mit einer Regionsspalte und einer Betragsspalte. Er lädt 1, 5 und 10 Millionen Zeilen, prüft die Zeilenanzahl, berechnet eine Kennzahlenkarte zweimal und wechselt die Filter von Region A zu Region B. Bei 10 Millionen Zeilen ergeben sich insgesamt 75 Millionen und für die Regionen 50 beziehungsweise 25 Millionen. Die Zeitmessungen umfassen das Einlesen und die Berechnungen. Erstellung der Testdateien, Darstellung am Bildschirm und Speichern des Berichts sind separat zu betrachten.

