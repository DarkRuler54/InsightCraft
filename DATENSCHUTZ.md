# Datenverarbeitung in InsightCraft 1.7.1

## Was lokal bleibt

Die Anwendung braucht kein InsightCraft-Konto. Sie enthält keine eigene Telemetrie, keine Werbedienste, keine Cloud-Synchronisation und keinen automatischen Updateabruf. Der leere Bericht, lokale Dateien, die Karte mit eingebetteten Küstenlinien und die Bearbeitung funktionieren ohne Internet. Arbeitsdaten entstehen zunächst im Arbeitsspeicher. Der Start enthält keine Beispieldaten.

## Speicherorte im persönlichen Profil

- Der Speicherdialog schlägt `%LOCALAPPDATA%\InsightCraft\Berichte` vor. Das Dateimenü listet die Berichte aus diesem Ordner auf. Ein anderer Zielordner kann über den Dateidialog gewählt werden.
- Unter `%LOCALAPPDATA%\InsightCraft\settings.json` liegen nach dem Speichern der Einstellungen Sprache, Erscheinungsbild, die gewünschte Zahl der Rückgängig-Schritte und das Wiederherstellungsintervall.
- Bei aktivierter Wiederherstellung legt InsightCraft für geänderte Berichte einen Zwischenstand unter `%LOCALAPPDATA%\InsightCraft\Recovery` ab. Die Voreinstellung beträgt 60 Sekunden. Windows schützt den Inhalt per DPAPI für das aktuelle Benutzerkonto. Berichte mit Kennwort bleiben zusätzlich mit diesem Kennwort verschlüsselt. Nach erfolgreichem Speichern oder bewusstem Verwerfen entfernt die Anwendung den zugehörigen Zwischenstand. Nach einem Absturz oder bei fehlenden Löschrechten können Dateien zurückbleiben. Beim nächsten Start ohne Dateiargument erscheint gegebenenfalls eine Wiederherstellungsauswahl. Ein Zwischenstand ersetzt keine Sicherung.
- Beim Speichern wird eine temporäre Datei im Zielverzeichnis angelegt und nach erfolgreichem Schreiben umbenannt. Bei Abbrüchen können Dateien mit der Endung .tmp zurückbleiben. Windows kann Verlauf, Auslagerungsdateien, Druckdaten, Fehlerberichte, Sicherungskopien und die Zwischenablage unabhängig verwalten.

## Berichte und Kennwortschutz

Eine gewöhnliche .icraft-Datei enthält lesbares JSON mit allen übernommenen Tabellen, auch den über Seitenfilter ausgeblendeten Zeilen. Sie enthält außerdem Beziehungen, Abfrageschritte, Lesezeichen, Filterbegriffe, Kennzahlen, Beschriftungen und Layout. Der Tabellenname kann einem Dateinamen entsprechen. Eine Datenansicht oder ein Seitenfilter ist keine Zugriffsbeschränkung.

Über **Datei → Bericht schützen** wird die Datei mit einem Kennwort gespeichert. Version 1.7 verwendet die Windows-Kryptografieanbieter mit AES-256-GCM und PBKDF2-HMAC-SHA256 mit 600.000 Durchläufen. Pro Speichervorgang werden Salt und Nonce neu erzeugt. Das Kennwort muss mindestens zwölf Zeichen lang sein. Während der Bearbeitung befinden sich entschlüsselte Inhalte und das Kennwort im Arbeitsspeicher. Dateien und ältere Kopien außerhalb des gewählten Ziels werden durch eine Kennwortänderung nicht nachträglich geschützt. Für verlorene Kennwörter bietet die Anwendung keine Rücksetzung.

## Datenquellen und Verbindungen

