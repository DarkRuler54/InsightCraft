# Berichtsdesigner in InsightCraft 1.7.1

## Layout bearbeiten

Öffne in der Berichtsansicht unter **Visualisierungen → Layout und Ebenen** die schwebende Werkzeugpalette. **Strg+L** blendet sie ein oder aus. Das Fenster lässt sich am Titel verschieben. Auch in einem kleinen Fenster erreichst du die Werkzeuge durch Scrollen.

| Ziel | Vorgehen |
| --- | --- |
| Mehrere Visuals auswählen | Auf der freien Seite einen Rahmen ziehen oder mit Strg weitere Visuals anklicken. Bei einem Datum mit tieferer Ebene bleibt Strg+Klick für die nächste Zeitstufe reserviert. Strg+A wählt alle sichtbaren Visuals aus. |
| Gemeinsam verschieben | Ein ausgewähltes Visual ziehen. Die Auswahl stoppt am Seitenrand. Strg+G gruppiert die Auswahl dauerhaft auf dieser Seite. Strg+Umschalt+G löst die Gruppe. |
| Ausrichten | Links, mittig, rechts, oben oder unten im gemeinsamen Auswahlrahmen ausrichten. Abstand X und Y verteilen die Zwischenräume, sofern genügend Platz vorhanden ist. |
| Präzise platzieren | X, Y, Breite und Höhe in Seitenpixeln für das aktive Element angeben. Beim Ziehen optional das 8-Pixel-Raster oder die Hilfslinien für Kanten und Mittelpunkte aktivieren. |
| Ebenen verwalten | In der Liste steht die vorderste Ebene oben. Die Auswahl lässt sich nach vorn oder hinten bringen. „Fest“ schützt Position und Größe und verhindert das Löschen über die Auswahl. „Aus“ blendet das Element aus. |
| Aussehen übernehmen | „Format kopieren“ übernimmt Farbe, Datenbeschriftung, Zahlenformat und bedingte Farbe. Andere Elemente markieren und „Übertragen“ wählen. |
| Kopieren | Strg+D dupliziert die Auswahl. „Auf andere Seite kopieren“ legt sie mit den gleichen relativen Koordinaten auf einer schon vorhandenen Seite desselben Berichts ab. |
| Seite einrichten | Unter „Seitenmaße“ Breite und Höhe zwischen 240 und 8.192 Pixeln wählen. „Standard“ stellt das zuletzt gewählte Standardformat wieder her. |

Eine ausgeblendete Ebene bleibt in der lokalen Berichtsdatei. Ausblenden und Sperren sind Gestaltungshilfen. Sie vergeben keine Zugriffsrechte. Vor einer Weitergabe sind die enthaltenen Tabellen und Felder zu prüfen.

Unter **Farbpaletten** lassen sich sechs Farben bearbeiten und der Reihe nach auf die ungesperrten Visuals einer Seite oder des gesamten Berichts anwenden. Speichere eigene Paletten in einer neuen lokalen JSON-Datei. Eine Palette besteht aus genau sechs RGB-Tripeln mit ganzzahligen Werten zwischen 0 und 255.

~~~json
[[19,124,141],[47,117,207],[117,78,174],[218,138,39],[39,148,91],[188,75,92]]
~~~

Die Farben der Visuals, Gruppen, Seitengröße und Interaktionsoptionen bleiben im Bericht gespeichert. Auswahl, kopiertes Format, Raster und Hilfslinien sind Werkzeuge für die aktuelle Bearbeitungssitzung.

## Weitere Diagramme

Wähle unter **Erstellen → Weitere Diagramme** eine Ansicht. Danach zeigt die Schaltfläche den Namen der aktiven Ansicht. Klicke erneut darauf, um zu wechseln. Die Diagramme verwenden die aktuelle Filterauswahl und die Kennzahl je Kategorie.

