# Änderungen

## 1.7.1

### Zahlen und Filter

- Die Abfrageverarbeitung unterscheidet benachbarte große ganzzahlige Schlüssel bei Sortierung, Rang und Filtern. Der Modellfilter behandelt diese Schlüssel auch bei zwischengespeicherten Spalten getrennt.
- DISTINCTCOUNT zählt einen vorhandenen Leerwert einmal. Bei bestehenden Berichten können sich Ergebnisse entsprechend ändern.
- Ein manueller Seitenfilter bleibt nach dem Wechsel der Diagrammachse aktiv. Eine duplizierte Karte übernimmt Ausnahmen für Klickfilter. Lesezeichen und Seitenwechsel bewahren die Ausnahmen unveränderter Klickfilter.
- Rückgängig stellt nach dem Auflösen einer Gruppe die Mehrfachauswahl wieder her.

### Daten und lokale Arbeitsabläufe

- CSV berücksichtigt gepolsterte Anführungszeichen und Zollzeichen bei der Trennzeichenerkennung. Beim erneuten Import exportierter Daten bleiben bewusst leere Felder und Zeilen mit Leerzeichen erhalten.
- ODS trennt Zellinhalte von Kommentaren und erhält leere Absätze. Formeln ohne gespeichertes Ergebnis und defekte Excel-Blattverweise führen zu einem Fehler.
- Beim Öffnen und Reparieren ungeschützter Berichte sind UTF-8-Dateien mit BOM zulässig. Ein Ordner mit Dateiendung öffnet die Importvorschau. Beim Ablegen einer Adapterdatei wird die Auswahl bis zur Bestätigung oder zum Abbruch angezeigt.
- Hintergrundabfragen und Exporte lassen sich über die Schaltfläche abbrechen. Die Ergebnisse verworfener Vorgänge gelangen nicht in den Bericht. Ein unabhängiger Exportfehler lässt die automatische Aktualisierung weiterlaufen.
- HTML-Titel und Textfelder zeigen die aktuelle Filterauswahl an. Bei eingeschränkten Ausgaben werden bestehende Filterwerte aus der Titelersetzung ausgeklammert. Kennzahlformeln werden dabei nicht veröffentlicht.
- Neue Auftragsvorlagen berücksichtigen vorhandene Tabellen und sichtbare Visuals. Fehlerkategorien im Protokoll erleichtern die Diagnose. Ungültige Formate und Tabellen werden vor der ersten Ausgabe des jeweiligen Auftrags erkannt.

### Dokumentation

- Die neuen Startseiten führen zu den vollständigen Handbüchern in `HANDBUCH.md` und `MANUAL.en.md`. Das Screenshot-Paket enthält zehn Ansichten pro Sprache sowie sechs bearbeitbare Beispieldateien zu Vertrieb, Abfragen und Zielvergleich. Setup und Windows-ZIP sind unverändert.

## 1.7.0

### Lokal installieren und arbeiten

- Das Offline-Setup unterstützt die Installation im eigenen Windows-Konto und die Installation für alle Benutzer. Der Viewer bekommt einen eigenen Eintrag im Startmenü. Die entpackte Windows-Ausgabe kann ihr Profil mit `--portable` neben der EXE ablegen.
- Das integrierte Handbuch enthält einen Übungsbericht. Acht zusätzliche Praxisberichte stehen separat mit Beispieldaten, Offline-HTML und Vergleichswerten bereit.
- Die Versionssicherung bewahrt bis zu fünf Vorgänger des geöffneten Berichts im geschützten Windows-Profil auf. Wiederholtes Speichern ohne Inhaltsänderung verdrängt keine früheren Stände. Bei Schreibfehlern bleiben die alten Sicherungen erhalten. Die Reparatur kann intakte Tabellen in eine neue Datei übernehmen.
- Eigene lokale Quellen können auf Wunsch beim Öffnen und während der Bearbeitung aktualisiert werden. Stapelaufträge verarbeiten mehrere Berichte und führen ein lokales Protokoll. Die Windows-Aufgabenplanung ist optional.

### Import und Analyse

