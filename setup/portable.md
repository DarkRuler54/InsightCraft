# InsightCraft 1.7.1 für Windows x64

Entpacke das gesamte ZIP in einen lokalen Ordner. Starte dort **InsightCraft.exe**. Das Programm benötigt für lokale Berichte weder Installation noch Anmeldung. Es richtet keine Dateizuordnungen und keine Hintergrunddienste ein. Diese Ausgabe ist unsigniert.

- Mit **Datei → Bericht öffnen** lädst du eine `.icraft`-Datei. Vorlagen haben die Endung `.ictemplate`.
- Ziehe eine oder mehrere CSV-, TSV-, TXT-, JSON- oder XLSX-Dateien ins Fenster. Prüfe die Auswahl in der Vorschau und wähle **Laden**.
- **Datei → Als HTML speichern** erzeugt eine lokale, unverschlüsselte HTML-Datei. Sie enthält alle berechneten Auswahlvarianten. Sie lässt sich offline im Browser öffnen.
- Für Daten aus einer lokalen SQLite-Datei nutze **Daten abrufen → SQLite / ODBC**. Wähle ODBC nur, wenn du eine Verbindung mit dem gewählten Treiber zulassen möchtest. Diese Verbindung kann einen externen Server verwenden.
- Für den optionalen PBIX-Datenadapter liegt eine eigene Anleitung unter `Tools\PBIX`. Verwende bei dessen Einrichtung den Ordner der ausgepackten Anwendung anstelle des Program-Files-Pfads.

Bei einem normalen Start nutzt die ZIP-Ausgabe dasselbe lokale Benutzerprofil wie die installierte Anwendung. Einstellungen, Wiederherstellung und der vorgeschlagene Berichtsordner liegen unter `%LOCALAPPDATA%\InsightCraft`. Diese Dateien und anderweitig gespeicherte Berichte bleiben beim Entfernen des ausgepackten Programmordners erhalten. Speichere eigene Berichte außerhalb des Programmordners. Synchronisierte Ordner können Dateien an andere Dienste übertragen.

Für eine getrennte Ablage starte die Anwendung mit dem ersten Argument **--portable**. Die Ordner Berichte, Recovery, Versions und Refresh sowie Einstellungen liegen dann unter UserData neben der EXE. Dieser Ort muss beschreibbar sein. Durch Windows geschützte Dateien bleiben an das Konto gebunden. Mit **--viewer** öffnet sich die Leseansicht. Die Kombination **--portable --viewer** ist ebenfalls möglich.

Die mitgelieferte `Datenschutz.txt` beschreibt Datenverarbeitung und Speicherorte. `LICENSE.txt` und `THIRD_PARTY.txt` enthalten die Lizenzinformationen.