- Importierte Quelldateipfade, SQL-Verbindungszeichenfolgen und SQL-Anweisungen werden nicht als Verbindungsdaten im Bericht oder in den Einstellungen gespeichert. Während der Sitzung können sie im Arbeitsspeicher, auch in Rückgängig-Ständen, vorliegen. Beim Schließen der Sitzung werden die aktiven Verbindungen verworfen. Ein ausdrücklich gespeichertes Verbindungsprofil bleibt separat erhalten.
- Die ODBC-Funktion kontaktiert auf ausdrückliche Anforderung den angegebenen Treiber und gegebenenfalls einen externen Datenbankserver. Verbindungsziel, Kontodaten und SQL werden dabei verwendet. Der Treiber oder Server kann diese Informationen speichern oder protokollieren. Verwenden Sie nur vertrauenswürdige DSNs, geeigneten Transportschutz und ein Konto mit reinen Leserechten. Verbindungsrichtlinien und Treibereinstellungen separat prüfen. Auch ein Datenbankname, ein Freitext oder ein Abfrageergebnis kann sensible Informationen enthalten.
- Regelmäßige Aktualisierung ist standardmäßig ausgeschaltet. Bei Aktivierung liest sie die verbundenen Quellen während der Sitzung erneut und kann weitere Serververbindungen auslösen. Abbrechen verwirft das Ergebnis. Eine laufende Abfrage kann bis zur Rückkehr des Treibers weiterlaufen.
- Direkte UNC-Pfade werden in den normalen Dateifunktionen abgelehnt. Als Netzlaufwerke erkannte Windows-Laufwerke werden ebenfalls abgelehnt. Ein synchronisierter Ordner oder ein lokal wirkender Pfad kann dennoch mit externen Diensten verbunden sein. Die Dateiauswahl und Windows-Dienste liegen teilweise außerhalb der Anwendung.
- Die PBIR-Übernahme liest nur lokale Projektdefinitionen. Sie führt keine dort enthaltenen Abfragen aus. Die Excel-Eingabe übernimmt gespeicherte Werte und führt keine Makros aus.

## Weitergabe und Löschung

Prüfen Sie vor der Weitergabe immer die tatsächlichen Inhalte. Leere InsightCraft-Vorlagen im Format `.ictemplate` enthalten keine Datenzeilen und Seitenfilter, können aber in Formeln, Transformationen, Titeln und Feldnamen sensible Texte enthalten. Ergebniskopien übernehmen die Daten aller dargestellten Auswertungen der aktiven Seite einschließlich aggregierter Gruppen außerhalb des Bildausschnitts. Bei Karten und einzelnen Messpunkten können das genaue Koordinaten oder Einzeldaten sein. Eine Ergebniskopie kann Rückschlüsse auf Personen ermöglichen.

CSV, Excel, PDF, PNG und technische Bildschirmaufnahmen werden ohne eigenes Kennwort gespeichert. CSV und Excel berücksichtigen die gewählte Exportart und Spaltenauswahl. PDF und PNG zeigen gerasterte Berichtsseiten. Prüfen Sie kleine Gruppen, Labels und eingeblendete Details.

Zum Löschen die Anwendung schließen und die gewünschten Berichte, Vorlagen, Wiederherstellungsdateien und Exporte über Windows entfernen. Papierkorb, unabhängige Sicherungen, Eingabedateien, Treiberprotokolle und synchronisierte Ordner gesondert beachten. Eine Deinstallation lässt die persönlichen Dateien und Einstellungen erhalten.

## Organisatorische Verantwortung

Prüfen Sie vor der Verarbeitung personenbezogener Daten die Anforderungen für Ihren konkreten Einsatz einschließlich Berechtigungen, Speicherorten, Aufbewahrung und Löschung. Der technische Test stellt keine rechtliche Prüfung oder DSGVO-Zertifizierung dar.

## Zusätzliche Funktionen in 1.2

