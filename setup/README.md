# Windows-Build und Veröffentlichung

Das Offline-Setup für Windows x64 bietet die Installation pro Benutzer unter %LOCALAPPDATA%\Programs\InsightCraft und für alle Benutzer unter %ProgramFiles%\InsightCraft. Für alle Benutzer sind Administratorrechte erforderlich. /CURRENTUSER und /ALLUSERS wählen den Umfang. Bei einer Aktualisierung wird die bestehende Auswahl berücksichtigt. Schließe Editor und Viewer vor dem Update.

Die lokale Ausgabe registriert unter Windows „Öffnen mit“ für Berichte und Vorlagen. Sie installiert keine Cloud- oder Portalwerkzeuge. Das Upgrade vergleicht die vier ausgelieferten Skript- und Anleitungsdateien von 1.6.0 mit ihren Prüfsummen und entfernt nur unveränderte Exemplare. Eigene Datenordner bleiben erhalten.

## Voraussetzungen

- Windows x64, Rust mit dem Ziel `x86_64-pc-windows-msvc`, rustfmt und Clippy.
- Visual Studio C++ Build Tools, MSVC x64 mit `dumpbin.exe` und Windows SDK.
- Python ab 3.11. Die Python-Skripte im Verzeichnis `setup` nutzen die Standardbibliothek. Für den zusätzlichen HTML-Test nach dem Paketbau werden Node.js und jsdom benötigt. Führe diesen Test mit `node setup/test_web.cjs` nur für selbst erzeugte Beispiele aus. Die [optionale PBIX-Brücke](../bridge/README.md) hat eigene Abhängigkeiten.
- Inno Setup 7 unter `%ProgramFiles%\Inno Setup 7` einschließlich `Languages\German.isl`.
- Für den optionalen ODBC-Integrationstest der 64-Bit-Excel-Treiber von Microsoft. Für die Vorschaubilder eine interaktive Windows-Sitzung mit OpenGL-Unterstützung.

## Bauen

Die folgenden Befehle im Projektstamm einzeln ausführen und bei Fehlern anhalten. Die erste Cargo-Ausführung lädt fehlende Abhängigkeiten. Mit gefülltem Cache kann bei Cargo und bei `build_release.py` zusätzlich `--offline` verwendet werden. Das Release-Skript erwartet das Standardverzeichnis `target`.

```powershell
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
python -B setup/build_release.py
python -B setup/test_package.py -v
python -B setup/test_workflows.py -v
python -B setup/test_local.py -v
python -B setup/package.py
python -B setup/release.py
```

1. `build_release.py` baut die x64-GUI mit statischer C-Laufzeit und testet den optimierten Build. Mit der Option `--include-ignored` wird zusätzlich der Test mit dem 64-Bit-Excel-ODBC-Treiber und der Test mit bis zu zehn Millionen CSV-Zeilen ausgeführt. Es ersetzt lokale Pfade beim Kompilieren und prüft das Programm auf erhalten gebliebene Profil- und Projektpfade.
2. `test_package.py` baut ein minimales Testprogramm in einem temporären Verzeichnis. Es startet keine Installation.
3. `test_workflows.py` prüft das gebaute Programm mit synthetischen Beispielen, darunter Aktualisierung mehrerer Quellen, Webfreigaben, beide PBIP-Ausgaben, PBIT und Thin-PBIX.
4. `package.py` prüft GUI-Format, Pflichtdateien und DLL-Abhängigkeiten. Der Inno-Compiler erhält die Versionsnummer aus `Cargo.toml`. Das Ergebnis liegt in `setup/dist/InsightCraft-Setup-x64.exe`.
5. `release.py` übernimmt den bereits geprüften Installer, kontrolliert Versionsressourcen und Aktualität der Eingaben und erzeugt das Verzeichnis `dist`. Es enthält versioniertes Setup, installationsfreies Windows-ZIP, Quell-ZIP, Screenshot-ZIP, zwei Beispielberichte mit HTML-Ausgabe, Ergebnisprojekt, die beiden Modellbeispiele `InsightCraft-1.7.1-Modell-PBIP.zip` und `InsightCraft-1.7.1-Modell.pbit`, Dokumentation und `SHA256SUMS.txt`. `source_archive.py` prüft alle Archivdateien nach dem Schreiben. Nur die dort aufgelisteten Dateien und die Rust-Module aus `src` gehen ins Archiv.

