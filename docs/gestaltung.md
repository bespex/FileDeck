# Gestaltung

Stand: 2026-11-30 · Status: abgestimmt

Angelehnt an CodeDeck (`../CodeDeck/docs/KONZEPT.md` 4.7) und das be spex kit (`../kit/themes`). Die
Regeln sind Anregungen, keine Übernahme: FileDeck ist ein Werkzeug für Dateien, kein Leitstand.

## Grundlage: be spex kit

- Farbthema und Stil kommen aus `@bespex/themes`: dieselbe Auswahl wie in den anderen be-spex-Apps,
  gespeichert von FileDeck selbst. Die Auswahl selbst ist `<sx-appearance>`.
- Komponenten verwenden nur Rollen (`var(--sx-…)`), niemals Farbwerte. Eigene Stufen heißen `--fd-*`.
- Genutzte Stilachsen: `shape`, `structure`, `density` (wichtig bei Dateilisten), `chrome` (Quellenleiste und
  Kopfzeilen als `.sx-chrome`), `effects` (gedämpft). `color` und `emphasis` erst, wenn sie gebraucht werden.
- **App-Farbe Sand (D13)** wie die Ordner von Mint-X-Sand: Akzent `#b38e37`, hell `#e0cea4`. Sie erscheint
  im Symbol, auf der Website und der App-Seite, nie im Schriftzug und nicht als Akzent der Oberfläche
  (den liefert das gewählte Farbthema).
- **Symbol (D23):** ein Papierschiff in der Form „Fläche“ der Arbeitsplatz-Apps: dunkle Fläche mit
  Lichtkante, Rumpf in Sand, Segel halb Sand, halb Orange mit Leuchten, darunter eine dezent dunklere
  Faltung. Eigene vereinfachte Fassung für 16 und 24 px und eine symbolische Fassung in
  `design/icon/`; die PNGs macht `tools/icons.sh`.

## Regeln

1. **Die Quellenleiste ist das Radar, das Deck ist die Bühne.** Die Quellenleiste (links) und die Transfer-Leiste (rechts)
   dürfen rufen: Statuspunkte, Badges, der warme Ton „braucht dich“. Das Deck bleibt ruhig. Es trennt nur
   durch Ton, Abstand und Schrift; es gibt keine farbigen Kästen und keine Rahmen in Zustandsfarbe. Das
   aktive Pane erkennt man an einem feinen Akzentstrich in seiner Pfadleiste, nicht an einem Rahmen.
2. **Farbe sagt was, überall gleich.**

   | Bedeutung | Rolle | Beispiele |
   |---|---|---|
   | neutral, Quelle, Bestand | `ink-2`/`ink-3` | Dateien, Größen, nicht verbundene Quelle |
   | dein Handeln | `accent` | Auswahl, Drop-Ziel, Hauptknopf |
   | braucht dich | `warn` (Amber) | Anmeldung nötig, Host-Key bestätigen, Konflikt |
   | bereit, fertig, neu | `ok` (Grün) | verbunden, Transfer fertig, neu gefundener Host |
   | läuft | `info` | Laden, Transfer läuft |
   | Fehler, verloren | `danger` (Rot) | Verbindung abgebrochen, CLI-Fehler |

   Farbe tragen nur Zeichen und kurze Wörter: ein Punkt vor der Quelle, ein farbiges Wort in der
   Transferzeile. Farbflächen gibt es höchstens einmal pro Bildschirm, für die Entscheidung
   (Konfliktdialog, Host-Key bestätigen).
3. **Auf einen Blick, dann auf Wunsch.** Eine Zeile zeigt das eine, was zählt, in fester Länge:
   Dateiname, Größe, Datum; Quelle mit Statuspunkt; Transfer mit Name, Balken, Rest. Pfade kürzen in der
   Mitte (`/srv/…/backups/2026`). Einzelheiten wie die vollständige Fehlermeldung, Rechte oder der
   genaue Ziel-Pfad stehen im Tooltip, in einer aufklappbaren Zeile oder im schwebenden Panel.
