# Testbericht für InsightCraft 1.7.1

Am 31. Dezember 2026 unter Windows x64, Build 26300, und in der Windows-Sandbox, Build 26100, geprüft. Die Prüfung nutzte synthetische Daten, Beispielberichte aus früheren Versionen und zwei lokal vorliegende öffentliche PBIX-Beispiele. Die Anwendung wurde mit Rust 1.100.0 für Windows x64 gebaut. Python 3.12.3, Inno Setup 7 und Node.js 22 mit jsdom kamen beim Paketbau und in den Prüfungen zum Einsatz.

## Ergebnis

**449 automatisierte Tests bestanden.** Die Zahl umfasst 396 Rust-Tests im optimierten Build und 53 Python-Tests. Die weiteren Prozess-, Bedienungs- und Installationstests sind separat aufgeführt. Wiederholungen und die unten genannten Einzelwerte zählen nicht als weitere Tests in dieser Summe.

| Prüfung | Ergebnis |
| --- | --- |
| Rust mit den beiden optionalen Prüfungen für Großimport und Excel-ODBC | 396 bestanden, 0 übersprungen |
| Davon simulierte Bedienung in den beiden Modulen für egui-Interaktion | 52 bestanden |
| Verpackung, durchgängige Arbeitsabläufe und lokale Funktionen | 7 + 13 + 12 bestanden |
| Lokale Adapter, PBIX-Import und PBIX-Export | 7 + 6 + 8 bestanden |
| Rust im Debug-Modus | 394 bestanden, 2 im Release geprüft |
| Formatierung und Clippy für alle Targets mit Warnungen als Fehler | bestanden |

## Was sich für bestehende Berichte ändert

- **Leerwerte.** In der Folge A, leer, leer, A, B liefert DISTINCTCOUNT jetzt 3. DISTINCTCOUNTNOBLANK liefert weiterhin 2. Wer Leerwerte bisher unabsichtlich ausgeschlossen hat, sollte die Kennzahlen prüfen.
- **Große Schlüssel.** Die IDs 9007199254740992 und 9007199254740993 konnten beim Filtern und Sortieren zusammenfallen. In einer eigenen Datenreihe mit 30 positiven und negativen Ganzzahlen wichen bei 1.7.0 schon mit dem Gleichheitsfilter 56 von 90 Werten ab. In 1.7.1 stimmten alle 354 geprüften Ergebnisse für Gleichheit, Ungleichheit, größer und kleiner mit einer unabhängigen Python-Berechnung überein. Verglichen wurden Summe und beide Varianten der eindeutigen Zählung. Der Test steht in `setup/test_local.py`. Arithmetische DAX-Ausdrücke arbeiten weiterhin mit Gleitkommazahlen.
- **Filter und Karten.** Ein Achsenwechsel konnte einen manuellen Filter aushebeln. Beim Duplizieren einer Vergleichskarte, Wechseln der Seite und Aufrufen eines Lesezeichens konnten Ausnahmen für Klickfilter verloren gehen. Die neuen Tests kontrollieren die Zahlen und die Auswahl nach der Änderung. Rückgängig stellt auch eine aufgelöste Gruppenauswahl wieder her.
- **Import und Ausgabe.** Die Prüfungen decken mehrzeilige und leere CSV-Felder, ODS-Kommentare, fehlende Formelergebnisse, beschädigte Excel-Blattverweise, Ordner mit Dateiendung und UTF-8-Berichte mit BOM ab. HTML-Titel folgen der Auswahl. Die Titelersetzung gibt keine Kennzahlformeln oder vorab gesetzten Filterbegriffe außerhalb der eingeschränkten Ausgabe preis.
- **Aufträge.** Eine verschobene Auftragsvorlage findet einen ursprünglich relativ geöffneten Bericht wieder. Eine reine Tabelle und eine reine Textseite erhalten jeweils passende Ausgabeformate. Ungültige Formate und Tabellennummern werden vor der ersten Ausgabe des Auftrags abgewiesen. Das Protokoll enthält Fehlerkategorien. Der nächste gültige Auftrag wird weiter ausgeführt. Ein unabhängiger Exportfehler deaktiviert die automatische Datenaktualisierung nicht mehr.

## Bedienung im Windows-Programm

Für die folgenden Prüfungen liefen Kopien der fertigen EXE mit getrenntem portablem Profil auf einem eigenen Windows-Desktop. Die Eingaben wurden automatisiert an die Testfenster gesendet.