| Ansicht | Eingabe und Interpretation |
| --- | --- |
| Histogramm | Häufigkeiten der aggregierten Kategorienwerte in gleich breiten Klassen. Die letzte Klasse schließt die Obergrenze ein. |
| Boxplot | Minimum, unteres Quartil, Median, oberes Quartil und Maximum der aggregierten Kategorienwerte. Die Quartile werden linear interpoliert. Die Endpunkte entsprechen den Extremwerten. |
| Heatmap | Eine Kachel pro Kategorie. Der Betrag bestimmt die Farbintensität, negative Werte erscheinen rot. |
| Pareto | Absteigende positive Beiträge und kumulierter Anteil an allen Beiträgen. Bei wenig Platz zeigt das Diagramm die führenden Kategorien und nennt die angezeigte Anzahl. |
| Radar | Drei bis 24 nichtnegative Kategorien. Der höchste Wert bestimmt den äußeren Radius. |
| Sparkline | Kompakte Linie in Anzeigereihenfolge mit bis zu 100.000 Punkten. |
| Kalender | Eine Datumsachse mit Tageswerten. Die Woche beginnt montags. Mit den Pfeilen wechselst du den Monat. |
| Blasen | Je Kategorie ein Kreis im Raster. Seine Fläche ist proportional zum Betrag der Kennzahl. |
| Kleine Vielfache | Kategorien in Zeilen und eine zweite Gruppierung in Spalten wählen. Jede Spaltengruppe erhält ein Diagramm mit gemeinsamer Werteskala. |
| Sankey | Eine Stufe von Quell- zu Zielkategorien mit nichtnegativen Gewichten. Bis zu 24 Gruppen je Seite. Ein Klick filtert nach der Quellkategorie. |
| Gantt | Aufgaben auf der Kategorieachse, numerischer Start- und Endwert in derselben Einheit, etwa Projekttage. Bei mehreren Zeilen je Aufgabe Minimum für Start und Maximum für Ende wählen. |

Bei Histogramm und Boxplot zeigt eine Kategorie jeweils einen aggregierten Messwert. Für die Verteilung einzelner Beobachtungen eine eindeutige Zeilenkennung als Kategorie verwenden. Die Auswahl einer Klasse oder eines Quartils setzt keinen Kategorienfilter.

Unter **Format** stehen Dezimalstellen, Euro, Dollar, Tausender, Millionen und zwei Prozentdarstellungen bereit. „% (×100)“ zeigt den Bruch 0,25 als 25 % an. „% (×1)“ übernimmt schon berechnete Prozentwerte. Die Darstellungsoptionen ändern den Zahlenwert im Modell nicht.

Unter **Rang und Linien** begrenzt Top N geeignete Darstellungen auf die N größten Werte. Bei Gleichstand zählt die aktuelle Reihenfolge. Null zeigt alle Werte. In einfachen Säulen-, Linien- und Flächendiagrammen lassen sich Referenzwert, Durchschnitt und linearer Trend einblenden. Der Trend nutzt die auf der aktuellen Diagrammseite gezeigten Werte als gleichmäßig aufeinanderfolgende Beobachtungen. Die Schätzung für den nächsten Punkt ist eine lineare Extrapolation ohne saisonale Korrektur oder Konfidenzintervall.

## Interaktionen und Präsentation

- **Filter** bietet bei „ist gleich“ und „ist ungleich“ eine Suche in den Originalwerten. Gib einen Suchbegriff ein und öffne „Werte suchen“. Die ersten 100 unterschiedlichen Treffer mit höchstens 4.096 Bytes pro Eintrag stehen zur Auswahl. Wähle den Wert und danach „Filter hinzufügen“.
- **Letzte Tage** schließt den heutigen Kalendertag nach der lokalen Windows-Uhr ein. Der Zeitraum darf 1 bis 36.600 Tage umfassen. Ungültige Datumsangaben und zukünftige Tage fallen heraus. Eine relative Abfrage wird bei der nächsten Ausführung aktualisiert.
- **Format → Interaktion** legt je Visual fest, ob ein Klick filtert, ob die Auswahl auf alle Seiten übertragen wird und welcher ergänzende Text im Tooltip steht. Die Synchronisierung wirkt auf denselben Feldfilter einschließlich der gleichen Zeitstufe. Vorhandene Auswahlwerte auf anderen Seiten werden ersetzt.
- Trage im Titel oder Textfeld `{page}` für den Seitennamen und `{filter}` für die ausgewählten Filterwerte ein.
- Wähle für eine Kategorie eine Detailseite. Im Entwurf öffnet Alt+Klick die Seite mit dem jeweiligen Kategorie- oder Zeitfilter. Ein Textfeld mit einer Zielseite dient als Navigationsschaltfläche. Im Viewer genügt ein normaler Klick.
- **Kennzahlen im Viewer wechseln** blendet bei geeigneten Visuals mit Modellkennzahlen ein Σ-Menü in der Präsentation ein. Es zeigt Kennzahlen derselben Tabelle. Zurücksetzen stellt die ursprünglichen Einstellungen wieder her. Der Viewer speichert diese Auswahl nicht.