4. **Größen gehören dem Benutzer.** Quellenleiste, Panes und Transfer-Leiste lassen sich in der Breite ziehen;
   ein Doppelklick auf den Trenner setzt die Standardbreite zurück. Die Trenner sind haarfein und zeigen
   sich erst beim Überfahren. Die Transfer-Leiste klappt zu einer schmalen Leiste mit Symbol und Badge
   zusammen, nicht zu nichts. Beim Start ist sie immer eingeklappt; jede Nachricht darin (neuer Transfer,
   neuer Zustand eines Transfers, geänderte geöffnete Datei) klappt sie auf, wenn Platz ist (D20, D44).
   Klappt der Benutzer sie ein, bleibt sie es bis zur nächsten Nachricht. Aufteilung und Breiten werden gemerkt. Was bei schmalen Fenstern
   passiert, steht unter „Fenstergrößen“.
5. **Schwebend statt eingebaut**, wenn etwas selten gebraucht wird: Quelle anbinden, Diagnose einer
   Verbindung und Einstellungen öffnen sich als Panel über dem Deck, nicht als eigener Bildschirm.
6. **Ehrlich warten.** Jeder Ladezustand gehört zu einem Ort: ein dünner Balken unter der Pfadleiste
   des Panes, ein pulsierender Punkt an der Quelle. Es gibt nirgends einen globalen Spinner, und die
   alte Liste bleibt beim Nachladen stehen (abgeblendet), statt zu verschwinden. Dauert etwas länger als
   etwa 2 s, kommt ein Satz dazu, was gerade passiert („Verbinde mit storage … (Port 23)“), mit der
   Zahl der bisher gelesenen Einträge, der vergangenen Zeit und einem Abbrechen. Nach 10 s steht
   zusätzlich, dass der Server langsam antwortet (Cloud-Dienste drosseln Anfragen), damit es nicht wie
   ein Hänger der App aussieht. Die Zeilen darunter sind abgeblendet, dieser Hinweis nicht (D32).
   Holt FileDeck eine einzelne Datei, um mit ihr zu arbeiten (Öffnen mit, D16), zeigt ihre Zeile das:
   Das Symbol wird zu einem leise pulsierenden Pfeil nach unten, und unter der Zeile wandert ein feiner
   Lichtstreifen in der Farbe für „läuft“; ist die Größe bekannt, wächst stattdessen ein Balken mit dem
   Fortschritt. Erst nach 0,25 s, damit Lokales nicht flackert; bei reduzierter Bewegung ein ruhender
   Streifen. Dauert es länger als etwa eine Sekunde, steht unter der Pfadleiste „Lade … herunter ·
   3,2 MB von 10 MB“ mit Abbrechen (D32). Danach heißt es 1,5 s „Öffne … “, weil das Programm einen
   Moment braucht, bis es erscheint.
7. **Fachsprache, wo es zählt.** Nur die Arbeitsfläche heißt „Deck“. Für Transfers,
   Fehler, Pfade und Rechte gelten die technischen Begriffe, und Fehlermeldungen nennen Ursache und
   nächsten Schritt („Server bietet nur Passwort-Anmeldung an. Schlüssel einrichten …“).

## Aufbau des Fensters

```
┌────────────────┬─ Deck ────────────────────────────────────┬ Transfers ┐
│ ▣ FileDeck  ⚙  │ ▸ home / projekte / filedeck    [≡][⫼]    │ 2 laufen  │
│ ───────────────│ ───────────────────────────────────────── │ ───────── │
│ LOKAL  2       │ Name                 Größe   Geändert     │ bild.raw  │
│ ● Home         │ docs/                    —   heute 16:57  │ ▓▓▓░ 62 % │
│ ● Dokumente    │ ROADMAP.md           6 KB   heute 17:20   │ ssh → pd  │
│ SERVER  2      │ …                                         │           │
│ ▌● hetzner-box │                                           │           │
│ ▌  u1@host:23  │                                           │           │
│ ● build-01     │                                           │           │
│   Nicht erreichb.                                          │           │
│ CLOUD  2       │                                           │           │
│ ● Proton Drive │                                           │           │
│ + Anbinden     │                                           │           │
└────────────────┴───────────────────────────────────────────┴───────────┘
```