- Ordner lassen sich als gemeinsame Tabelle laden und aktualisieren. Spalten können anders angeordnet sein. Auch Ordner mit den Endungen `.xlsx`, `.ods` und `.zip` werden korrekt erkannt.
- Für große Textdateien gibt es blockweise Verarbeitung. Die Vorschau hilft bei der Prüfung der Datenqualität. Hinzu kommen weitere lokale Formate und optionale Python-Adapter für XLS, XLSB, DuckDB, Parquet, PDF-Tabellen und Access.
- Kalender mit abweichendem Geschäftsjahr, berechnete Tabellen, inaktive Beziehungen, Viele-zu-viele-Beziehungen, zusätzliche Formeln und Abfrageschritte erweitern die Modellierung. Die Migrationsprüfung zeigt vor dem Import erkennbar fehlende Bestandteile an. Power-BI-Dateien, DAX und M werden nur teilweise unterstützt.

### Bedienung und Ausgabe

- Der Designer unterstützt Mehrfachauswahl, Gruppen, Ebenen, Ausrichthilfen, eigene Seitengrößen, gezielte Filterinteraktionen, Was-wäre-wenn-Szenarien und elf zusätzliche Diagrammansichten.
- Im Viewer bleiben temporäre Auswahlen vom bearbeiteten Bericht getrennt. Lange Seitennamen lassen Platz für die Bedienelemente. Escape schließt zuerst die offene Seitenauswahl. Bei langen Meldungen bleibt die Bestätigung erreichbar.
- Das Datei-Menü bleibt transparent zum Bericht hin. Die zusätzlichen Befehle verwenden dieselben Symbole und Abstände wie die übrigen Menüeinträge.
- Das Druckstudio erzeugt Vektor-PDF mit Transparenz, SVG, PNG und PowerPoint mit statischen Folienbildern. Die Vorschau berücksichtigt die Seiten des Tabellenanhangs. Dynamische Titel werden dort aufgelöst.

### Umstieg

Die Berichte verwenden weiterhin Formatversion 3. Bewahre vor der Bearbeitung eine Kopie älterer Dateien auf. Neue Abfrageschritte und Gestaltungseinstellungen sind für ältere Programme möglicherweise unbekannt. Die Windows-Dateien sind unsigniert.

## 1.6.1

### Lokaler Betrieb

- Setup und Quellarchiv enthalten die lokale Desktopanwendung mit dem optionalen PBIX-Dateiadapter. Cloud-Werkzeug und Teamportal aus 1.6.0 entfallen. Beim Update erkennt das Setup die vier unveränderten Dateien dieser beiden Werkzeuge an ihren Prüfsummen. Andere Dateien und Datenordner bleiben erhalten.
- Wer die frühere Portalversion separat nutzt, sollte vor einem Update seine Daten sichern und den Server beenden. Im Release 1.6.0 stehen die bisherigen Quellen weiterhin zur Verfügung.
- Das Windows-ZIP startet nach dem Entpacken ohne Installation. Die Anwendung nutzt das persönliche Windows-Profil. Der Installer registriert „Öffnen mit“ für Berichte und Vorlagen.
- Der Datenbankdialog beginnt immer mit SQLite. Eine geänderte ODBC-Konfiguration erfordert vor der Abfrage eine neue Bestätigung. Der lokale HTML-Export steht unter **Datei → Als HTML speichern**.

### Bearbeitung, Import und Wiederherstellung

- Mehrere Dateien können gemeinsam ausgewählt oder ins Fenster gezogen werden. Die Vorschau zeigt die Quellen und erlaubt die gezielte Übernahme von Tabellen. „Aktualisieren“ verwendet den Quellendialog bei bestehenden Verbindungen.
- Bei einer zwischenzeitlich geänderten oder gelöschten Berichtsdatei weist die Anwendung auf den Speicherkonflikt hin. Über **Speichern unter** lässt sich eine separate Fassung sichern.
- Verbesserungen für Excel-Datumsgrenzen, Text-Escapes, führende Leerzeilen in CSV, Zahlen mit Tausendergruppen sowie lange JSON-Kennungen. Doppelte JSON-Schlüssel führen zu einer Fehlermeldung.
- Beim Ziehen und Anklicken von Feldern werden die Rollen konsistent zugeordnet. Ein verdecktes Diagramm reagiert nicht mehr auf einen Klick auf das darüberliegende Visual. Ungültige Filter werden abgewiesen.
- Bei langen Tabellen und Diagrammen kann man auf dem Bildschirm blättern. PNG und PDF enthalten weiter die sichtbare bzw. begrenzte Darstellung. Vollständige Ergebniszeilen lassen sich als CSV oder Excel exportieren.

