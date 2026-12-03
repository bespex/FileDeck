# Notizen

Erkenntnisse beim Bauen, neueste oben. Eine Zeile je Eintrag.

## 2026-12-03

- Transfer-Leiste (D44): offen/zu wird nicht mehr aus ui.json übernommen, nur die Breite; „Nachricht“ ist ein neuer Job oder ein neuer `state.state`, nicht jeder `job_updated` (der kommt auch für Fortschritt). Ablage aus Nemo (M9): wry 0.58 meldet unter Linux nur GTK-Ablagen mit `text/uri-list` (info 2) an Tauri und lässt sonst WebKit ablegen; `dragDropEnabled: true` sollte das Ziehen innerhalb von FileDeck also nicht stören (noch prüfen).
- M9: Tauris Drop-Handler gibt `true` zurück; wry ruft dann `drop_finish` und WebKit sieht kein `drop`. Da eigene lokale Einträge `text/uri-list` mitnehmen (für Nemo), kommt auch ihr Ablegen nur über Tauri, und `dragend` kann vor Tauris Ereignis feuern: die vorgemerkte Ablage merkt sich deshalb, was gezogen wurde. Die Ablagezonen müssen auch fremde Ziehvorgänge (`Files`) im `dragover` annehmen, sonst bricht GTK das Ablegen ab, bevor Tauri es sieht. WebKit verbirgt Dateipfade in `getData` absichtlich, darum der Weg über Tauri. Zwischenablage: WebKit schreibt nur Text, Dateien über `gtk::Clipboard` im Haupt-Thread (`run_on_main_thread` + oneshot mit 3 s Zeitlimit).
- D47: Ein umbenannter oder neuer Eintrag kommt sofort in `entries` (`makeFolder` liefert den `FileEntry`, beim Umbenennen wird der alte umgeschrieben); das spätere `dir_changed` bestätigt ihn nur. Das Feld darf beim Warten nicht auf `blur` schließen, sonst bricht es die Rückmeldung ab. Die Vorschau lässt entfernte Quellen beim Anlegen und Umbenennen 0,9 s warten (`mockLatency`), damit man das sieht.
- Ziele (D48): Der Transfer zu einer Quelle ohne offenes Pane lief schon (Ablegen auf die Quellenleiste); neu sind nur Speicherung, Menüs und Gruppe. Ziele haben einen eigenen `watch`-Kanal neben der Quellenliste, damit ein neues Ziel nicht als geänderte Quelle gilt. Symbole oder Haken in einem Menü rücken alle Einträge ein: im großen Kontextmenü deshalb Texte statt Schalter.

## 2026-12-01 (M6c)

- Wettlauf bei kleinen Uploads: rclone ist fertig, bevor `job/stop` ankommt. Ein abgebrochener Upload löscht deshalb die neue Zieldatei wieder (nicht beim Überschreiben).
- Google Drive (echt): rclone listet Google-Docs mit dem MIME-Typ des Exports (`…openxmlformats…`) und Größe −1, nicht als `vnd.google-apps.*`; Erkennung deshalb über die Größe. Gleiche Namen im selben Ordner kommen mit gleichem `Path`, aber eigener `ID`.
- rclone rcd auf Unix-Socket mit `--rc-no-auth`: kein Port, Schutz über den 0700-Ordner. HTTP/1.0 statt 1.1, damit Go die Antwort nicht chunked schickt; dann reicht „bis EOF lesen“.
- Das lokale Backend von rclone kann auf dem Server verschieben (`Move`, `DirMove`), aber nicht kopieren (`Copy` fehlt in `fsinfo`): Kopien laufen dort über die Brücke.
- Auf diesem Rechner ist das Remote `GDRIVE:` (Typ drive) abgelaufen (`invalid_grant`); FileDeck meldet `AuthRequired` nach 0,2 s mit `rclone config reconnect GDRIVE:` (`examples/rclone_read.rs`).
- Läuft `./run.sh`, sperrt dessen Vite (Port 1430) einen zweiten Vite für die Vorschau: `--bypass-lock` anhängen.

