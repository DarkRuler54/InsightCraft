# PBIX-Daten lokal importieren und exportieren

## Berichtsansichten ab 1.6

Der Desktop-Import eigener Daten-PBIX prüft eine Modellanmerkung mit dem SHA-256-Wert des Layouts und den Tabellen- und Spaltennamen. Stimmen diese überein, liest InsightCraft Seitenfilter, Lesezeichen, Farben, Sortierung, Beschriftungen, Schwellen und feste Ziele ein. Geänderte Feldreihenfolgen werden nach Namen zugeordnet. Die Anmerkung darf 4 MiB umfassen. Sie ist lesbar und enthält auch Filtertexte. Der Hash dient dem Abgleich und bestätigt keine Herkunft.

Bei geänderten Layouts oder fehlender Anmerkung entfällt diese Zusatzwiederherstellung. **Nur Tabellen** und das eigenständige Python-Importskript nutzen sie ebenfalls nicht. Bei Tacho und KPI liegen feste Ziele als zusätzliche Kennzahlen im Modell. In Thin-Berichten entfallen diese Ziele.

## Datenmodell und Installation

**PBIX mit eingebettetem Importmodell** ist ein experimenteller Export. Er nutzt den [Builder von pbix-mcp 0.9.154](https://pypi.org/project/pbix-mcp/0.9.154/) und vergleicht das Ergebnis mit dem unabhängigen Leser PBIXRay. Die App startet dafür keinen MCP-Server. Das Setup enthält die Adapter und die Anleitungen. Python und die Bibliotheken müssen bei Bedarf separat installiert werden. Python 3.12 x64 wurde für den Release getestet.

Für beide Funktionen in einer installierten Anwendung die folgende Umgebung unter dem eigenen Windows-Konto anlegen. Die Installation der Abhängigkeiten erfordert Internet und lädt Pakete von PyPI.

~~~powershell
$Umgebung = Join-Path $env:LOCALAPPDATA "InsightCraft\pbix-env"
py -3.12 -m venv $Umgebung
& "$Umgebung\Scripts\python.exe" -m pip install --only-binary=:all: -r "$env:ProgramFiles\InsightCraft\Tools\PBIX\requirements-export.txt"
~~~

1. Unter **Datei → Power BI · Import/Export** die Option **Modellexport mit allen Datenzeilen** und die Ausführung der gewählten Python-Umgebung aktivieren.
2. **PBIX mit Daten speichern …** wählen und die vertrauenswürdige `python.exe` aus dem Unterordner `Scripts` angeben. Einen neuen lokalen Dateinamen wählen.
3. Vor der Weitergabe alle Tabellen und Kennzahlen prüfen. **Die PBIX enthält auch alle ausgefilterten Zeilen unverschlüsselt.** Der Builder legt temporäre SQLite-Metadaten an, die eingebettete Werte enthalten können. Bei normalem Abschluss entfernt er diese Dateien. Bei einem Abbruch können sie im Temp-Ordner zurückbleiben.

Der Export schreibt den aktuellen Stand. Die erzeugten Partitionen enthalten die Daten direkt. Quellpfade, SQL-Verbindungen und Verbindungsprofile werden nicht als Quellen übertragen. Für die spätere Bearbeitung das Original im Format `.icraft` behalten. Die PBIX kann Gestaltung, Lesezeichen und Filter beim Rückimport verlieren. Die Spalten werden nach Inhalt als Zahlen oder Text übertragen. Datumsberechnungen und lokale Formelkürzel sind im Zielsystem zu prüfen. Am besten englische DAX-Funktionsnamen und explizite Tabellenargumente verwenden. Ein interaktiver Test in Power BI Desktop steht aus.

Erforderlich sind befüllte Tabellen mit eindeutigen Feldnamen und passenden Schlüsseln. Der Adapter verarbeitet höchstens 128 Tabellen, 250.000 Zeilen und 512 Spalten pro Tabelle, vier Millionen Zellen insgesamt und 64 MiB je Paket. Abweichende Zellinhalte, unvollständige Schlüssel oder zu große eingebettete Zeilenlisten können den Export abbrechen. Die Alternative ist ein eigener PBIP-Modellexport.

## Ausgeblendete Schlüssel

Der Standardimport liest sichtbare Felder. Für **eigene, zur Verarbeitung freigegebene Berichte** lässt sich zusätzlich **Auch ausgeblendete Beziehungsschlüssel einlesen** wählen. Nur Schlüssel aktiver gerichteter 1:n-Beziehungen zwischen sichtbaren Tabellen kommen dafür infrage. Die Spalten werden anschließend sichtbar und können vertrauliche Werte enthalten. Ausgeblendete Tabellen und Kennzahlen bleiben ausgeschlossen. Die Prüfungen auf geschützte Eingaben bleiben aktiv. Die Option gilt nicht für **Nur Tabellen**.

## Stapelbefehle und Exporttests

Im Quellverzeichnis nach dem Release-Build die gewünschten Dateinamen einsetzen. Die erzeugten Ziele dürfen noch nicht existieren.

~~~powershell
py -3.12 -m venv .venv
$py = (Resolve-Path .\.venv\Scripts\python.exe).Path
& $py -m pip install --only-binary=:all: -r bridge\requirements-export.txt
$exe = ".\target\release\InsightCraft.exe"
& $exe --export-pbix ".\Vertrieb.icraft" ".\Vertrieb.pbix" $py | Out-Host
& $exe --import-pbix ".\Vertrieb.pbix" ".\Kontrolle.icraft" $py | Out-Host
& $exe --import-pbix-keys ".\Vertrieb.pbix" ".\MitSchluesseln.icraft" $py | Out-Host
& $py -B bridge\test_export_pbix.py -v
~~~

## Nur den Import einrichten

Die optionale Python-Brücke liest mit [PBIXRay](https://github.com/Hugoberry/pbixray) sichtbare Tabellen und Spalten aus einem eingebetteten Importmodell. Das Ergebnis ist ein bearbeitbarer InsightCraft-Bericht. Sie brauchen dafür weder Power BI Desktop noch ein Microsoft-Konto.

**Nur eigene, vertrauenswürdige und ungeschützte Dateien verwenden.** Prüfen Sie vorab, ob Sie alle enthaltenen Daten exportieren dürfen. Die neue Datei enthält Klartext. Vertraulichkeitsbezeichnungen, Berechtigungen und Zugriffsregeln werden nicht übertragen. Der Import lehnt erkannte Verschlüsselung, Zeilen- und Objektschutz ab. Diese Prüfung erkennt möglicherweise nicht jede Schutzart. Die Bibliothek verarbeitet das Modell lokal und kann viel Arbeitsspeicher benötigen.

## Bei Installation per Windows-Setup

Das Setup liefert den Hilfscode mit. Das Nachladen der Python-Pakete ist optional. Öffnen Sie eine PowerShell als normaler Benutzer und legen Sie die Python-Umgebung im persönlichen Profil an.

~~~powershell
$Umgebung = Join-Path $env:LOCALAPPDATA "InsightCraft\pbix-env"
py -3.12 -m venv $Umgebung
& "$Umgebung\Scripts\python.exe" -m pip install --only-binary=:all: -r "$env:ProgramFiles\InsightCraft\Tools\PBIX\requirements.txt"
~~~

In InsightCraft unter **Datei → Power BI · Import/Export** das Ausführen der lokalen Python-Umgebung aktivieren. Dann die eigene PBIX-Datei und die Datei `python.exe` unter `%LOCALAPPDATA%\InsightCraft\pbix-env\Scripts` wählen. Die Umgebung ist von der App getrennt und bleibt bei der Deinstallation erhalten.

## Einrichtung im Quellordner

Führen Sie die Befehle im Projektordner mit PowerShell aus. Getestet mit Python 3.12.3 und [PBIXRay 0.15.6](https://pypi.org/project/pbixray/0.15.6/). Die Installation lädt Pakete von PyPI. Der Import selbst funktioniert offline.

```powershell
py -3.12 -m venv .venv
.\.venv\Scripts\python.exe -m pip install --only-binary=:all: -r bridge\requirements.txt
```

Wählen Sie für den Import in InsightCraft die vertrauenswürdige Datei `.venv\Scripts\python.exe`. Die Desktop-Anwendung übergibt das Layout im Arbeitsspeicher. Wenn Sie nur die Tabellen benötigen, können Sie auch direkt eine neue Datei erstellen.

```powershell
.\.venv\Scripts\python.exe bridge\import_pbix.py "Umsatz.pbix" "Umsatz.icraft"
```

## Ein vorhandenes Layout füllen

Erzeugen Sie zuerst ein leeres Layout aus derselben PBIX. Verwenden Sie für die beiden Ausgabedateien jeweils einen neuen Namen.

```powershell
$ordner = (Get-Location).Path
& .\target\release\InsightCraft.exe --import-layout "$ordner\Umsatz.pbix" "$ordner\Layout.icraft" | Out-Host
.\.venv\Scripts\python.exe bridge\import_pbix.py "Umsatz.pbix" "Bericht.icraft" --layout "Layout.icraft"
& .\target\release\InsightCraft.exe --check-report "$ordner\Bericht.icraft" | Out-Host
```

Die Zuordnung erfolgt nach Tabellen- und Spaltennamen. Bestehende Positionen bleiben erhalten, zusätzliche sichtbare Felder und Tabellen werden angehängt. Fehlt ein benötigtes Feld, bricht der Import ab. In diesem Fall können Sie einen neuen Bericht ohne `--layout` erzeugen. Prüfen Sie anschließend Kennzahlen, Datentypen, Zeitangaben, Beziehungen und Filter.

## Umfang und Grenzen

- Übernommen werden gespeicherte Zellwerte als Text. Leere und fehlende Werte werden zu leeren Zellen. Sichtbare Daten können vertrauliche Inhalte enthalten.
- Beim Import über die App oder `--import-pbix` übernimmt InsightCraft zusätzlich aktive 1:n-Beziehungen in einer Richtung zwischen sichtbaren Schlüsseln und unterstützte sichtbare Kennzahlen samt Formel. Die App prüft die Formeln mit ihrem lokalen DAX-Parser. Eine feste Leseabfrage auf die Metadaten von PBIXRay 0.15.6 prüft die Sichtbarkeit. Fehlt diese Information, entfallen die betreffenden Kennzahlen. Ohne die Schlüsseloption können ausgeblendete Spalten und davon abhängige Kennzahlen fehlen. Prüfen Sie die in der App angezeigten Anzahlen. Die Option **Nur Tabellen** und das eigenständige Python-Skript lassen diese Modellergänzungen aus.
- Die Brücke übernimmt keine Verbindungsdaten, Abfragetexte oder Anmeldeinformationen. Sie führt keine in der Datei enthaltenen M-, DAX- oder SQL-Ausdrücke aus. Modelle mit Liveverbindung und DirectQuery werden nicht unterstützt.
- Maximal 64 MiB pro PBIX, 8 MiB pro Layout, 128 sichtbare Tabellen, 1.024 Spalten je Tabelle, vier Millionen Zellen insgesamt und 128 MiB je Ergebnis. Der Speicherbedarf beim Lesen kann höher sein.
- Bestehende Dateien bleiben erhalten. Bei einem Fehler endet das Programm mit Code 2. Die Desktop-Schnittstelle `--desktop` nimmt ein leeres Layout oder `{}` als UTF-8-JSON auf der Standardeingabe an und liefert ausschließlich die fertige JSON-Datei auf der Standardausgabe. Die interne Variante `--desktop-model` übergibt zusätzlich die Kandidaten zur Prüfung in der App.

## Tests

```powershell
.\.venv\Scripts\python.exe -B bridge\test_import_pbix.py -v
```

Für den optionalen Integrationstest verwenden Sie die [öffentlichen Microsoft-Beispiele](https://github.com/microsoft/powerbi-desktop-samples/tree/main/powerbi-service-samples) `Revenue Opportunities.pbix` und `Corporate Spend.pbix`. Speichern Sie die zugehörigen leeren Layouts als `Revenue Opportunities.layout.icraft` und `Corporate Spend.layout.icraft` im selben Ordner. Setzen Sie vor dem Test `$env:ICRAFT_PUBLIC_SAMPLES` auf dessen absoluten Pfad. Der Test vergleicht den Dateiimport mit der Desktop-Schnittstelle. Die Beispiele werden weder mitgeliefert noch automatisch heruntergeladen.
## Zusätzliche lokale Importformate ab 1.7

Die getrennte Datei **requirements-local.txt** richtet in einer ausgewählten Python-Umgebung die optionalen Reader für XLS, XLSB, Parquet, DuckDB, PDF und Access ein. Für Access ist der 64-Bit-ODBC-Treiber nötig. Diesen installiert die Anwendung nicht. Das Zusatzpaket ist für PBIX und die eingebauten lokalen Importformate nicht erforderlich.

~~~powershell
python -m venv .\Datenadapter
.\Datenadapter\Scripts\python.exe -m pip install -r .\requirements-local.txt
~~~

Verwende bei der Installation aus dem Quellcode das Verzeichnis **bridge**, beim installierten Programm den Ordner **Tools\PBIX** für die Requirements-Datei. Der virtuelle Interpreter sollte in einem eigenen, beschreibbaren Benutzerordner liegen. Wähle **Datei → Migrationsprüfung und Datenadapter**, die lokale Quelldatei und anschließend die neu eingerichtete python.exe. Die Zusatzformate werden als Momentaufnahme geladen. Die Tests in test_local_formats.py benötigen außerdem xlwt, pywin32 und den Access-Datenbankprovider.