### Lokale HTML-Ausgabe

- Sortierung bleibt bei der Suche erhalten. Gleichnamige Filterfelder werden unterschieden. Leere Stichproben zeigen keine Daten, ohne den gesamten Export abzubrechen.
- Der Druck berücksichtigt gefilterte Tabellenzeilen der aktuellen Seite und lädt dafür höchstens 150.000 Zellen zusätzlich. Bei Erreichen der Grenze erscheint ein Hinweis.

## 1.6.0

### Analysen und Webberichte

- Fünf neue Darstellungen ergänzen den Berichtseditor. Wasserfall, Tacho, KPI, gestapelte Säulen und 100-%-Säulen sind in den Analysebeispielen als `.icraft` und HTML zu sehen.
- Der Webexport kombiniert zwei Auswahlfelder mit bis zu 24 Werten pro Feld und insgesamt bis zu 128 Kombinationen einschließlich „Alle“. Die Kommandozeile unterstützt zweimal `--selector TABELLE SPALTE`. Unterstützte SVG-Diagramme lassen sich als Ergebnistabelle anzeigen.
- Feste Zielwerte werden im Modell-PBIP, in PBIT und Daten-PBIX statisch übernommen. Die Thin-PBIX enthält keinen Zielwert. Der reguläre Rückimport eigener Daten-PBIX kann bei übereinstimmendem Layout-Hash Filter, Lesezeichen und Formatierungen wiederherstellen.

### Berechnungen und Abfragen

- Sechs DAX-Vorlagen für Zeitverlauf und Zahlungen ergänzen den Kennzahleneditor. Neu sind Geschäftsjahresenden für `DATESYTD` und `TOTALYTD`, Kalender, virtuelle Datumstabellen, Datumsarithmetik mit ganzen Tagen sowie `XIRR` und `XNPV`.
- DAX unterstützt zusätzliche Funktionen für den ersten und letzten gefüllten Wert, `COUNTAX`, `GEOMEANX`, `CONTAINS`, `ISEMPTY`, Kommentare und Tabellen in `KEEPFILTERS`. Die Behandlung leerer Werte bei `==` und `IN` wurde angepasst.
- Acht M-Vorlagen ergänzen die Abfragebearbeitung. Neu sind Ranglisten mit drei Gleichstandsregeln, Spaltenprofile, höchste und niedrigste Werte, bedingte Zeilenbereiche, alternierende Zeilen, Überschriftentransformationen, `Table.Buffer`, `List.Mode` und `List.Percentile`.
- Führende konstante Parameter in `let` werden beim Laden durch ihre Werte ersetzt und mit den Schritten gespeichert. Die Namen der Parameter bleiben nur im ursprünglichen M-Entwurf erhalten.

### Optionales Cloud-Werkzeug

- Das Python-Werkzeug der früheren Ausgabe verwendet eine interaktive Microsoft-Entra-Anmeldung. Es unterstützt Arbeitsbereiche, Elemente, DAX-Abfragen, Berichtsdownloads und ausdrücklich bestätigte Modellaktualisierungen. Tests gegen einen Microsoft-Mandanten stehen aus.

### PBIP speichern

- Wenn Windows den vollständig geschriebenen Projektordner kurzzeitig sperrt, versucht InsightCraft den abschließenden Schritt für maximal rund eine halbe Sekunde erneut. Vorhandene Zielordner bleiben unberührt.

### Umstieg