**Power-BI-Import.** Der integrierte Layoutleser liest lokale Dateien und unterstützte Metadaten. Modellberechnungen können als unterstützte lokale Formeln übernommen werden. Externe Modellverbindungen, M-Quellen und eingebettete Skripte führt er nicht aus. Beim optionalen PBIX-Datenimport wird nach Wahl des Benutzers eine lokale Python-Umgebung mit PBIXRay gestartet. Der Pfad der Eingabedatei kann in der Prozessliste stehen. Die Desktop-Anwendung übergibt das Layout und erhält die Tabellen über lokale Prozesskanäle. Verwenden Sie ausschließlich eigene vertrauenswürdige Dateien und einen vertrauenswürdigen Interpreter. Abhängigkeiten und Systemdienste können temporäre Dateien anlegen. Der Import ist eine Momentaufnahme. Klassifizierungen und Berechtigungen der Ursprungsdatei werden nicht übertragen. Ausgaben des separaten Konverters und des Stapelimports sind unverschlüsselt.

**DirectQuery.** Bei jeder Änderung der Gruppierung, der Kennzahl oder eines Detailfilters kann die Anwendung erneut eine Abfrage mit den betreffenden Filterwerten an den gewählten Server senden. Das Übernehmen in den Bericht speichert ein gruppiertes Ergebnis. Verbindungsdaten werden bei diesem Vorgang während der Sitzung hinterlegt. Trennen beendet die direkte Ansicht. Bereits übernommene Tabellen können bis zum Sitzungsende separat aktualisiert werden. Das Verwerfen eines Ergebnisses beendet einen laufenden Treiber- oder Python-Aufruf gegebenenfalls erst später.

**Lokale HTML-Berichte.** Eine HTML-Datei ist unverschlüsselt und enthält alle vorab berechneten Auswahlvarianten, einschließlich einzelner Gruppen, Bezeichnungen und etwaiger Detailpunkte. Die optionale Zielgruppenregel reduziert Daten vor der Berechnung. Titel, Textfelder und manuell gespeicherte Inhalte sind separat zu prüfen. Filter, Suche und Seitennavigation im Browser stellen keine Zugriffsrechte dar. Die Desktop-Anwendung lädt die Datei nicht automatisch hoch.

## Ergänzungen für 1.3

**Lesezeichen und Seitenwechsel** speichern Filterwerte im Bericht. Die Übernahme auf eine andere Seite verändert deren Filter. Eine leere Vorlage enthält weder aktive Seitenfilter noch gespeicherte Lesezeichen. Verknüpfungen und andere Abfragen können personenbezogene Daten aus mehreren Tabellen in einer weiteren Tabelle zusammenführen.

**PBIP-Ausgaben ohne Modellexport** enthalten die berechneten Ergebnisse aller Seiten einschließlich Textfeldern, Beschriftungen, Filterergebnissen und gegebenenfalls Einzelwerten. Die Kodierung im Datenmodell ist lesbar. Ein Kennwort für die Ursprungsdatei schützt das exportierte Verzeichnis nicht. Prüfen Sie alle Seiten vor der Weitergabe. Es werden keine Quellverbindungen oder Abfragen aus dem Ursprungsbericht als Datenquellen in Power BI eingerichtet.

**Automatische Verarbeitung** erfolgt nur bei ausdrücklichem Aufruf. Das Live-Dashboard führt pro Aktualisierung bis zu drei Abfragen aus. Der Stapelabruf liest die separate JSON-Datei mit den von Ihnen angegebenen Dateipfaden, SQL-Anweisungen und Verweisen auf ODBC-Umgebungsvariablen. Schützen Sie diese Datei und die Ausführungsumgebung vor fremden Änderungen. Verwenden Sie ausschließlich eigene vertrauenswürdige Definitionen. Eine per Stapelabruf erzeugte Berichtsdatei enthält alle gespeicherten Tabellen im Klartext.

## Ergänzungen für 1.4