Bei einem Versionswechsel auch die Windows-Ressource `insight.rc` und die Dokumentation aktualisieren. Bei geänderten Abhängigkeiten oder Werkzeugen die Lizenzhinweise vor dem Verpacken mit `python -B setup/notices.py` neu erstellen und prüfen. Dafür werden die passenden Rust-Dokumentationsdateien im Toolchain-Verzeichnis und der Inno-Lizenztext benötigt.

## Screenshots und Beispiele

Mit `python -B setup/preview.py` nimmt die gebaute Windows-EXE zehn Ansichten auf Deutsch und Englisch auf. Der Aufruf erzeugt außerdem sechs bearbeitbare Beispieldateien und prüft sie vor dem Ersetzen mit `--check-report`. Das Verfahren verwendet temporäre Profile und synthetische Daten. Es überschreibt die dafür vorgesehenen Dateien in `docs` und `docs/examples`. Prüfe die Ergebnisse in den Galerien [Deutsch](../docs/SCREENSHOTS.md) und [English](../docs/SCREENSHOTS.en.md).

`python -B setup/source_archive.py` erstellt das Quellarchiv und das separate Screenshot-Paket. Es vergleicht die sechs Beispiele mit dem Generator und prüft beide Archive nach dem Schreiben. Beim regulären Paketbau ruft `release.py` diesen Schritt auf und nimmt beide Dateien in `SHA256SUMS.txt` auf. Nach einer Änderung der Archive müssen auch die Prüfsummen erneuert werden. Die GitHub-Startseiten lassen sich unabhängig vom eingebetteten [Handbuch](../HANDBUCH.md) und [englischen Handbuch](../MANUAL.en.md) pflegen.

Für zusätzliche Importtests installiere die in `bridge/requirements-local.txt` genannten Pakete sowie xlwt und pywin32 in der Testumgebung. Starte dort `python -B bridge/test_local_formats.py -v`. Der Access-Test braucht den lokalen ACE-Treiber. Die Tests erzeugen temporäre Arbeitsmappen und Datenbanken.

## Prüfen und verteilen

Mit `python -B setup/check_installer.py` lässt sich der komprimierte Dateiinhalt des eigenen unsignierten Inno-7-Setups mit den lokalen Eingaben vergleichen. Der Aufruf erwartet denselben Build, der für das Setup verwendet wurde. Für eine aus dem Windows-ZIP entpackte EXE verwende `--exe` und den Pfad zur Datei. Die Prüfung deckt das hier genutzte Paketformat ab. Eine Signaturprüfung und einen Installationstest müssen Veröffentlichende separat durchführen.


```powershell
Get-FileHash -Algorithm SHA256 .\dist\InsightCraft-1.7.1-Setup-x64.exe
Get-FileHash -Algorithm SHA256 .\dist\InsightCraft-1.7.1-Source.zip
```

Vergleiche die Werte mit der zugehörigen Prüfsummenliste. Für den veröffentlichten Build sollte eine frische Windows-Testumgebung Installation, Aktualisierung, Start als Standardbenutzer und Deinstallation abdecken. Dabei Programmversion, Dateihash, Startmenü und Erhalt persönlicher Berichte kontrollieren. Für die tatsächlich ausgeführten Schritte siehe [Testbericht](../TESTBERICHT.md).

Dieses Setup ist unsigniert. Eine eigene Codesignatur verändert die Prüfsumme. Signiere bei Bedarf vor der letzten Erstellung der Prüfsummen und prüfe das zu verteilende Setup erneut.

## Stapelverarbeitung

Die folgenden Beispiele gehen vom Stamm des Quellprojekts aus. Lege eine Kopie von `InsightCraft-1.7.1-Beispiel-Vertrieb.icraft` als `Vertrieb.icraft` dort ab. Die letzten beiden Befehle im ersten Block erfordern außerdem eine eigene vertrauenswürdige `Auswertung.pbix`. Bei installierter Anwendung kannst du `$exe` auf den vollständigen Pfad zu `InsightCraft.exe` setzen. Die Stapelbefehle arbeiten ohne Programmfenster. PowerShell wartet durch die Pipeline auf den Abschluss. Der Rückgabewert steht in `$LASTEXITCODE`. 0 steht für Erfolg, 2 für einen abgelehnten Auftrag. Eingabepfade müssen lokal sein. Geschützte Berichte in der Oberfläche öffnen. Bestehende Zieldateien werden nicht überschrieben.