- Das Dateiformat bleibt bei Version 3. Bewahre die Originale auf, da ältere Ausgaben neue Visuals, Formeln und Abfrageschritte möglicherweise nicht verarbeiten können. Die Power-BI-Unterstützung bleibt auf ausgewählte Funktionen und Formate begrenzt.

## 1.5.0

### PBIX mit eingebettetem Importmodell

- InsightCraft kann erstmals eine PBIX mit eingebetteten VertiPaq-Daten erzeugen. Der experimentelle Export nutzt die optionale Python-Brücke (siehe `bridge/README.md` im Quellarchiv) mit `pbix-mcp` 0.9.154. PBIXRay prüft vor der Ausgabe die enthaltenen Zeilen, Beziehungen und Modellkennzahlen. Die Datei enthält auch ausgefilterte Werte im Klartext. Eine Prüfung in Power BI Desktop steht aus.
- Beim Import können Berechtigte zusätzlich ausgeblendete Schlüssel aktiver 1:n-Beziehungen mit einer Filterrichtung zwischen sichtbaren Tabellen übernehmen. Die Schlüssel werden sichtbar. Der Standardimport beschränkt sich weiterhin auf sichtbare Felder.
- Der Release enthält einen synthetischen Vertriebsbericht als `InsightCraft-1.5.0-Modell.pbix` sowie Beispiele als InsightCraft-Bericht, Webbericht, PBIP und PBIT.

### Datenverbindungen und Berechnungen

- Ein separates `.icconnect`-Profil speichert auf Wunsch Verbindungen zu Dateien, SQLite und ODBC sowie die Einstellungen übernommener DirectQuery-Dashboards. Das Profil ist mit Windows-DPAPI für das aktuelle Konto geschützt und kann Kennwörter enthalten. Zur Wiederherstellung sind die manuelle Auswahl des Profils, ein passendes Schema und die Bestätigung der sofortigen Abfrage erforderlich.
- DAX unterstützt unter anderem Mengenoperationen auf virtuellen Tabellen, `RANKX` auf gruppierten oder projizierten Zeilen, `TREATAS` in `CALCULATE`, `IN`, `CONTAINSROW`, `CONCATENATEX`, weitere Mathematikfunktionen sowie Periodenvergleiche und Arbeitstage mit Feiertagen.
- Der M-Editor kann verknüpfte Tabellen aggregieren, zusammenhängende Gruppen bilden, Tabellen transponieren, Kopfzeilen umwandeln, Pivotspalten aus vorhandenen Werten erzeugen und lokale JSON- oder Textlisten aufteilen. Bei unerwarteten Überschriften hält die Aktualisierung an.

### Teamportal

- Suche und Filter helfen bei der Auswahl von Berichten. Favoriten werden pro Konto gespeichert. Die Startseite zeigt den Zustand geplanter Live-Aktualisierungen an.
- Ein separater, optionaler Prozess aktualisiert Live-Berichte aus lokalen Dateien und SQLite in Minutenintervallen oder täglich zu einer UTC-Uhrzeit. Die Administration kann Pläne pausieren, fortsetzen und entfernen sowie die letzten 30 Läufe prüfen. Die Freigaben werden vor der Umschaltung erneut geprüft.
- Unter Windows kann die Aktualisierung nun auch auf Datenträgern ohne Unterstützung für harte Dateiverknüpfungen eine neue Datei anlegen. Vorhandene Zieldateien bleiben erhalten.

### Umstieg

Die Berichtsdatei behält Formatversion 3. Speichere beim Umstieg eine separate Kopie für ältere Programmversionen. Stoppe vor dem Update den bisherigen Portalserver und sichere dessen Datenordner. Die Portalanleitung der damaligen Version beschreibt die Einrichtung der Zeitpläne. Lies vor einer Weitergabe die [Datenschutzhinweise](DATENSCHUTZ.md) und die Grenzen im [Testbericht](TESTBERICHT.md).

## 1.4.0

### Berichte und Datenmodell

