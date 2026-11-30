# Notizen

Erkenntnisse beim Bauen, neueste oben. Eine Zeile je Eintrag.

## 2026-11-30 (M5, M6)

- Öffnen einer entfernten Datei (Rückmeldung Nutzer): Die Zeile zeigt das Herunterladen (pulsierender Pfeil statt Symbol, wandernder Streifen unten, Tooltip). `busyStore` in `state/deck.ts`, Stil `.qd-fetch-*` in `index.css`.

- Themes (Rückmeldung Nutzer): Tailwinds Farben werden an `:root` festgelegt und folgten deshalb den in `.sx-chrome` umgebogenen Rollen des Kits nicht (Stil „Kontrastiert“: heller Quai mit heller Schrift). Jetzt wird die Zuordnung in `.sx-chrome` neu erklärt, Statusfarben werden zur Schrift der Zone hin gemischt. Die Seitenleisten folgen der Gliederung (`--sx-surface`, `--sx-shadow-1`), schwebende Elemente `--sx-shadow-2`, die Zeilenhöhe der Dichte (`--sx-row`).
- Icon: ImageMagick zeichnet SVG-Verläufe falsch; `tools/icons.sh` lässt Chromium zeichnen und ImageMagick nur verkleinern.

- Zeilenmarkierung (Rückmeldung Nutzer): Der orange Rahmen um die Tastatur-Zeile doppelte die Akzentlinie des aktiven Panes. Jetzt nur, solange das Pane den Fokus hat und die Zeile nicht ausgewählt ist, und in der Rolle `line-strong` statt Orange.

- Engine-Tests: Wiederholen nach Abbruch fragte nach dem Zielordner, den der Job selbst angelegt hatte; und die Zähler liefen im zweiten Lauf weiter. Beides behoben (eigene Ordner gelten als „hineinschreiben“, jeder Lauf zählt neu).
- Docker-Prüfung M5: lokal → SFTP direkt, SFTP → Proton über die Brücke (danach leer), Verschieben auf dem Server als Rename, SFTP → lokal mit `sha256sum`-Vergleich vor dem Löschen.
- Tauris eigene Datei-Drops (`dragDropEnabled`) sind aus, sonst kommt HTML5-Drag-&-Drop im Webview nicht an. Dateien aus dem System hineinziehen gibt es in v0.1 nicht.
- Ablegen auf dem Quai: Der Zielordner wird asynchron ermittelt; was gezogen wird, muss beim Drop selbst festgehalten werden, weil `dragend` sofort danach kommt.
- Dialoge: Der Fokus ging auf den ersten Knopf („Abbrechen“) statt auf die Vorgabe; Enter wird jetzt ausdrücklich behandelt (D14).
- 50.000 Einträge: Jedes Paket beim Laden sortierte die ganze Liste neu (Ausreißer 83 ms); jetzt höchstens alle 150 ms ein Update. Laden 0,75 s, Scrollen Median 15,5 ms, schlechtester 28 ms pro Bild (Chromium ohne GPU, `tools/shot.mjs`).
- Konfliktdialog: Im Deutschen beginnen „Überschreiben“ und „Überspringen“ beide mit Ü; die Tasten sind je Sprache fest (Ü/S/B, O/S/K).
- Echte App (`xdotool`, nur das eigene Fenster fotografiert): Quai mit allen echten Quellen, ein eigener Server per Agent, Proton Drive daneben. Dabei lief eine Release-Instanz des Nutzers; Tests beenden nur ihre eigene Instanz.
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
- Ein abgelehnter Host-Key ist jetzt `HostKeyUnknown` (vorher `Cancelled`): so trennt die Diagnose Host-Key und Anmeldung; der Quai zeigt beides als „nicht verbunden“, nicht als Fehler.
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
- Mit dem Stil „Ruhig“ ist die Chrome-Achse flach: Quai und Deck haben denselben Ton, getrennt nur durch die Haarlinie. So gewollt vom Kit; deutlicher mit „Werkzeug“ oder „Bühne“.
- Echter Test gegen einen eigenen Host über ssh-config und Agent: verbunden in 0,3 s, ohne Rückfrage (`examples/list_host.rs`).