~~~powershell
$exe = ".\target\release\InsightCraft.exe"
& $exe --check-report ".\Vertrieb.icraft" | Out-Host
& $exe --export-web ".\Vertrieb.icraft" ".\Vertrieb.html" --selector Gebiete Region | Out-Host
& $exe --export-web ".\Vertrieb.icraft" ".\Nord.html" --audience Gebiete Region Nord | Out-Host
& $exe --export-pbip ".\Vertrieb.icraft" ".\NeuesProjekt" | Out-Host
& $exe --import-layout ".\Auswertung.pbix" ".\Layout.icraft" | Out-Host
& $exe --import-pbix ".\Auswertung.pbix" ".\Import.icraft" "$env:LOCALAPPDATA\InsightCraft\pbix-env\Scripts\python.exe" | Out-Host
~~~

Die Beispielanalyse kombiniert zwei Filter. Mehrfach verwendete Felder, mehr als 64 unterschiedliche Werte je Feld und mehr als 512 Kombinationen einschließlich „Alle“ führen zum Abbruch. Alle Auswahlkombinationen werden vorab berechnet. Die Suche im Webbericht zeigt passende Ergebniszeilen. Ein Klick auf eine Kategorie mit passender Auswahl schränkt den gesamten Bericht ein.

~~~powershell
& $exe --export-web ".\Vertrieb.icraft" ".\Analyse.html" --selector Gebiete Region --selector Vertrieb Monat | Out-Host
~~~

Für den optionalen HTML-Interaktionstest nach dem Erstellen der Beispielberichte reicht eine lokale Testumgebung mit Node.js und jsdom.

~~~powershell
npm.cmd install --prefix .\target\web-test --ignore-scripts --no-audit --no-fund jsdom@31.3.0
$env:NODE_PATH = (Resolve-Path .\target\web-test\node_modules).Path
node .\setup\test_web.cjs
~~~

Der PBIX-Datenimport benötigt die [optionale PBIX-Umgebung](../bridge/README.md). Der HTML-Export berechnet alle Seiten aus den gespeicherten Werten und stellt keine automatische Verbindung zu Datenquellen her. Kennwörter gehören nicht in die Befehlszeile. Der Export enthält alle erzeugten Varianten in lesbarer Form.

### Mehrere Freigabewerte

In PowerShell ab 7.3 mit der Standardeinstellung für native Argumente lässt sich eine JSON-Liste als ein Argument übergeben. Die folgende Datei enthält Ergebnisse für Nord und West zusammen.

~~~powershell
& $exe --export-web ".\Vertrieb.icraft" ".\NordWest.html" --audience-any Gebiete Region '["Nord","West"]' | Out-Host
~~~

Verwende genau eine Freigabeoption. `--audience-any` verlangt 1 bis 256 verschiedene nicht leere Texte, die in der Spalte exakt vorkommen. Die Freigabe muss über die gerichteten Beziehungen alle Datenvisuals erreichen. Vor der Berechnung werden Zeilen außerhalb der Freigabe entfernt. Prüfe Titel, Texte und vorberechnete Inhalte separat. Prozessargumente und Befehlsverlauf können die Werte offenlegen.

### Modell, PBIT und Thin-PBIX

**Die ersten beiden Exporte umfassen alle gespeicherten Zeilen, auch ausgefilterte.** Sie sind unverschlüsselt. `--export-pbip` liefert eine Ergebnistabelle je Visual. Für den Rückimport unterstützt `--import-embedded` die eingebetteten Daten aus eigenen Modellexporten ab 1.4. Es führt keine fremden M-Abfragen aus.

~~~powershell
& $exe --export-model ".\Vertrieb.icraft" ".\Modell" | Out-Host
& $exe --export-pbit ".\Vertrieb.icraft" ".\Modell.pbit" | Out-Host
& $exe --import-embedded ".\Modell\InsightCraft.pbip" ".\AusProjekt.icraft" | Out-Host
& $exe --import-embedded ".\Modell.pbit" ".\AusPBIT.icraft" | Out-Host
~~~