- **DirectQuery auf der Berichtsseite** erlaubt nach der Übernahme eines Live-Dashboards weitere Datenbankabfragen. Ein Balkenklick aktualisiert beide Gruppierungen und die Kennzahl gemeinsam. **Nur Momentaufnahme** erstellt eine lokale Seite. Die Datei enthält in beiden Fällen die letzten Ergebnisse. In 1.4 gilt die Verbindung nur für die Sitzung.
- **Modellkennzahlen** unterstützen virtuelle Tabellen mit `SUMMARIZE`, `SUMMARIZECOLUMNS`, `TOPN`, `ADDCOLUMNS`, `SELECTCOLUMNS` und `CALCULATETABLE`. Hinzu kommen `LOOKUPVALUE`, `ISINSCOPE`, weitere Statistikfunktionen und ein Assistent für Gruppenberechnungen.
- **M-Editor** unterstützt verzweigte lokale Abfragen, regionale Zahlen- und Datumsumwandlungen, `try … otherwise` und Schritte zum Ersetzen oder Entfernen von Konvertierungsfehlern. Filter können mehrere Bedingungen und Listen verwenden.

### Austausch mit Power BI

- **Modellexport** erstellt ein PBIP-Projekt oder eine experimentelle PBIT mit den gespeicherten Tabellen, Beziehungen und Kennzahlen unterstützter Modelle. Der Rückimport liest die eingebetteten Werte eigener Modellexporte. Der bisherige PBIP-Ergebnisexport bleibt die Voreinstellung.
- **Thin-PBIX** erzeugt experimentell einen Bericht zu einem bereits vorhandenen Modell. Dazu ist eine eigene kompatible Live-PBIX als Referenz nötig. In 1.4 lässt sich noch keine PBIX mit eingebettetem Importmodell schreiben.
- **PBIX mit Daten** übernimmt über den optionalen Adapter auch unterstützte sichtbare Kennzahlen und geeignete aktive 1:n-Beziehungen mit einer Filterrichtung. Prüfe Feldzuordnung, Summen, Filter und Zugriffsrechte nach dem Umstieg.

**PBIP mit Modellexport und PBIT enthalten alle gespeicherten Datenzeilen unverschlüsselt, auch ausgefilterte Werte.** Die ursprünglichen Berechtigungen gelten für diese Dateien nicht. Der Austausch deckt nur einen Teil der Microsoft-Formate ab. Details und Beispiele stehen im deutschen Handbuch des Quellarchivs.

### Webberichte und Portal

- **Zeilenfreigaben** kombinieren direkte Regeln und Gruppen. Pro Person und Bericht sind 1 bis 256 genaue Werte möglich. Eine persönliche Sperre hat Vorrang. Mit `--audience-any` lässt sich auch die lokale HTML-Ausgabe auf mehrere Werte beschränken.
- **Statische Berichte** behalten bis zu fünf frühere Fassungen zur Wiederherstellung. Unveränderte Uploads erzeugen keine weitere Version.
- **Portalaktualisierung** liest auf Anforderung der Administration neue Daten aus zugewiesenen lokalen Dateien und SQLite. Vor der Umschaltung auf die neue Berichtsdatei prüft das Portal die Webausgabe für alle aktiven Wertekombinationen.

### Umstieg

Die Berichtsdatei verwendet weiterhin Formatversion 3. Bewahre für ältere Programmversionen eine Kopie auf. Neue Abfrageschritte und Formeln können dort unlesbar sein. Stoppe vor einem Portalupdate den bisherigen Server und sichere den Datenordner. Die Datenbank wird beim ersten Start aktualisiert. Der [Testbericht](TESTBERICHT.md) nennt die geprüften Abläufe und Grenzen.

## 1.3.0