## 2026-12-01 (M6b)

- Absturz bei jedem Kopieren/Verschieben: synchrone Tauri-Befehle (`transfer`, `retry_job`) laufen auf dem Haupt-Thread ohne Tokio-Laufzeit, `tokio::spawn` darin panikt, `panic = "abort"` beendet die App. Die Engine bekommt jetzt die Laufzeit (`Engine::new(…, runtime, …)`) und startet Jobs dort; Test `submit_and_retry_from_a_thread_without_a_runtime`. Die Tests liefen alle in `#[tokio::test]` und konnten es nicht sehen.
- Neue Datei: `create_file` lädt standardmäßig eine leere Temp-Datei mit `Conflict::Fail` hoch (SFTP, Proton); ob das echte Proton-CLI 0-Byte-Dateien annimmt, ist noch nicht gegen das Konto geprüft.
- Ordnerstatistik läuft für jede Quelle über `list` (kein `du`/`find`): gleich für lokal, SFTP und Proton; auf Proton ist jeder Ordner ein CLI-Aufruf, deshalb Fortschritt und „Anhalten“. Links werden nie verfolgt, „nach außen“ wird am Text des Ziels entschieden (`..` aufgelöst).
- „Terminal hier“ bei SSH: das Skript für den Server läuft über `exec sh -c '…'`, damit es auch mit fish als Login-Shell geht; getestet mit nachgebautem tmux und Login-Shell (`server_ops::tests`).
- `x-terminal-emulator` ist hier Debians `gnome-terminal.wrapper`: versteht nur xterm-Optionen und verwirft den Rest still (auch `--` samt ssh-Befehl → leeres lokales Terminal). `terminal::resolve` startet deshalb das bekannte Terminal hinter dem Link direkt, sonst den Link mit `-e`.
- `tools/i18n-check.mjs` prüfte die Hinweise aus `src-tauri/src` nicht mit; ergänzt.

## 2026-11-30 (M5, M6)

- Öffnen einer entfernten Datei (Rückmeldung Nutzer): Die Zeile zeigt das Herunterladen (pulsierender Pfeil statt Symbol, wandernder Streifen unten, Tooltip). `busyStore` in `state/deck.ts`, Stil `.fd-fetch-*` in `index.css`.

- Themes (Rückmeldung Nutzer): Tailwinds Farben werden an `:root` festgelegt und folgten deshalb den in `.sx-chrome` umgebogenen Rollen des Kits nicht (Stil „Kontrastiert“: helle Quellenleiste mit heller Schrift). Jetzt wird die Zuordnung in `.sx-chrome` neu erklärt, Statusfarben werden zur Schrift der Zone hin gemischt. Die Seitenleisten folgen der Gliederung (`--sx-surface`, `--sx-shadow-1`), schwebende Elemente `--sx-shadow-2`, die Zeilenhöhe der Dichte (`--sx-row`).
- Icon: ImageMagick zeichnet SVG-Verläufe falsch; `tools/icons.sh` lässt Chromium zeichnen und ImageMagick nur verkleinern.

- Zeilenmarkierung (Rückmeldung Nutzer): Der orange Rahmen um die Tastatur-Zeile doppelte die Akzentlinie des aktiven Panes. Jetzt nur, solange das Pane den Fokus hat und die Zeile nicht ausgewählt ist, und in der Rolle `line-strong` statt Orange.