Der folgende experimentelle Export benötigt eine eigene `Referenz.pbix` mit einer unterstützten `pbiServiceLive`-Verbindung. Tabellen, Felder und benannte Kennzahlen müssen im Zielmodell bereits vorhanden sein. **Die Ausgabe verweist auf das Modell.** Beim Öffnen in Power BI kann eine Verbindung zu Microsoft entstehen.

~~~powershell
& $exe --export-thin ".\Vertrieb.icraft" ".\Referenz.pbix" ".\Livebericht.pbix" | Out-Host
~~~

## Datenaktualisierung ohne geöffnetes Fenster

`--refresh-report` lädt die angegebenen Eingaben und prüft das Ergebnis, bevor eine neue, unverschlüsselte Berichtsdatei geschrieben wird. Für eine geplante Aufgabe kann der Befehl über die Windows-Aufgabenplanung mit absoluten Pfaden aufgerufen werden. Es wird kein Dienst eingerichtet. Wähle für jeden Durchlauf einen neuen Ausgabepfad. Prüfe den Rückgabewert vor einer weiteren Verarbeitung.

Beispiel für `Quellen.json` zum Vertriebsbericht mit den Spalten `Monat, ID, Umsatz, Kosten` und `ID, Region` in genau dieser Reihenfolge. Die Dateinamen sind relativ zum Ordner der JSON-Datei.

~~~json
[
  {"table": "Vertrieb", "path": "Vertrieb.csv"},
  {"table": "Gebiete", "path": "Zuordnung.xlsx", "sheet": "Gebiete"}
]
~~~

~~~powershell
$exe = Join-Path $env:ProgramFiles "InsightCraft\InsightCraft.exe"
$ziel = ".\Vertrieb-$(Get-Date -Format yyyyMMdd-HHmmss).icraft"
& $exe --refresh-report ".\Vertrieb.icraft" ".\Quellen.json" $ziel | Out-Host
if ($LASTEXITCODE -ne 0) { throw "Aktualisierung fehlgeschlagen" }
~~~

- Das Manifest wird als UTF-8 gelesen. Verwende eindeutige Tabellennamen. Das Feld `sheet` wird nur bei XLSX benötigt. Alternativ sind CSV, TSV, TXT oder JSON möglich. Gib die Ursprungsdaten der gespeicherten Abfragen an. Abgeleitete Tabellen werden automatisch neu berechnet. Für Tabellen ohne Zuweisung bleiben die gespeicherten Werte erhalten.
- SQLite ist über `{"table":"Vertrieb","sqlite":"Quelle.db","sql":"SELECT Monat, ID, Umsatz, Kosten FROM Vertrieb"}` möglich. Für ODBC kann `"sqlite":"Quelle.db"` durch `"odbc_env":"ICRAFT_ODBC_SALES"` ersetzt werden. Die benannte Umgebungsvariable des ausführenden Kontos enthält die ODBC-Verbindungszeichenfolge. Nur lesende Konten und eigene, geprüfte Abfragen einsetzen. Die SQL-Abfrage wird tatsächlich ausgeführt. Manifest, Laufzeitumgebung und Ausgabeverzeichnis durch Zugriffsrechte schützen.
- Der Eingang kann auch eine `.ictemplate` sein. Das Manifest darf höchstens 1 MiB und 256 Einträge umfassen. Das Programm übernimmt keine Pfade, SQL-Anweisungen oder Kennwörter als Verbindungsdaten in die Zieldatei. Prüfe die Ergebnisse vor der Weitergabe.

## PBIX mit eingebettetem Modell

Für das zusätzliche Beispiel `InsightCraft-1.7.1-Modell.pbix` die [Exportumgebung](../bridge/README.md) einrichten. Für den Release die letzte Zeile des Build-Abschnitts durch den folgenden Aufruf ersetzen. Das Skript exportiert den Beispielbericht, liest die Datei zurück und prüft das Modell vor Aufnahme in die Prüfsummenliste.

~~~powershell
python -B setup/release.py --pbix-python ".\.venv\Scripts\python.exe"
~~~

## Optional mit Windows Authenticode signieren