- **Berichte** können Filteransichten als Lesezeichen speichern und die aktuelle Auswahl auf eine Detailseite übertragen. Das Vertriebsbeispiel enthält fünf gespeicherte Ansichten und eine regionsabhängige Kennzahl.
- **Berechnungen** können über gerichtete Beziehungen auf andere Tabellen zugreifen. Neu sind unter anderem `RELATED`, `RELATEDTABLE`, kontextabhängige Rangfolgen, Zeitfenster und zusätzliche Statistikfunktionen. Leere DAX-Ergebnisse blockieren einen Webbericht bei beschränkter Zielgruppe nicht mehr.
- **Abfragen** verknüpfen lokale Tabellen, fügen sie an und pivotieren oder entpivotieren Spalten. Ein Assistent erzeugt den bearbeitbaren M-Ausdruck. Gemeinsame Aktualisierung und Rückgängig berücksichtigen abgeleitete Tabellen. Modelländerungen werden auf gebrochene Kennzahlenbezüge geprüft.
- **DirectQuery** bietet ein Live-Dashboard mit zwei Gruppierungen und einer eigenen Abfrage für die Kennzahl. Eine gruppierte Momentaufnahme lässt sich als Berichtsseite übernehmen.
- **Automatisierung** lädt mit `--refresh-report` die ausdrücklich zugeordneten Dateien oder Datenbanken in einen neuen Bericht. Ein fehlerhafter Eingang verhindert die Übernahme des gesamten Laufs.
- **Power BI** erhält über `--export-pbip` oder das Dateimenü ein lokales Projekt mit vereinfachtem Layout und eingebetteten Ergebnistabellen pro Visual. Die Modellverbindungen, Formeln und Berechtigungen bleiben im Ursprungsbericht. Das Projekt ist kein verlustfreier PBIX-Export.
- **Teamportal** unterstützt pro Konto und Bericht einen eigenen exakten Freigabewert, erneute Prüfung während der Ausgabe und ein begrenztes Ereignisprotokoll. Leere und zwischen Zielgruppen geteilte Schlüssel werden abgewiesen. Statische Uploads bleiben im gesamten jeweiligen Arbeitsbereich sichtbar.

Das Berichtsformat trägt weiterhin die Nummer 3. Ältere Anwendungen verstehen neue Abfrageschritte und Formeln unter Umständen nicht und können Lesezeichen beim Speichern entfernen. Vor dem Umstieg eine Kopie behalten. Die [Testdokumentation](TESTBERICHT.md) nennt geprüfte Szenarien und Grenzen.

## 1.2.0

### Berichte und Berechnungen

- Das Dateimenü öffnet sich links unter dem Reiter. Die Arbeitsfläche bleibt ohne Grauschleier sichtbar. Alt+F, Esc und Klicks außerhalb sind berücksichtigt.
- Wiederverwendbare Modellkennzahlen mit Vorschau, Verweisen, Umbenennen und Abhängigkeitsprüfung. Der DAX-Teilumfang unterstützt Variablen, Verzweigungen, Zeileniteratoren, Filterkontext und ausgewählte Zeitvergleiche.
- M-Editor mit Vorschau, Import und Export. Unterstützte M-Ausdrücke werden in dauerhaft wiederholbare Abfrageschritte übersetzt. Neu sind unter anderem Gruppierung, Spaltenteilung, Zusammenführen, Index und Auffüllen.
- DirectQuery für serverseitige Gruppierung, sechs Berechnungen und Detailfilter. Die gruppierten Ergebnisse lassen sich als Diagramm in einen Bericht übernehmen.
- Korrektur der Wiederherstellung bei bereits beendeten Prozessen und wiederverwendeten Prozesskennungen.

### Import und Zusammenarbeit

- Unterstützte Berichtslayouts aus PBIX, PBIT, PBIP und PBIR. Modellstruktur, Beziehungen und geeignete Kennzahlen aus verfügbaren Modelldefinitionen. Optionale Datenübernahme aus ungeschützten PBIX-Importmodellen mit lokaler Python-Umgebung und PBIXRay.
- Eigenständige HTML-Berichte mit Seiten, Suche, Sortierung und vorberechneten Auswahlvarianten. Eine Zielgruppenregel reduziert die Tabellen vor der Berechnung.
- Optionales selbst gehostetes Teamportal mit benannten Arbeitsbereichen, Leser- und Herausgeberrechten, Browser-Upload, Versionsprüfung beim Ersetzen und HTTPS-Unterstützung.
- Kommandozeilenwerkzeuge für Strukturimport, PBIX-Übernahme, Berichtsprüfung und HTML-Export. Die zusätzlichen Werkzeuge befinden sich unter Tools im Installationsordner. Es wird kein Dienst im Hintergrund registriert.