**Kopfzeile der Quellenleiste (D34), wie in CodeDeck:** 44 px hoch, links das App-Symbol und der Name, rechts die
Schnelleinstellungen (Regler-Symbol, D49) und das Zahnrad (Einstellungen). In der schmalen Leiste bleibt das Symbol,
Regler und Zahnrad stehen dann unten. Die Schnelleinstellungen haben den Schalter „Ausgeblendete anzeigen (n)“:
ausgeblendete Quellen und Ziele erscheinen dann schwächer (60 % Deckkraft) an ihrem Platz.

Die Quellenleiste hat Zwischenüberschriften in Kapitälchen statt Karten, dahinter die Zahl der Quellen. Unten
steht immer „+ Quelle anbinden“. Neu erkannte Quellen erscheinen mit grünem „neu“ und bleiben dort, bis man sie
übernimmt oder ausblendet. Die Leiste soll ohne Rollen auskommen (D49): Zeilen sind knapp (4 px oben und unten),
Ziele haben nur eine Zeile (wo sie liegen, steht im Tooltip); eine zweite Zeile haben nur Quellen, deren Zustand
oder Adresse etwas sagt.

**Zweite Zeile einer Quelle (D34):** Bei Servern `benutzer@host:port` (Port nur, wenn er nicht 22 ist), bei
rclone der Dienst („Google Drive“). Stimmt etwas nicht, steht dort stattdessen der Zustand in seiner Farbe:
„Anmeldung nötig“ (Warnung), „Nicht erreichbar“ (Fehler), „Verbinde …“ (läuft). Lokale Quellen und Proton Drive
haben keine zweite Zeile.

**Welche Quelle ist offen (D34, D41):** Jede offene Quelle trägt denselben getönten Grund. Rechtsbündig steht
je Pane eine Zahl im Kreis: 1 für das linke, 2 für das rechte Pane, bei derselben Quelle in beiden Panes beide.
Die Zahl des aktiven Panes ist in der Akzentfarbe gefüllt, die andere nur umrandet. Der Akzent heißt „hier bin
ich“; „läuft“ bleibt `info` (Regel 2). In der schmalen Leiste bleibt nur der Grund.

**Deck-Leiste (D25):** eine schmale senkrechte Leiste im Ton der Quellenleiste, bei einem Pane rechts davon, bei
zweien dazwischen. Sie trägt, was beide Panes betrifft: oben auf Höhe der Pfadleiste ein/zwei Panes (F9),
auf Höhe der Spaltenköpfe Tauschen (Strg+U), darunter nach einem Strich versteckte Dateien (Strg+H, für
beide Panes gleich). Ihr freier Platz ist ein Griff: Ziehen verschiebt die Teilung (Doppelklick: hälftig),
bei einem Pane zieht es ab 40 px ein zweites heraus. Jedes Pane behält in seiner Pfadleiste nur, was es
allein betrifft: links vor dem Namen der Quelle das Schloss (D27), rechts neuer Ordner, neue Datei, Strich,
neu laden.

**Schnelleinstellungen und Belegung (D46):** Im Kopf der Symbolspalte (links neben „Name“) öffnet ein Knopf
die Schnelleinstellungen des Panes; als Erstes der Schalter „Belegung“ (Haken, wenn an). Mit ihm liegt
hinter jedem Dateinamen ein Balken, linear zur größten Datei im Ordner, und die Liste sortiert sich nach
Größe absteigend. Ordner haben keinen Balken (ihre Größe kennt nur die Ordnerstatistik). Die Ansicht wird je
Pane gemerkt. In der Größenspalte stehen Zahl und Einheit getrennt, die Einheiten bündig untereinander;
B und KB blass, MB normal, GB und TB kräftig. Der Tooltip nennt die genaue Bytezahl.