Die mitgelieferte Ausgabe 1.7.1 ist unsigniert. Das normale `package.py` erfordert kein Zertifikat. Für eine eigene signierte Ausgabe ist ein gültiges Code-Signing-Zertifikat mit zugänglichem privatem Schlüssel im Zertifikatspeicher **Eigene Zertifikate** des aktuellen Windows-Kontos nötig. Der Schlüssel kann beispielsweise über den Treiber eines Hardware-Tokens bereitgestellt werden. Niemals Schlüssel, Kennwörter oder Zertifikatsdateien mit privatem Schlüssel ins Repository legen.

1. Den Berichtseditor bauen und testen. Den Pfad zu [SignTool aus dem Windows SDK](https://learn.microsoft.com/en-us/dotnet/framework/tools/signtool-exe), den Fingerabdruck des eigenen Zertifikats und die RFC-3161-Adresse des Zertifikatsanbieters bereithalten.
2. Anstelle des normalen Paketbefehls die folgende Variante ausführen. Die Variablen sind Beispielnamen für die eigenen Angaben. Die Option `/sha1` von SignTool wählt nur das Zertifikat anhand des Fingerabdrucks. Datei und Zeitstempel verwenden SHA-256.

~~~powershell
python -B setup/package.py --signtool "$env:IC_SIGNTOOL" --thumbprint "$env:IC_CERT_THUMBPRINT" --timestamp-url "$env:IC_TIMESTAMP_URL"
if ($LASTEXITCODE -ne 0) { throw "Paketbau oder Signaturprüfung fehlgeschlagen" }
~~~

3. Das Skript signiert und prüft zuerst eine separate Kopie der App, baut daraus das Installationsprogramm und signiert und prüft auch dieses. SignTool kontaktiert den angegebenen Zeitstempeldienst. Fehlende Zeitstempel und Fehler bei der Überprüfung brechen den Bau ab. Die bisherige Setup-Ausgabe bleibt in diesem Fall bestehen. Die EXE unter `target/release` bleibt unverändert. Der von Inno Setup erzeugte Deinstaller wird nicht separat signiert.
4. Signiertes Setup in einer Testumgebung installieren, Signaturen prüfen, Testbericht für die eigene Ausgabe aktualisieren und anschließend `release.py` aufrufen. Nach jeder Änderung neu signieren und die Prüfsummen neu erzeugen.

Für [SignPath Foundation](https://signpath.org/terms) oder [Azure Artifact Signing](https://learn.microsoft.com/en-us/azure/artifact-signing/quickstart) die jeweiligen Freigabe- und Buildprozesse des Anbieters verwenden. Der obige Beispielaufruf unterstützt Zertifikate, die SignTool im lokalen Speicher verwenden kann. Eine Signatur garantiert keine sofortige [SmartScreen-Reputation](https://learn.microsoft.com/windows/apps/package-and-deploy/code-signing-options).

## GitHub

Entpacke das Quellarchiv. Der Inhalt des Ordners `InsightCraft-1.7.1` einschließlich `.cargo` und `.github` gehört in den Repository-Stamm. Die Windows-Workflowdatei prüft Formatierung, Clippy, Tests und Release-Build bei Push, Pull Request oder manuellem Start. Sie veröffentlicht nichts. Die vorbereiteten Beispiele unter `docs` gehören zum Quellarchiv. Das Verzeichnis `target` und eigene Arbeitsberichte bleiben lokal.

1. Prüfe nach dem ersten Push beide READMEs und die Galerien. Die Bilder verwenden relative Pfade und benötigen keinen fest eingetragenen Kontonamen.
2. Erstelle den Release `InsightCraft 1.7.1` mit dem Tag `v1.7.1` auf dem Commit mit den neuen Screenshots.
3. Verwende den [deutschen](../docs/RELEASE.md) oder [englischen](../docs/RELEASE.en.md) Text. Die relativen Links sind für die Ansicht im Repository gedacht. Für die Release-Beschreibung den Text ohne relative Links einfügen und die gewünschten Bilder aus `docs` direkt in das Beschreibungsfeld ziehen. Prüfe die Vorschau.
4. Hänge das Setup, das Windows-ZIP, das Quellarchiv, das Praxispaket, das Screenshot-Paket und `SHA256SUMS.txt` an. Die Prüfsummenliste umfasst auch optionale Beispieldateien aus `dist`.