### Umstieg

Beim Speichern schreibt InsightCraft Formatversion 3. Dateien der Versionen 1.0 und 1.1 bleiben lesbar. Speichere beim Umstieg zuerst eine separate Kopie. Bei einer PBIX-Migration werden vorhandene Microsoft-Zugriffsregeln und Kennzeichnungen nicht übertragen. Prüfe Daten, Filter und Kennzahlen vor einem produktiven Einsatz. Die Bedienhinweise im Quellarchiv und der [Testbericht](TESTBERICHT.md) beschreiben den Funktionsumfang und die Grenzen.

## 1.1.0

### Korrekturen gegenüber 1.0.0

- Das Ringdiagramm berechnet Gesamtwerte aus den gefilterten Datenzeilen. Bei Gruppenmitteln von 20 und 50 im Regressionstest ergibt sich der korrekte Gesamtmittelwert 30.
- Beim Entfernen eines Wertefelds wechselt das Visual nicht mehr unbemerkt zur Zeilenanzahl. Fehlende Zuordnungen lassen sich neu belegen.
- Berechnete Spalten behalten ihre Formeln. Bearbeitung und Aktualisierung berechnen die abhängigen Spalten neu. Das erneute Laden der Quelldatei funktioniert auch bei hinzugefügten Berechnungen.
- CSV- und Excel-Export zeigen den gewählten Zeilenumfang und die Spalten an. Eine Suche in der Datenansicht schränkt einen regulären Berichtsexport nicht mehr heimlich ein.
- Streudiagramme berücksichtigen die gemeinsame Zahleninterpretation und behalten mehrere Datenpunkte mit gleicher Koordinate.
- Neue Visuals werden innerhalb der Berichtsfläche platziert. **Im Raster anordnen** verteilt die vorhandenen Visuals auf Wunsch neu.
- Mehrere sichtbare Excel-Blätter erhalten jeweils das Tabellenlimit und teilen sich ein eigenes Arbeitsmappenlimit.

### Neue Funktionen

- Abfrageschritte mit erneuter Ausführung, dynamische Kennzahlen, zusätzliche Datumsfunktionen und eindeutige Werte.
- Interaktive Datenschnitte, Matrix, Kombidiagramm, farbige Schwellenwerte, Datumshierarchie und Detailzeilen. Offline-Weltkarte mit Längen- und Breitengraden.
- Grafisches Datenmodell, Prüfung der Beziehungsfelder und Kategorien aus verknüpften Tabellen. Zwischenspeicher für wiederholte numerische Auswertungen.
- SQLite über Windows und Leseabfragen über 64-Bit-ODBC. Manuelles oder regelmäßiges Aktualisieren verbundener Quellen während der Sitzung.
- Begrenzter Layoutimport für lokale PBIP/PBIR-Projekte. Daten, Beziehungen und Geschäftslogik müssen neu zugewiesen oder erstellt werden.
- Mehrseitiges PDF, XLSX, explizite Spaltenauswahl, Vorlagen und Ergebniskopien.
- Optionaler Kennwortschutz, kontogebundene Wiederherstellung und Einstellungen für Verlauf und Sicherungsintervall.
- Deutsche und englische Oberfläche, Dunkelmodus, Feldzuordnung per Ziehen, Suchbefehle und zweisprachiger Installer.

### Hinweise zum Umstieg

Die Anwendung kann Berichte der Version 1.0 öffnen. Beim Speichern wird Formatversion 2 geschrieben. Bewahre die Originale für eine Rückkehr zur vorherigen Version auf. Bereits in Version 1.0 als feste Werte gespeicherte Berechnungen enthalten keine rekonstruierbaren Formeln. Lege diese Ausdrücke einmal neu an. Quellen sind nach jedem Neustart erneut zuzuweisen.

Die Bedienhinweise im Quellarchiv erläutern Funktionsumfang und Grenzen. Der [Testbericht](TESTBERICHT.md) nennt die geprüften Abläufe und die verbleibenden Prüflücken.