**Warten auf eine Quelle (D47):** Ein anderer Ordner zeigt sofort seinen Pfad; kommt nach 150 ms noch nichts,
weicht die alte Liste einer Zeile „Lade …“ (ab 2 s mit Zahl und Zeit, D32). Ein neuer oder umbenannter Name
steht sofort in seiner Zeile, mit Kreisel, bis die Quelle geantwortet hat; danach ist er ausgewählt, ohne
auf das neue Listing zu warten. Ein Fehler öffnet das Feld wieder, mit dem Hinweis darunter.

**Tiefe (D26):** Die Panes liegen auf einem Grund im Ton der Quellenleiste. Wie, bestimmt die Stilachse
„structure“: eingesunken (`surfaces`, Vorgabe), erhaben (`depth`) oder flach mit Haarlinien (`lines`).

## Fenstergrößen (entschieden, D15)

Mindestgröße des Fensters: 640 × 420 px. Darunter lässt es sich nicht verkleinern.

| Bereich | Mindestbreite | Standardbreite |
|---|---|---|
| Quellenleiste offen / als Symbolleiste | 180 px / 48 px | 240 px |
| Pane | 320 px | Rest, bei zwei Panes hälftig (Teilung an der Deck-Leiste ziehbar) |
| Deck-Leiste | 36 px | 36 px |
| Transfer-Leiste offen / schmal | 260 px / 40 px | 320 px |

Wird das Fenster schmaler, gibt FileDeck in dieser Reihenfolge Platz ab. Jede Stufe greift erst, wenn
die Mindestbreiten sonst unterschritten würden:

1. **Transfer-Leiste wird schmal** (Symbol und Badge). Aufgeklappt legt sie sich als Panel über das Deck,
   statt es zu verdrängen, und schließt mit Esc.
2. **Quellenleiste wird zur Symbolleiste** (Symbol der Quelle, Statuspunkt; Name im Tooltip). Aufgeklappt
   ebenfalls als Panel über dem Deck.
3. **Spalten der Dateiliste fallen weg:** unter 420 px Pane-Breite das Datum, unter 340 px die Größe. Der
   Name bleibt immer; das Weggefallene steht im Tooltip der Zeile.
4. **Zwei Panes werden zu Reitern:** Passen zwei Panes nicht mehr nebeneinander, zeigt das Deck eines und
   darüber zwei Reiter mit Quelle und Ordnername. Tab oder Klick wechselt. Drag & Drop geht auf den Reiter
   des anderen Panes; Verweilen darauf schaltet um. Wird das Fenster wieder breit, stehen beide Panes
   wieder nebeneinander.

Was man in einer Stufe selbst auf- oder zuklappt, gilt, bis das Fenster wieder breit genug ist (wie bei
CodeDeck). In der Höhe scrollen Quellenleiste, Liste und Warteschlange jeweils für sich; Pfadleiste,
Spaltenköpfe und Kopf der Transfer-Leiste bleiben stehen.

Ein langer Pfad faltet seine mittleren Ordner hinter „…“ (ein Klick listet sie); der erste Ordner und
der, in dem man ist, bleiben lesbar. Erst wenn nichts mehr zu falten ist, wird der letzte gekürzt.
Rechtsklick auf die Pfadleiste oder eine Zeile: „Pfad kopieren“.

Beim nächsten Start kommt die Ansicht wieder: ein oder zwei Panes, Teilung, aktives Pane, versteckte
Dateien, je Pane Quelle, Ordner und Sortierung (`view` in `ui.json`). Gibt es die Quelle nicht mehr,
bleibt das Pane leer; ist sie nur nicht erreichbar, zeigt es den Fehler mit „Erneut versuchen“; fehlt
nur der Ordner, öffnet es den Startordner der Quelle.

## Drag & Drop