**DirectQuery auf der Berichtsseite.** Wenn Sie ein Live-Dashboard ohne **Nur Momentaufnahme** als Berichtsseite übernehmen, können auch Klicks in den beiden Diagrammen Filterwerte an den Datenbankserver senden. Die Seite aktualisiert die beiden Gruppierungen und die Kennzahl gemeinsam. **Trennen** in der Leiste dieser Berichtsseite entfernt die Verbindung für alle Tabellen des gewählten Dashboards einschließlich verbundener Kopien. Die separate DirectQuery-Ansicht bleibt unabhängig davon. Die gespeicherte Datei enthält die übernommenen Ergebnisse, jedoch keine Verbindung. Über Rückgängig können Verbindungen während der Sitzung wieder aktiv werden.

**PBIX-Datenimport.** Der reguläre Import über die Oberfläche und `--import-pbix` können neben den Daten auch sichtbare unterstützte Kennzahlen samt Formeltext und geeignete Beziehungen übernehmen. Formeln können vertrauliche Texte oder Werte enthalten. Prüfen Sie die importierten Modellinhalte vor einer Weitergabe. Die Option **Nur Tabellen, ohne Layout** lässt diesen Modellimport aus.

**PBIP mit Modellexport und PBIT.** Beide Ausgaben enthalten alle im Bericht gespeicherten Tabellen im Klartext, auch Zeilen außerhalb der Filterauswahl und ungenutzte Spalten. Dies gilt für **Modellexport mit allen Datenzeilen**, **PBIT mit Daten speichern …**, `--export-model` und `--export-pbit`. Die Daten lassen sich aus den eingebetteten Ausdrücken auslesen. Hinzu kommen Feldnamen, Kennzahlen, Filterwerte, Lesezeichen und Beschriftungen. Das Berichtskennwort und Zugriffsrechte werden nicht übertragen. Auch `--import-embedded` erzeugt eine unverschlüsselte Berichtsdatei. Geben Sie diese Dateien ausschließlich an Personen weiter, die sämtliche Inhalte sehen dürfen. Prüfen Sie beim normalen Ergebnisexport über `--export-pbip` besonders Einzelwerte und kleine Gruppen.

**Thin-PBIX.** Bei `--export-thin` und dem entsprechenden Menüpunkt liest InsightCraft den Modellverweis einer von Ihnen gewählten lokalen Live-PBIX. Die erzeugte Datei enthält Modellkennungen und Berichtsdefinitionen einschließlich Feldnamen, Titeln, Texten und unterstützten Filtern. Sie enthält keine importierten Datentabellen oder Anmeldeinformationen. Schon Beschriftungen und Filter können vertrauliche Werte enthalten. Das Öffnen in Power BI kann eine Verbindung zu Microsoft und eine Anmeldung auslösen. Prüfen Sie das Zielmodell und die dort geltenden Berechtigungen.

## Ergänzungen für 1.5

### Verbindungsprofile

Unter **Quellen aktualisieren → Profil speichern …** können Sie ausdrücklich eine neue lokale Datei mit der Endung `.icconnect` anlegen. Sie kann absolute Dateipfade, Excel-Blattnamen, Tabellen- und Spaltennamen, SQL-Anweisungen, ODBC-Verbindungszeichenfolgen einschließlich Kennwörtern sowie Gruppierungs- und Filterwerte übernommener DirectQuery-Dashboards enthalten. Windows schützt die Datei über DPAPI für das aktuelle Konto. Programme, die unter demselben Konto laufen, können unter Umständen auf die Inhalte zugreifen. Halten Sie das Profil privat und schließen Sie es von Veröffentlichungen und gemeinsam genutzten Ablagen aus.