1. Einen Bericht mit Umlaut im Namen und UTF-8-BOM öffnen, über das Plus eine Seite anfügen, speichern, rückgängig machen, erneut speichern und wiederholen. Die gespeicherten Dateien hatten nacheinander zwei, eine und zwei Seiten. Erneutes Speichern ohne Änderung belegte keinen weiteren Versionsplatz.
2. Über das Menüband weitere Seiten anfügen, jeweils speichern und die Datei mit sechs Seiten neu öffnen. Die Tabellenzeilen blieben erhalten. Es blieben fünf Vorversionen. Eine fremde Änderung gleicher Dateigröße wurde beim Speichern nicht überschrieben. Der bearbeitete Stand blieb als geändert markiert.
3. Eine Seite anfügen, die automatische Sicherung nach 15 Sekunden abwarten, den Testprozess gezielt beenden und die Anwendung ohne Dateipfad neu starten. Über **Wiederherstellen** öffnete sich eine separate ungespeicherte Arbeitskopie. Der ursprüngliche Bericht und die Sicherungsdatei blieben unverändert.
4. Den Managementbericht aus dem entpackten Praxispaket im Viewer öffnen. Bild ab, Bild auf, F11 und Escape an das Fenster senden. Die Fenstergröße wechselte von 1440 × 900 auf 1920 × 1200 und zurück. Nach dem Schließen waren Rückgabewert und Dateiinhalt korrekt. Die Seitennavigation wird zusätzlich im egui-Test geprüft.

Die egui-Tests bedienen die tatsächlichen Steuerelemente mit simulierten Maus- und Tastaturereignissen. Sie umfassen unter anderem 600 × 400 bei hoher Skalierung, deutsche und englische Dialoge, das Datei-Menü, Datenvorschau, Filter, Layout, Präsentation, abgebrochene Hintergrundvorgänge und die Dateiauswahl für lokale Zusatzformate. Im Ordner `docs` liegen je zehn deutsche und englische Fensteraufnahmen mit 1440 × 900 Pixeln. Die sechs zugehörigen Beispieldateien enthalten ausschließlich synthetische Daten.

## Daten und Belastung

- Die Anwendung öffnete und exportierte elf Beispielberichte aus Version 1.1.0 bis 1.7.0. Alle Ausgangsdateien blieben bytegleich.
- Ein separater Durchlauf umfasste 121 Programmaufrufe, davon 22 erwartete Fehlerfälle, 32 aufeinanderfolgende Ordneraktualisierungen sowie die Prüfung von 1.697 Filterzuständen, 4.881 Ergebniswerten und 29.232 XLSX-Zeilen. Ein einzelner Sammelauftrag erzeugte für 128 Berichte insgesamt 384 Dateien im Format ICRAFT, XLSX und HTML.
- Weitere 56 Aufrufe prüften 43.821 Zellen und zwei erwartete Fehlerfälle bei CSV, ODS und XLSX. Bei einer zusätzlichen XLSB-Datei wurden drei Blätter und 27 Datenzellen kontrolliert. Die Adaptertests nutzten außerdem Access, DuckDB, Parquet, PDF und XLS.
- Der Großtest schrieb und las CSV-Dateien mit einer, fünf und zehn Millionen Zeilen und prüfte die Summenkarte jeweils zweimal. Ein weiterer Test prüfte sechs Aggregationen mit einer Million Zeilen. Der Excel-ODBC-Test nutzte einen installierten 64-Bit-ACE-Treiber. Diese Ergebnisse lassen keine allgemeine Aussage über die Geschwindigkeit breiter Tabellen zu.

## Darstellung und Austausch

- Acht Praxisberichte lieferten 724 korrekte Zahlenvergleiche in 36 Auswahlzuständen mit 46 Seitenansichten. Die portable Ausgabe öffnete alle acht Berichte im Viewer und importierte das PBIX-Beispiel sowie eine Parquet-Datei mit den lokalen Zusatzadaptern.
- Mit jsdom wurden 80 Seitenansichten in den beiden HTML-Beispielen und 46 im Praxispaket geprüft. Hinzu kamen Tastaturbedienung, Suche, Sortierung, Rücksetzen, lange Tabellen, Druckereignisse und Randfälle in Deutsch und Englisch. Das ist eine Prüfung des HTML-Verhaltens ohne vollständigen Browser.
- Für 14 Berichte mit 21 Seiten wurden PDF, PPTX, PNG und SVG geprüft. Die Tests verglichen unter anderem gerenderte PDF-Seiten mit den Folienbildern, prüften die Foliengrenzen und die erste PNG-Ausgabe. Sämtliche Eingaben blieben erhalten.
- Für das Vertriebsmodell stimmten **140 von 140 Vergleichswerten** für Umsatz, Kosten, Gewinn und Marge. Grundlage waren 35 Kombinationen aus Region und Monat, die am 29. Dezember in Power BI Desktop ermittelt und in `docs/reference17.json` hinterlegt wurden. Der Vergleich für 1.7.1 verwendete diese Referenzdatei.
- Der Importadapter las die öffentlichen Beispiele „Revenue Opportunities“ und „Corporate Spend“ mit zusammen 168.525 Zeilen. Eigene PBIP-, PBIT- und PBIX-Beispiele wurden beim Paketbau wieder eingelesen. DAX, M und fremde Power-BI-Modelle werden teilweise unterstützt. Layouts, Zugriffsrechte und beliebige Fremdberichte sind durch die Stichprobe nicht vollständig abgedeckt.