- Ziehen kopiert, **mit Shift verschiebt** es. Während des Ziehens zeigt eine kleine Marke am Zeiger, was
  passiert: „Kopieren nach …“ oder „Verschieben nach …“.
- Innerhalb derselben Quelle wird serverseitig verschoben oder kopiert, ohne Umweg über die Platte.
- **Andere Programme (M9, D45):** Dateien aus Nemo o. Ä. lassen sich auf jedes Pane, jeden Ordner darin
  und jede Quelle ziehen, mit derselben Marke; Shift verschiebt. Hinaus lassen sich nur Einträge lokaler
  Quellen ziehen; ob kopiert oder verschoben wird, entscheidet dann das Zielprogramm wie bei eigenen
  Ziehvorgängen (Nemo: gleiche Platte verschiebt, Strg kopiert). Strg+C/Strg+X/Strg+V tauschen ebenso mit
  anderen Programmen aus: Lokales kommt mit Pfaden in die Zwischenablage, Entferntes kann nur FileDeck einfügen.
- Alles, was Ziehen kann, geht auch per Tastatur (siehe „Tastatur“).

### Quelle auf ein Pane ziehen (entschieden, D40)

Eine Quelle aus der Quellenleiste lässt sich auf ein Pane ziehen und öffnet dort. Während des Ziehens zeigen
gestrichelte Flächen, wo sie landet: bei zwei Panes je Pane, bei einem Pane „Links öffnen“ und „Rechts öffnen“
(die rechte Hälfte lässt das zweite Pane erscheinen). Danach bietet der Hinweis am Fuß des Panes „Rückgängig“.

### Ziele (entschieden, D48)

Ein Ordner, in den man immer wieder Dateien legt, wird mit „Als Ziel merken“ (Kontextmenü eines Ordners oder der
Pfadleiste) ein Ziel. Ziele stehen oben in der Quellenleiste als eigene Gruppe „Ziele“ mit Flagge, Name und der
Namen in einer Zeile („Quelle: Pfad“ im Tooltip); der Punkt rechts ist der Zustand ihrer Quelle. Ein Ziel lässt sich
ausblenden (Kontextmenü „Ausblenden“): dann fehlt es auch in den Menüs, bis „Ausgeblendete anzeigen“. Ein Drop darauf geht genau in diesen Ordner,
Doppelklick öffnet ihn links, Mittelklick rechts. Im Kontextmenü einer Auswahl werden „Kopieren nach …“ und
„Verschieben nach …“ zu Untermenüs mit den Zielen und zuletzt „Anderer Ordner …“; ein Ziel ist ausgegraut, wo die
Auswahl schon liegt oder seine Quelle fehlt. Im Dialog Shift+F5/F6 stehen die Ziele oben, die Ziffern 1–9 wählen
sie. Ziel-Ordner tragen in der Liste hinter dem Namen und in der Pfadleiste eine kleine Flagge in der Akzentfarbe;
die in der Pfadleiste nimmt das Ziel per Klick wieder weg.

### Drop auf die Quellenleiste (entschieden, D4)

Eine Quelle in der Quellenleiste ist kein Ordner, sondern ein ganzer Speicher. Ein Drop darauf braucht deshalb ein
Zielverzeichnis, das man in dem Moment nicht sieht. Vorschlag:

1. **Drop direkt auf die Quelle** → in den **zuletzt geöffneten Ordner dieser Quelle**, sonst in ihren
   Startordner (Home, `/my-files`). Das Ziel steht während des Ziehens in der Marke am Zeiger
   („Kopieren nach hetzner-box: /backups/2026“), damit es keine Überraschung gibt.
2. **Verweilen auf der Quelle (ca. 0,7 s)** → ein kleines Aufklapp-Menü mit Startordner und den
   letzten 3–5 Ordnern dieser Quelle; der Drop geht auf den gewählten Ordner.
3. Ist die Quelle nicht verbunden, startet der Drop die Verbindung. Der Transfer wartet in der
   Warteschlange, bis sie steht.