Der Bericht speichert keinen Verweis auf das Profil. Das Öffnen eines Berichts liest keine eigenständig exportierte .icconnect-Datei. Eine ausdrücklich aktivierte Wiederverbindung nutzt eine eigene geschützte Zuordnung. **Eigenes Profil laden und aktualisieren …** prüft unter anderem die Namen und Reihenfolge der Tabellen und Spalten. Nach Bestätigung fragt die Anwendung die Quellen sofort ab. Dabei können SQL, Filter und Anmeldedaten an externe Server gelangen. Prüfen Sie die betroffenen Verbindungen vorab und verwenden Sie ausschließlich selbst erstellte Profile. Das Trennen einer Sitzung löscht keine gespeicherten Profile. Löschen Sie diese und gegebenenfalls Sicherungen getrennt.

### PBIX und Datenaufbereitung

Für **PBIX mit Daten speichern …** übergibt InsightCraft das Modell mit allen gespeicherten Zeilen, Beziehungen, Formeln und Berichtsinhalten über lokale Prozesskanäle an die ausgewählte Python-Umgebung. Der optionale Adapter mit `pbix-mcp` und PBIXRay erzeugt und prüft das eingebettete Modell lokal. Das Herunterladen der Python-Pakete benötigt separat einen Paketdienst oder eine lokale Paketquelle. Verwenden Sie einen vertrauenswürdigen Interpreter und vertrauenswürdige Abhängigkeiten. Der Adapter legt im Windows-Temp-Ordner temporäre SQLite-Metadatendateien mit eingebetteten Werten an. Bei regulärem Abschluss entfernt er sie wieder. Bei einem Abbruch können Dateien zurückbleiben. Schützen Sie das temporäre Verzeichnis und berücksichtigen Sie diese Kopien bei der Löschung.

**Eine PBIX mit Daten enthält auch ausgefilterte Zeilen unverschlüsselt.** Der Export übernimmt keine Quellverbindungen, Zugangsdaten aus Verbindungen oder Zugriffsrechte. Daten, Formeln, Filter und Texte können vertrauliche Informationen enthalten. Ein Kennwort für die Ursprungsdatei schützt die PBIX nicht. Beim Import übernimmt **Auch ausgeblendete Beziehungsschlüssel einlesen** oder `--import-pbix-keys` auf Wunsch ausgeblendete Schlüssel aktiver, einseitig filternder 1:n-Beziehungen zwischen sichtbaren Tabellen. Die übernommenen Schlüssel werden in InsightCraft sichtbar und können später in Ausgaben enthalten sein.

Pivotwerte und als Überschriften verwendete Zellinhalte können als Spaltennamen im Abfrageschema gespeichert bleiben, auch wenn spätere Schritte die Spalten ändern oder entfernen. Prüfen Sie vor der Weitergabe insbesondere Abfrageschritte, Vorlagen und Überschriften auf vertrauliche Werte. Die JSON-Erweiterung im M-Editor verarbeitet vorhandene lokale Zellinhalte.

## Ergänzungen für 1.6

### Berichte und Datenaufbereitung

- Ein Webbericht enthält alle vorab berechneten Kombinationen beider Auswahlfelder, einschließlich der Ansicht „Alle“. Auch beim Wechsel zwischen Grafik und Tabelle bleiben die zugrunde liegenden Ergebnisse in der unverschlüsselten HTML-Datei. Beschränken Sie die Daten vor der Berechnung auf die vorgesehene Zielgruppe.
- Eigene Daten-PBIX können zusätzliche Informationen über Filter, Lesezeichen, Formatierungen und Zielwerte enthalten. Der Layout-Hash dient beim Rückimport zur Zuordnung dieser Informationen. Er bestätigt weder den Herausgeber noch die Herkunft der Datei.
- Als M-Parameter verwendete Werte können in den gespeicherten Abfrageschritten und in Vorlagen enthalten sein. Spaltenprofile können einzelne Werte wie Minimum und Maximum offenlegen. Prüfen Sie auch Überschriften, Ranglisten und exportierte M-Entwürfe.

## Lokale Ausgabe 1.7.1