## Installation in der Windows-Sandbox

Der Test lief in einer frischen Sandbox ohne aktiven Netzwerkadapter. Die Eingabedateien waren schreibgeschützt eingebunden. Der Gast hatte Administratorrechte. Die stillen Installationen decken die Wahl des Installationsbereichs und die Abläufe im Installer ab. Die Prüfungen ohne Administratorrechte folgten separat. Ein Test unter Windows 10 steht aus.

| Vorgang | Ergebnis |
| --- | --- |
| Neuinstallation 1.7.1, einmal für alle Benutzer und einmal für das aktuelle Konto | 2 von 2 bestanden |
| Erneute Installation nach Entfernen einer mitgelieferten README im Gast | Datei wiederhergestellt, Installationsbereich beibehalten |
| Upgrade von 1.7.0 auf 1.7.1 ohne Vorgabe des bisherigen Installationsbereichs | 2 von 2 bestanden |
| Deinstallation nach Neuinstallation und nach Upgrade in beiden Bereichen | 4 von 4 bestanden |

Die Neuinstallationen liefen auf Deutsch mit Desktopverknüpfung, die Upgrades auf Englisch. Geprüft wurden Programmversion, Programmordner, Startmenü, Viewer, Desktopverknüpfungen, Deinstallationseintrag und „Öffnen mit“. Die elf Nutzdateien aus dem Setup entsprachen dem Paketbau und der ZIP-Ausgabe. In der Sandbox liefen zusätzlich Ordnerimport, HTML-Export, PDF, SVG, PNG, PPTX und ein PBIT-Rückimport.

Ein eigens veränderter Bericht aus 1.7.0 ließ sich nach beiden Upgrades mit korrektem Seitennamen und Ergebnis exportieren. Seine SHA-256-Prüfsumme blieb während sämtlicher Installationen und Deinstallationen gleich. Alle elf Installerprotokolle endeten erfolgreich und ohne Neustartanforderung. Der zunächst noch belegte Programmordner wurde nach dem Entfernen der Deinstallationsdateien im zweiten Versuch gelöscht. Die abschließende Kontrolle fand keine Installationsordner, laufenden Programmprozesse, Verknüpfungen oder zugehörigen Registrierungen mehr.

## Nachtrag zum Windows-Standardkonto

Drei weitere Durchläufe in Windows 11 Enterprise x64, Build 26100.9974, nutzten jeweils ein frisches Standardkonto mit mittlerer Integritätsstufe. Neuinstallation, Reparatur, Upgrade von 1.7.0 und Deinstallation im eigenen Profil gelangen ohne Rechteerhöhung. Die Prüfung deckte auch die entpackte Windows-Ausgabe, lokale Importe, Exporte, gespeicherte Änderungen und die Bedienung des Viewers ab. Persönliche Berichte blieben erhalten. Die Prüfungen liefen mit demselben Setup und derselben EXE wie oben.

## Build und Prüfsummen

Der geprüfte Programmstand ließ sich aus einem separat entpackten Quellarchiv mit vorbereitetem lokalem Cargo-Cache offline bauen. Auch dieser Build bestand alle 396 Rust-Tests. Die EXE-Dateien unterschieden sich nur in den Zeitstempeln von COFF und Debugverzeichnis sowie der CodeView-Kennung. Die ausgelieferte EXE und das Setup sind unsigniert.

- SHA-256 des geprüften Setups lautet `a8455746daf1f36f5a9f2e6dca2ab017caa73fdfafe5ac602d38f2bd83f772a8`.
- SHA-256 der ausgelieferten Programmdatei lautet `8b72ca8c0ee7acfe3fa1c57ef2c0b95c1ef527390aa6098bd5f193fef5241d89`.

Die GitHub-Dokumentation verwendet separate Startseiten. Die in das Offline-Handbuch eingebundenen Texte liegen unverändert in `HANDBUCH.md` und `MANUAL.en.md`. Die neuen Aufnahmen entstanden mit der oben geprüften EXE.

Die Prüfsummen der Release-Dateien stehen in `SHA256SUMS.txt`. Hinweise zum Nachbauen und zu den enthaltenen Tests stehen in [setup/README.md](setup/README.md). Die zusätzlichen nativen Desktop-, Belastungs- und Sandbox-Durchläufe wurden separat ausgeführt.