Unter **Format → Filterziele** legst du für das ausgewählte Diagramm oder den Datenschnitt fest, welche anderen Visuals dieser Seite auf den nächsten Kategorienklick reagieren. So kann eine Karte weiterhin den Gesamtumsatz zeigen, während eine zweite den ausgewählten Ort auswertet. Eine geänderte Ebenenreihenfolge erhält diese Zuordnung. Beim Kopieren auf eine andere Seite richtest du die Ziele dort neu ein. Die Ausnahme gilt für die Auswahl des Quellvisuals. Manuell gesetzte Zusatzfilter und gesondert eingeschränkte Exportdaten bleiben wirksam. Diese Funktion dient dem Vergleich von Kennzahlen. Sie ist keine Zugriffskontrolle.

Die zusätzlichen Platzhalter `{table}`, `{axis}` und `{metric}` zeigen im eigenen Titel den Namen der Wertetabelle, das Kategorienfeld und den Wert beziehungsweise die verwendete Kennzahlformel. Im Tooltip kannst du den Text mit `{key}` und `{value}` gestalten. Ein Text ohne Platzhalter steht vor der regulären Beschriftung.

## Offline-Karte

1. Wähle die Karte und ordne numerische Längen- und Breitengrade zu. Die Karte verarbeitet bis zu 12.000 Koordinaten pro Darstellung. Die Werte müssen zwischen −180 und 180 beziehungsweise −90 und 90 liegen.
2. Unter **Format → Offline-Karte** stehen Welt, eingepasste Daten, Europa, Mitteleuropa, Nordamerika und Asien zur Auswahl. Die automatische Einpassung verwendet das kleinste umschließende Rechteck im normalen Längengradbereich mit Rand. Bei Punkten beidseits der Datumsgrenze kann es den ganzen Globus umfassen.
3. Zeige einzelne Punkte, die Punktdichte oder beide Ebenen an. Die Dichte zählt sichtbare Koordinaten je Rasterzelle. Ein Hinweis zeigt beim Überfahren die Anzahl. Die Zellen ändern sich mit dem Ausschnitt, der Visualgröße und dem Radius. Sie messen keine flächenbereinigte Bevölkerungsdichte.
4. Ein dunkler Hintergrund, der Radius sowie die Anzeige von Gradnetz und Küstenlinien sind unabhängig wählbar. Die eingebetteten, vereinfachten Natural-Earth-Küstenlinien funktionieren ohne Internet. Es gibt keine Straßensuche, Adressauflösung oder nachgeladenen Kartenkacheln.

## Was-wäre-wenn-Analyse

1. Importiere eine Tabelle mit der Spalte Umsatz und erstelle eine Kennzahlenkarte für deren Summe.
2. Wähle die Karte aus. Öffne **Layout und Ebenen → Was wäre, wenn …** und gib etwa −20 bis 20 in Fünferschritten an.
3. Klicke auf „Szenario anlegen“. InsightCraft legt eine eigenständige Parametertabelle, einen Datenschnitt und eine Modellkennzahl an. Der Vorgang lässt sich mit Strg+Z zurücknehmen.
4. Eine Ausgangssumme von 50 wird bei Auswahl von 20 zu 60. Bei −10 ergibt sie 45. Ein weiterer Klick auf den ausgewählten Wert stellt die Ausgangssumme wieder her.

Der Assistent unterstützt 2 bis 101 ganzzahlige Prozentwerte in gleich großen Schritten. Der Tabellenname muss frei sein. Die erzeugte Kennzahl nutzt SELECTEDVALUE und lässt sich im Modell bearbeiten. Die Quelldaten bleiben unverändert.

## Austauschgrenzen

Bewahre zum Weiterbearbeiten die Datei im InsightCraft-Format auf. Eigene Darstellungen und Interaktionen werden in der Desktop-Anwendung und im lokalen Viewer genutzt. Die HTML- und Power-BI-Ausgaben können sie als grundlegenden Diagrammtyp, Matrix oder Ergebnistabelle abbilden. Für fremde Programme sind die genaue Gestaltung, dynamische Kennzahlwahl und Interaktionen nicht garantiert. Bei einer Migration die Zahlen, Filter und Gestaltung kontrollieren. Für die sichtbare Gestaltung eignet sich der grafische Export über das Druckstudio.