## Tastatur (entschieden, D35; ersetzt D14)

Ziel: Jede Funktion ist ohne Maus erreichbar, auch Transfers. Kürzel folgen den Gewohnheiten von
Zwei-Fenster-Dateimanagern und von GNOME.

| Zweck | Taste |
|---|---|
| Bereich: Quellenleiste (Fokus auf die offene Quelle, dann Pfeiltasten, Enter und F2 zum Umbenennen), linkes Pane, rechtes Pane, Transfers (Fokus auf den ersten Job: Pfeiltasten, Entf, R) | Strg+0, Strg+1, Strg+2 (nur wenn sichtbar), Strg+3; Strg+Tab / Strg+Shift+Tab im Kreis; Tab wechselt zwischen den Panes |
| In der Liste bewegen, eine Ebene hoch | Pfeiltasten, Pos1/Ende, Rücktaste |
| Auswählen | Shift+Pfeil (Bereich), Strg+Leertaste (einzeln umschalten), Strg+A (alle) |
| Pfadleiste bearbeiten | Strg+L |
| **Anzeigen** (Ordner: hineingehen) | Enter, F3, Doppelklick: Programm für Anzeigen, je Dateiart wählbar |
| **Bearbeiten** | F4, Mittelklick: Programm für Bearbeiten, je Dateiart wählbar |
| **Kopieren / Verschieben ins andere Pane** | F5 / F6 |
| **Kopieren nach … / Verschieben nach …** | Shift+F5 / Shift+F6 (auch Strg+Shift+C / Strg+Shift+X): Zielwahl mit Quellen und ihren letzten Ordnern, dieselbe Liste wie beim Verweilen auf der Quellenleiste (D4); Ordner per Pfeiltasten, Enter bestätigt |
| Zwischenablage | Strg+C / Strg+X, dann Strg+V im Ziel-Pane oder auf einer Quelle in der Quellenleiste (in deren zuletzt geöffneten Ordner, wie D4) |
| Umbenennen, Ordner anlegen, Neu (Menü: Ordner, leere Datei), Löschen | F2, F7, Strg+N, Entf (Papierkorb, wo es einen gibt; D8), Shift+Entf (endgültig, mit Bestätigung) |
| Zweites Pane ein/aus, Panes tauschen | F9, Strg+U |
| Versteckte Dateien (beide Panes) | Strg+H |
| Quelle öffnen | in der Quellenleiste Enter oder Doppelklick (links), Strg+Enter oder Mittelklick (rechts); ein Klick wählt nur aus; Quelle auf ein Pane ziehen (D40) |
| Öffnen einer Quelle rückgängig | Strg+Z, solange der Hinweis „… geöffnet · Rückgängig“ zu sehen ist (D40) |
| Transfers | im Bereich Transfers: Pfeiltasten, Entf bricht ab, R wiederholt |
| Web-Inspektor (nur Entwicklungsbuild) | F12 |
| Dialoge | Enter bestätigt die Vorgabe, Esc bricht ab; im Konfliktdialog unterstrichene Buchstaben (Ü, S, B) und „für alle“ mit Leertaste |

**Tastenzeile (D35):** unter dem Deck eine Zeile mit den wichtigsten Tasten (F2 bis F9, Entf); mit Shift oder Strg
zeigt sie die Varianten, jede Taste ist auch ein Knopf. Sie lässt sich in den Einstellungen abschalten und fehlt
in Fenstern unter 520 px Höhe; was nicht in die Zeile passt, entfällt ganz.

Vor dem Start zeigt jede Tastatur-Aktion dieselbe Zielangabe wie die Marke beim Ziehen („Kopieren nach
hetzner-box: /backups/2026“). Bei F5/F6 und Shift+F5/F6 erscheint sie als kurze Bestätigung, die Enter auslöst.
Fokus ist immer sichtbar: Fokusring in der Akzentfarbe, das aktive Pane mit Akzentstrich.