- Engine-Tests: Wiederholen nach Abbruch fragte nach dem Zielordner, den der Job selbst angelegt hatte; und die Zähler liefen im zweiten Lauf weiter. Beides behoben (eigene Ordner gelten als „hineinschreiben“, jeder Lauf zählt neu).
- Docker-Prüfung M5: lokal → SFTP direkt, SFTP → Proton über die Brücke (danach leer), Verschieben auf dem Server als Rename, SFTP → lokal mit `sha256sum`-Vergleich vor dem Löschen.
- Tauris eigene Datei-Drops (`dragDropEnabled`) sind aus, sonst kommt HTML5-Drag-&-Drop im Webview nicht an. Dateien aus dem System hineinziehen gibt es in v0.1 nicht.
- Ablegen auf der Quellenleiste: Der Zielordner wird asynchron ermittelt; was gezogen wird, muss beim Drop selbst festgehalten werden, weil `dragend` sofort danach kommt.
- Dialoge: Der Fokus ging auf den ersten Knopf („Abbrechen“) statt auf die Vorgabe; Enter wird jetzt ausdrücklich behandelt (D14).
- 50.000 Einträge: Jedes Paket beim Laden sortierte die ganze Liste neu (Ausreißer 83 ms); jetzt höchstens alle 150 ms ein Update. Laden 0,75 s, Scrollen Median 15,5 ms, schlechtester 28 ms pro Bild (Chromium ohne GPU, `tools/shot.mjs`).
- Konfliktdialog: Im Deutschen beginnen „Überschreiben“ und „Überspringen“ beide mit Ü; die Tasten sind je Sprache fest (Ü/S/B, O/S/K).
- Echte App (`xdotool`, nur das eigene Fenster fotografiert): Quellenleiste mit allen echten Quellen, ein eigener Server per Agent, Proton Drive daneben. Dabei lief eine Release-Instanz des Nutzers; Tests beenden nur ihre eigene Instanz.
- „neu“ galt vor dem Willkommensfenster für alles, auch Geöffnetes; jetzt verliert eine Quelle ihr „neu“ beim ersten Öffnen.

## 2026-11-30 (M4)

- Lesend gegen das echte Konto: angemeldet erkannt (erster Aufruf 2,2 s), `/my-files` mit 10 Einträgen in 0,5 s, Proton-Dokument erkannt, echte Größe schon in der Liste (`examples/proton_read.rs`). Nicht geprüft: Login und der Wortlaut von „nicht angemeldet“ (dafür müsste die Sitzung abgemeldet werden).
- Annahme korrigiert: `fs list` hat für normale Dateien `claimedSize`; nur Proton-Dokumente nicht (die erste Stichprobe war zufällig ein Dokument).
- `fs delete` löscht nur Einträge im Papierkorb, und dort findet es sie nur über den Namen (`/trash/<uid>` ergibt „Trashed node not found“); die UID nur bei unlesbarem oder doppeltem Namen. Am echten Konto bestätigt: `examples/proton_roundtrip.rs -- --yes` läuft komplett grün (Upload mit Umlauten, Konflikte, Umbenennen, Kopieren/Verschieben auf dem Server, 5 MB zurück und gleich, Papierkorb, endgültig löschen).
- Die Vertragssuite bricht den Upload jetzt beim ersten Fortschrittsaufruf ab (vorher bei mehr als 0 Bytes): Proton meldet beim Upload nur Beginn und Ende.
- Tests, die ein Startskript schreiben, während ein paralleler Test einen Prozess startet, scheitern zufällig mit „Text file busy“; das nachgebaute CLI wird deshalb per Symlink je Test aufgerufen und nimmt dessen Ordner.

## 2026-11-30 (M3)

- Erkannt auf diesem Rechner: 5 Hosts (die sechste `Host`-Zeile der ssh-config ist ein Wildcard-Block), 6 XDG-Ordner, 2 Lesezeichen; 4 Hosts erreichbar, einer nicht (ausgeschaltet); Agent mit 6 Schlüsseln, alle Hosts in known_hosts (`examples/discover.rs`).
- Ein Host-Block am Ende der ssh-config verliert gegen ein früheres `Host *` (erster Wert gilt); deshalb kommt er vor den ersten Sammelblock und OpenSSH prüft das Ergebnis (`ssh -F <datei> -G <name>`).
- Ein fehlendes SFTP-Subsystem zeigt sich sonst erst als Zeitüberschreitung der ersten SFTP-Anfrage (10 s); `open_sftp` wartet auf das Ja/Nein des Servers zum Subsystem.
- Ein abgelehnter Host-Key ist jetzt `HostKeyUnknown` (vorher `Cancelled`): so trennt die Diagnose Host-Key und Anmeldung; die Quellenleiste zeigt beides als „nicht verbunden“, nicht als Fehler.
- `/proc/self/mountinfo` lässt sich nicht mit inotify beobachten; Laufwerke werden alle 5 s verglichen.
- `github.com` und `bitbucket.org` stehen in der ssh-config, bieten aber nur Git, kein SFTP (entschieden: D17).