Cloud-Werkzeug und Teamportal sind in dieser Ausgabe nicht enthalten. Beim Update entfernt das Setup nur unveränderte Programmdateien dieser beiden Werkzeuge aus Version 1.6.0. Bereits gespeicherte Daten und eigene Skripte werden nicht durchsucht. Windows erhält Einträge für „Öffnen mit“ bei Berichten und Vorlagen.

Bei der Auswahl mehrerer Dateien sind die Quellpfade in der Vorschau sichtbar. Sie bleiben für erneutes Einlesen in der Sitzung. Die Prüfung auf nachträgliche Änderungen vergleicht den geöffneten Bericht vor dem Speichern mit der Datei am bisherigen Speicherort. Der Vergleichswert wird nur bei ausdrücklich aktivierter Wiederverbindung auch im geschützten Profil gespeichert. Er dient der Erkennung von Bearbeitungskonflikten und ist kein Herkunftsnachweis.

SQLite arbeitet mit einer lokalen Datenbank. Die separate, ausdrücklich gewählte ODBC-Verbindung kann einen externen Server kontaktieren. Bei einem Quellenprofil und bei der Stapelverarbeitung sind die jeweils gewählten Verbindungen zu beachten.
## Lokale Erweiterungen ab 1.7

- Mit **--portable** liegt das Programmprofil im Ordner UserData neben der EXE. Ohne diese Angabe bleibt der bisherige Profilpfad erhalten. Das Windows-Konto schützt lokale Verbindungsdaten, Sicherungen und Wiederherstellungen auch im portablen Modus.
- Beim Speichern über die geöffnete Datei bleiben standardmäßig bis zu fünf vorige Stände unter Versions im lokalen Programmprofil erhalten. Die Anwendung schützt sie mit Windows-DPAPI. Ein vorheriges Berichtskennwort bleibt erforderlich. Die Einstellung zur Versionssicherung betrifft künftige Sicherungen. Ältere Kopien bleiben bis zum Entfernen erhalten. Das Löschen oder Verschieben der Berichtsdatei entfernt sie nicht.
- Bei ausdrücklich aktivierter Wiederverbindung enthält Refresh eine von Windows geschützte Zuordnung mit Dateivergleichswert, Intervall und lokaler Quellendefinition. Die Zuordnung gilt für den gespeicherten Stand am bisherigen Ort. Die Anwendung darf dann Dateien oder Ordner einlesen und SQLite-Abfragen ausführen, wenn die betreffende Datei geöffnet wird. Der Viewer und die Befehlszeile laden diese Zuordnung nicht. ODBC bleibt von dieser Automatik ausgeschlossen.
- Optional aufbewahrte M-Entwürfe einschließlich Kommentaren und Konstanten können auch in Vorlagen enthalten sein. Vor der Weitergabe vertrauliche Angaben entfernen. Berichte enthalten zudem vollständige gespeicherte Tabellen. Ausgeblendete Diagramme, Kennzahlfilter und die Leseansicht sind kein Zugriffsschutz.
- Auftragsdateien, Quellmanifeste, Wiederherstellungskopien und Ausgaben wie SVG, PDF, PPTX und Excel getrennt schützen. Bei Excel-Aufträgen sind auch weggefilterte Zeilen enthalten. Die Auftragsprotokolle enthalten Nummer, Ergebnis und Dauer. Manuell gespeicherte Analysen und Migrationsprotokolle können Namen, Ausdrücke und Fehler enthalten. Das Planungsskript richtet nur bei ausdrücklicher Ausführung eine Windows-Aufgabe ein.
- Optionale lokale Adapter werden ausschließlich mit der ausgewählten Python-Umgebung ausgeführt. Verwenden Sie nur vertrauenswürdige Dateien, Treiber und Umgebungen. Insbesondere verknüpfte Access-Daten und Treiber können eigene Verbindungen verwenden. Die Ordnerfunktion verarbeitet unterstützte Dateien der obersten Ebene gemeinsam. Beachten Sie im Einzelfall auch ausgeblendete Quelleninhalte.