## 2026-11-30 (M1, M2)

- `pnpm` ist auf diesem Rechner eine kaputte corepack-Installation (`pnpm.cjs` fehlt im Cache); wie CodeDeck `npm`. TypeScript auf `~6.0.3` festgehalten wie CodeDeck (npm bot 7 an).
- Hosts löst `ssh -G <host>` auf statt eines eigenen Parsers: gleiche Lesart wie das Terminal. Der Parser für die Host-Liste (M3) braucht dann nur die Namen, nicht die Werte.
- russhs `known_hosts`-Leser gibt beim ersten unlesbaren Schlüssel auf; deshalb eigener Leser in `known_hosts.rs` (hmac/sha1 für gehashte Namen).
- `copy-data` gibt es in russh-sftp nur über `RawSftpSession.extended`; die normale `SftpSession` zeigt ihre Erweiterungen nicht. Eine zweite, rohe Sitzung je Kopie fragt die Erweiterung ab.
- OpenSSH liest `SSH_FXP_SYMLINK` mit vertauschten Pfaden; russh-sftp folgt dem Entwurf. Deshalb `symlink(ziel, link)` in `server_ops.rs`.
- OpenSSH beantwortet `mkdir` und `rename` auf einen belegten Namen nur mit „Failure“; der Provider prüft vorher bzw. danach, ob es den Namen gibt, und meldet `AlreadyExists`.
- Asynchrone Closures (`AsyncFn`) sind in `async_trait`-Methoden nicht `Send`; das einmalige Wiederholen beim Lesen ist deshalb ein Makro (`reading!`).
- Bei `ForceCommand internal-sftp` (Storage Box) wartet ein `exec` auf SFTP-Pakete; stdin sofort schließen (`eof`), dann endet es und der Fehler kommt statt eines Hängers.
- Mit dem Stil „Ruhig“ ist die Chrome-Achse flach: Quellenleiste und Deck haben denselben Ton, getrennt nur durch die Haarlinie. So gewollt vom Kit; deutlicher mit „Werkzeug“ oder „Bühne“.
- Echter Test gegen einen eigenen Host über ssh-config und Agent: verbunden in 0,3 s, ohne Rückfrage (`examples/list_host.rs`).
- Umbenennung (D31): Beim Ersetzen von „quai“ zuerst die Testumgebung (`tools/sftp-test*`, `tests/sftp.rs`: Benutzer `fdtest`, Container `filedeck-*`) umstellen, sonst wird der Testbenutzer `quai` zu `sources`; danach `./tools/sftp-test.sh` laufen lassen, die Docker-Tests sind die einzigen, die das bemerken.
- Warten (D32): Der abgedunkelte Container verdeckte auch den Hinweis zum langsamen Laden; abgeblendet werden jetzt nur die Zeilen. Der Download für „Öffnen mit“ meldet nach jedem Block, das Fenster bekommt höchstens alle 120 ms einen Stand.
- Quellenleiste (D34): Die Kopfzeile ist 44 px hoch und liegt damit etwa auf der Höhe der Pfadleiste (40 px plus Rand des Panes); bei der Stilachse „lines“ ohne Abstand stimmt es genau, bei „surfaces“ sind es wenige Pixel Unterschied.
- Commander-Bedienung (D35): Die Tastenzeile ruft denselben `onKey` wie die Tastatur auf (kein zweiter Weg); die Knöpfe behalten den Fokus (`mousedown` verhindert). Überschreiben in Proton: `create-new-revision` nur für Dateien, ein Ordner im Weg braucht weiter `replace`. Eine geänderte, noch nicht hochgeladene Kopie wird beim erneuten Öffnen nicht überschrieben.
- WebKitGTK meldet beim Loslassen von Shift/Strg das Modifier-Flag noch als gedrückt (`keyup`): Zustand aus `e.key` ableiten (Tastenzeile, ähnlich DragLabel). Eine Klasse von Tailwind (`outline-none`) verliert gegen eine ungeschichtete CSS-Regel wie `:focus-visible`; der Ring der Pane-Liste wird deshalb in `index.css` abgeschaltet. Proton: Der Papierkorb findet Knoten nur über den Namen; vor dem endgültigen Löschen bekommt der Knoten einen eigenen Namen, sonst scheitert es bei gleichnamigen Einträgen im Papierkorb.
- Assistent (M7): Die Texte des Terminal-Laufs (D37) kommen übersetzt aus der Oberfläche und werden im Skript mit `quote` für `sh` geschützt; ein Test lässt das Skript mit nachgebauten `ssh-keygen`/`ssh-copy-id`/`ssh-add` laufen und prüft die Statusdatei. Ein schwebendes Panel braucht `items-start`, sonst streckt Flexbox es auf die volle Höhe. Ein neuer Abschnitt im Panel (Schlüssel, Speichern) scrollt beim Erscheinen in den Blick.
- Quellen umbenennen (nicht Home und XDG-Standardordner, deren Name kommt vom System): Der Name steht als `name` im Override von sources.toml, leer (`null`) gibt den eigenen Name zurück. Beim Bearbeiten ist die Zeile kein `<button>`, weil ein Eingabefeld darin Tasten und Klicks falsch bekommt. Name und Ausblenden lassen die Verbindung stehen, nur Shell und Startordner bauen den Provider neu.
- rclone: `job/stop` antwortet, bevor der Job endet; die `.partial`-Datei ist erst danach weg. `Rcd::job` wartet nach dem Stopp bis zu 3 s auf `finished` (sonst wackelt der Vertragstest „left behind“).
- D40: Eine gezogene Quelle trägt einen eigenen Typ (`SOURCE_DRAG_TYPE`), damit Panes sie nicht für Dateien halten; die Ablagezonen hängen an `sourceDragStore`, weil `dataTransfer` beim Überfahren nicht lesbar ist. WebKit fokussiert Knöpfe beim Klick nicht von selbst: die Quellenzeile ruft `focus()` selbst auf.
- Mittelklick unter Linux fügt die Primary Selection ein und löst ein `paste`-Ereignis aus: Die Quellenleiste nimmt Einfügen nur an, wenn kurz vorher Strg+V oder Shift+Einfg gedrückt wurde.
- Fenstersymbol: Tauri nimmt unter Linux das **erste** PNG aus `bundle.icon` als Fenster- und Taskleistensymbol. Steht dort 16×16, wird es hochskaliert und verpixelt; deshalb steht `256x256.png` vorn.
- Screenshots für die Webseite: `tools/shot.mjs` kann `lang:en` (Sprache der Seite über das DevTools-Protokoll) und `size:BxH@2` (doppelte Pixel); der Testdatensatz der Vorschau benennt Ordner englisch, wenn die Vorschau englisch läuft. Ablauf in `.scratch/site/scene.sh` (nicht im Repo).
- Ziehen mit Shift: In WebKitGTK ist `shiftKey` eines Drag-Ereignisses der Stand des zuletzt gesehenen Tastaturereignisses; während GTK zieht, bekommt die Seite keine Tasten (Shift gedrückt: nicht gesehen; losgelassen: bleibt „gedrückt“ fürs nächste Ziehen). GTK schränkt bei Shift die erlaubten Aktionen auf „move“ ein, das kommt als `dataTransfer.effectAllowed` an: `dragMoves` in `state/ui.ts` entscheidet für Etikett und Ablegen gleich (in der App geprüft).
