# ROADMAP: FileDeck MVP v0.1

<!-- Status: [ ] offen, [~] in Arbeit, [x] erledigt. Etappen in Reihenfolge der Umsetzung. -->

Ziel: Ein Linux-Dateibrowser (Tauri 2, Rust, React, be spex kit), der lokale Pfade, SSH/SFTP-Server und
Proton Drive in einer 3-Zonen-Oberfläche vereint, sich weitgehend selbst einrichtet und Transfers
zwischen allen Quellen verlässlich ausführt.
Umfang: `docs/briefing.md` · Architektur: `docs/architektur.md` · Gestaltung: `docs/gestaltung.md` · Einrichtung: `docs/einrichtung.md` · Entscheidungen: `docs/ENTSCHEIDUNGEN.md` · Modellwahl: `docs/modellwahl.md`
Stand: 2026-12-03

## M1: Gerüst, Datenmodell, lokaler Provider, Gestaltungsbasis
Status: erledigt
Ergebnis: Tauri-App mit 3-Zonen-Rahmen (ziehbare, gemerkte Breiten), Themes aus dem Kit, Deutsch/Englisch, Einstellungen; Kern mit Datenmodell, Provider-Trait, lokalem Provider und Vertrags-Testsuite (Notizen 2026-11-30).

## M2: SSH/SFTP-Provider
Status: erledigt
Ergebnis: `SftpProvider` mit Agent, Schlüsseldateien, Passwort, Passphrase, Keyboard-Interactive, ProxyJump, Host-Key-Prüfung, Wiederverbindung, `copy-data` und erlaubten Shell-Befehlen; Vertrag grün gegen zwei Docker-Server (`tools/sftp-test.sh`), eigener Host über die ssh-config gelistet. Die Rückfragen kommen als Event `ask` aus dem Kern; ihre Dialoge baut M7.

## M3: Erkennung, Diagnose und Konfiguration
Status: erledigt
Ergebnis: Quellenliste aus ssh-config (mit Include, beobachtet), XDG-Ordnern, Lesezeichen und Laufwerken samt `sources.toml` und „neu“-Marke; Erreichbarkeitstest, Schlüsselprüfung, Diagnosekette (jeder Fehlerfall gegen Docker geprüft), Eingabe-Parser und sicheres Schreiben in `~/.ssh/config`; Tauri-Befehle dafür. Auf diesem Rechner: 5 Hosts erkannt (Notizen 2026-11-30).

## M4: Proton-Drive-Adapter
Status: erledigt
Ergebnis: `ProtonProvider` über das CLI (JSON, stdin zu, Zeitlimit, Abbruch), Proton Drive als Quelle „Cloud“, Anmeldestatus und `auth login` aus der App; Vertrag grün gegen ein nachgebautes CLI, gegen das echte Konto lesend und schreibend geprüft (Notizen 2026-11-30).

## M5: Transfer-Engine
Status: erledigt
Ergebnis: Jobs für Kopieren und Verschieben mit Konfliktfrage je Eintrag, Wegen Server/direkt/Brücke, Platzprüfung, Prüfung vor dem Löschen, Abbruch und Wiederholen; getestet lokal, gegen Docker-SFTP und das nachgebaute Proton-CLI (Notizen 2026-11-30).

## M6: Oberfläche – Quellenleiste, Deck, Transfers
Status: erledigt
Ergebnis: Quellenleiste mit Status, „neu“ und Ausgeblendetem (D17), Deck mit ein/zwei Panes und virtualisierter Liste, Aktionen, Drag & Drop (D3, D4), Tastatur (D14), schmale Fenster (D15), Transfer-Leiste mit D16, Dialoge für Konflikt, Host-Key und Passwort; in der Vorschau durchgespielt und in der echten App mit eigenem Server und Proton Drive gesehen. 50.000 Einträge: Median 15,5 ms pro Bild beim Scrollen.

## M6b: Testen und Nachschärfen
Status: in Arbeit
Ziel: FileDeck fühlt sich im Alltag des Nutzers richtig an: was er beim Testen findet, ist behoben, verbessert oder ergänzt.
Voraussetzung: M6

- [x] Absturz bei jedem Kopieren/Verschieben beheben (Engine startet Jobs ohne Tokio-Laufzeit)
- [x] Sortieren nach Größe: Ordner ohne Größe bleiben alphabetisch aufsteigend
- [x] Etikett und Ablegen folgen Shift (Kopieren/Verschieben), auch ohne Mausbewegung; Shift aus den Aktionen, die GTK erlaubt, nicht aus `shiftKey` (in WebKitGTK veraltet); vom Nutzer in der App geprüft
- [x] Kontextmenü der Quelle: „Links öffnen“/„Rechts öffnen“, Mittelklick öffnet rechts, Schalter mit Haken statt wechselndem Text, Trennstrich nach den Öffnen-Punkten
- [x] Kontextmenü im Pane: „Neue Datei“ (Kern: Datei anlegen für alle Provider), Kopieren und Verschieben getrennt, Löschen eigene Gruppe
- [x] Pfadleiste: lange Pfade besser kürzen, Pfad kopierbar
- [x] Vertikale Werkzeugleiste zwischen/neben den Panes (Ton der Quellenleiste): ein/zwei Panes (F3), Panes tauschen (Strg+F3), versteckte Dateien für beide Seiten; Ziehen an der Leiste verschiebt die Teilung bzw. zieht das zweite Pane heraus; Panes je mit neuer Ordner, neue Datei, Neu laden (D-Eintrag)
- [x] Panes erhaben oder eingesunken gegenüber Quellenleiste und Werkzeugleiste (Gestaltung, D-Eintrag): nach Stilachse „structure“, Vorgabe eingesunken (D26)
- [x] Ansicht merken: Anzahl Panes, Quellen und Ordner beim nächsten Start
- [x] Ansicht sperren je Pane (Schalter in der Pane-Leiste): Wechsel der Quelle fragt nach
- [~] Im Dateimanager öffnen und Terminal hier (lokal; SSH mit tmux-Sitzung je Quelle, falls vorhanden; Terminal `$TERMINAL`, dann `x-terminal-emulator`, in den Einstellungen änderbar; über `Capabilities`, nicht für Proton) (in Arbeit: in der echten App ausprobieren)
- [~] Rückmeldung bei langsamen Remote-Ordnern (D47): alte Liste weicht nach 150 ms der Ladezeile, neuer/umbenannter Name sofort mit Kreisel (in Arbeit: in der echten App an einem Server prüfen)
- [~] Schnelleinstellungen je Pane mit Schalter „Belegung“ (Balken hinter dem Namen), Größenspalte mit bündigen, abgestuften Einheiten (D46) (in Arbeit: in der echten App ansehen)
- [x] Schloss links vor dem Namen der Quelle
- [x] Ordner per Tastatur betreten (Enter/F3, Pfad mit Strg+L): danach ist der oberste Eintrag ausgewählt; in der Vorschau geprüft
- [x] Transfer-Leiste beim Start eingeklappt, jede Nachricht klappt sie auf (D44); in der Vorschau geprüft
- [x] Ordnerstatistik in eigenem Fenster: Einträge direkt, Dateien rekursiv, Tiefe, Belegung, Symlinks nach außen (aufklappbar)

Prüfung: Der Nutzer arbeitet mit FileDeck an seinen echten Quellen und hat keinen offenen Punkt mehr für v0.1.

## M6c: Weitere Speicher über rclone
Status: in Arbeit
Ziel: Jedes in rclone eingerichtete Remote (Google Drive, S3 wie Hetzner Object Storage, OneDrive, WebDAV …) erscheint in der Quellenleiste unter „Cloud“ und verhält sich wie Proton Drive: listen, anlegen, umbenennen, löschen, Transfers zwischen allen Quellen.
Voraussetzung: M6b

- [x] Entscheidungen festhalten (D-Einträge): rcd als Kindprozess von FileDeck auf Unix-Socket ohne Port; nur die vorhandene rclone-Konfiguration, keine eigenen Zugangsdaten; Google-Docs u. Ä. sichtbar, beim Kopieren übersprungen; Papierkorb nach Remote-Typ
- [x] `provider/rclone/`: rcd starten, beobachten, neu starten; Aufrufe mit Zeitlimit und Abbruch (`job/stop`); Fehler → Schlüssel mit Hinweis (abgelaufene Anmeldung → `rclone config reconnect`)
- [x] `RcloneProvider`: list, stat, mkdir, rename, delete, upload/download über `copyfile` mit Fortschritt aus `core/stats`, Kopieren/Verschieben auf dem Server; Capabilities aus `fsinfo`
- [x] Tests gegen das echte rclone mit lokalem Remote statt eines Nachbaus (D29); Vertrags-Testsuite grün
- [x] Erkennung: Remotes aus `config/listremotes` in der Quellenleiste, mit Typ-Symbol und Status
- [~] Lesend gegen das echte `GDRIVE:` prüfen (Beispiel), schreibend nur von Hand durch den Nutzer (in Arbeit: Anmeldung abgelaufen, Nutzer erneuert mit `rclone config reconnect GDRIVE:`)

Prüfung: Google Drive in der Quellenleiste; eine Datei von lokal nach Google Drive, von dort nach Proton und zurück kopiert; Vertrag grün gegen rclone mit lokalem Remote.

## M6d: Commander-Bedienung und Öffnen mit
Status: erledigt
Ergebnis: Bedienung nach D35 (F3 Ansehen, F4 Bearbeiten, F5/F6, F9, Strg+U, Strg+0–3, Strg+N) mit Tastenzeile, „Öffnen mit“ je Dateiart wie in CodeDeck, Überschreiben in Proton als neue Version; in der echten App vom Nutzer geprüft.

## M7: Assistent „Quelle anbinden“ für Server
Status: in Arbeit
Ziel: Ein neuer Server lässt sich über ein schwebendes Panel geführt anbinden, und eine Quelle mit Fehler lässt sich von dort prüfen und reparieren.
Voraussetzung: M3, M6d

- [x] Entscheidungen festhalten (D36–D39) und `docs/einrichtung.md` um Führung im Terminal, rclone und lokale Ordner ergänzen
- [x] Panel „Quelle anbinden“: Knopf in der Quellenleiste, Strg+V von `user@host` in der Quellenleiste öffnet es vorbefüllt
- [x] Eingabe: ein Feld mit Anzeige, was verstanden wurde; Einzelfelder aufklappbar; Vorlage Hetzner Storage Box; Host schon in der ssh-config → „Öffnen“
- [x] Prüfen: Diagnosekette sichtbar, je Fehler Ursache, Abhilfe und ein Knopf, der hilft
- [x] Schlüssel einrichten (D37): Schritte vorab im Panel erklärt, ein Terminal-Lauf mit erklärenden Texten (ssh-keygen, ssh-copy-id, ssh-add), Fortschritt im Panel, danach von selbst neu prüfen; Befehle auch zum Kopieren
- [~] Speichern (in Arbeit: der Shell-Test beim Einschalten von „Shell-Befehle erlauben“ fehlt noch): Name, Startordner, „Shell-Befehle erlauben“ (D7) mit Test, in FileDeck oder `~/.ssh/config` mit Vorschau; danach im aktiven Pane öffnen
- [x] Prüfen und reparieren: im Kontextmenü jeder Server-Quelle; eigene Server bearbeiten und entfernen
- [~] In der echten App prüfen (in Arbeit: Nutzer bindet einen Server und eine Storage Box über das Panel an, mit echtem Terminal)

Prüfung: Ein neuer Server und eine Storage Box mit Schlüssel-Einrichtung kommen nur über das Panel in die Quellenleiste; ein falscher Port endet mit verständlicher Ursache und Abhilfe.

## M7b: Cloud und lokale Ordner anbinden
Status: offen
Ziel: Proton Drive, rclone-Speicher und eigene lokale Ordner lassen sich über dasselbe Panel geführt anbinden.
Voraussetzung: M7

- [ ] Typwahl im Panel: Server, Proton Drive, rclone-Speicher, lokaler Ordner
- [ ] Proton Drive: CLI gefunden oder Pfad wählen (Dateiwahl, D39) bzw. Weg zur Installation, Anmeldung mit Ausgabe im Panel, Startordner
- [ ] rclone (D36): Typ wählen, vorbereiteter Befehl, auf Wunsch geführt im Terminal; neues Remote wird erkannt und angeboten; abgelaufene Anmeldung über `rclone config reconnect` reparieren
- [ ] Lokaler Ordner als eigene Quelle in `sources.toml` (D38), Ordnerwahl (D39)

Prüfung: Proton Drive und ein neues rclone-Remote kommen ohne Doku in die Quellenleiste; eine abgelaufene Google-Anmeldung lässt sich aus FileDeck erneuern.

## M7c: Ersteinrichtung und leere Zustände
Status: offen
Ziel: Beim ersten Start steht eine brauchbare Quellenleiste ohne Handarbeit bereit.
Voraussetzung: M7b

- [ ] Willkommensfenster: Blöcke Lokal, Server, Cloud, Aussehen mit Häkchen, Satz zum Schlüssel je Host, „Erreichbarkeit testen“, „Quellen übernehmen“ (Abgewähltes wird ausgeblendet); später unter Einstellungen → Einrichtung
- [ ] Hilfreiche leere Zustände (ein Satz mit nächstem Schritt)

Prüfung: Ein frisches Benutzerkonto kommt ohne Doku von „nichts“ zu einer Quellenleiste mit Home, einem SSH-Host und Proton Drive.

## M8: Stabilisierung und Alltagstest
Status: offen
Ziel: FileDeck übersteht reale Störungen ohne Hänger, mit verständlichen Meldungen, und lässt sich installieren.
Voraussetzung: M7c

- [ ] Verbindungsabbruch während eines SSH-Transfers (Fehlerzustand, Retry setzt korrekt neu auf)
- [ ] Langsames, hängendes oder abgemeldetes Proton-CLI (Timeouts, UI bleibt bedienbar)
- [ ] Große Verzeichnisse, viele kleine Dateien
- [ ] Fehlertexte und Ladezustände überarbeiten, in beiden Sprachen
- [x] App-Symbol (D23): Papierschiff, alle Größen, vereinfachte und symbolische Fassung
- [ ] Eintrag in `bespex.github.io` (`apps.ts` mit `say`/`ipa`, App-Seite `bespex.run/filedeck`)
- [ ] Paketierung (AppImage und/oder .deb)

Prüfung: Testprotokoll der Szenarien ohne offenen Hänger; installierbares Paket.

## M9: Ziehen und Zwischenablage mit anderen Programmen
Status: in Arbeit
Ziel: Dateien lassen sich zwischen Nemo (oder einem anderen Programm) und FileDeck ziehen und über Strg+C/Strg+V austauschen (D43, D45).
Voraussetzung: M6b

- [x] Prüfen: Tauri (wry 0.58) nimmt nur Ablagen mit `text/uri-list` und dann der Seite weg; eigene Ablagen laufen deshalb über eine vorgemerkte Ablage (`armDrop`), die Seite und Tauri gleich ausführen
- [x] Hineinziehen: Ablage aus anderen Programmen auf ein Pane, einen Ordner darin oder eine Quelle (D4) wird ein Job aus `local:system`, mit derselben Marke; Shift verschiebt; in der Vorschau geprüft
- [x] Hinausziehen nur bei lokalen Quellen (D45): `text/uri-list` im `dataTransfer` von WebKitGTK
- [x] Zwischenablage des Systems über GTK (`clipboard.rs`): Strg+C/Strg+X schreibt `x-special/gnome-copied-files`, `text/uri-list` und Text; Strg+V nimmt FileDecks Kopie, solange ihr Stempel in der Zwischenablage steht, sonst Dateien, die ein anderes Programm kopiert oder ausgeschnitten hat; in der Vorschau geprüft
- [~] In der echten App mit Nemo prüfen (in Arbeit: Ziehen in beide Richtungen und Strg+C/V vom Nutzer bestätigt; offen: Fehlermeldung beim Ziehen zwischen zwei Panes lokal → SFTP klären)

Prüfung: Eine Datei aus Nemo auf ein SFTP-Pane gezogen landet dort; eine lokale Datei aus FileDeck in Nemo gezogen wird kopiert; in Nemo kopiert, in FileDeck eingefügt geht ebenso wie umgekehrt.

## M10: Navigation wie gewohnt
Status: offen
Ziel: Jedes Pane hat einen Verlauf und lässt sich wie in Nemo bedienen, ohne Reiter (D43).
Voraussetzung: M6b

- [ ] Verlauf je Pane: zurück/vor mit Alt+←/→ und den Maustasten 4/5, Knöpfe in der Pfadleiste; Wechsel der Quelle gehört zum Verlauf
- [ ] Alt+↑ und Rücktaste: eine Ebene höher, der verlassene Ordner bleibt markiert
- [ ] Tippen springt zum ersten passenden Namen (Zeichen sammeln, kurze Pause setzt zurück)
- [ ] Filter im Ordner (Strg+F): Feld am Fuß des Panes, Esc hebt auf
- [ ] Tastenzeile und `docs/gestaltung.md` „Tastatur“ nachziehen

Prüfung: In der echten App ohne Maus durch Ordner und zurück, mit Filter und Tippen zum Namen.

## M11: Packen und Entpacken
Status: offen
Ziel: Ausgewählte Einträge lassen sich als ZIP oder tar.gz packen und solche Archive entpacken, ohne die App zu wechseln (D43).
Voraussetzung: M9

- [ ] Entscheiden: Rust-Crates (`zip`, `tar` + `flate2`) im Kern oder Programme des Systems; entfernte Quellen über die Brücke (herunterladen, packen, hochladen) oder auf dem Server mit erlaubter Shell (D7)
- [ ] Packen und Entpacken als Job der Transfer-Engine (Fortschritt, Abbruch, Konfliktfrage), keine halben Archive bei Abbruch
- [ ] Kontextmenü: „Packen …“ (Name, Format) und „Hier entpacken“ / „Entpacken nach …“
- [ ] Tests für beide Formate, auch Pfade mit `..` im Archiv (nicht außerhalb des Ziels entpacken)

Prüfung: Ein Ordner wird lokal und auf einem SFTP-Server als ZIP und als tar.gz gepackt und wieder entpackt, inhaltsgleich.

## M12: Ziele
Status: erledigt
Ergebnis: Ordner auf beliebigen Quellen lassen sich als Ziel merken (Flagge, Gruppe oben in der Quellenleiste, Untermenüs „Kopieren/Verschieben nach“, Ziffern im Dialog), ausblenden und ohne offenes Pane beliefern (D48, D49).

## Später
- Suche über Ordner hinweg (nach Namen; lokal direkt, SFTP mit `find` bei erlaubter Shell).
- Mehrfach-Umbenennen und weitere Bequemlichkeiten (Rückgängig, Duplizieren, Vorlagen; Auswahl offen).
- Persistente Transfer-Warteschlange über Neustarts hinweg.
- Vergleichsansicht zweier Verzeichnisse über die reine Dual-Pane-Ansicht hinaus.
- Tutorial auf der echten Oberfläche (wie CodeDeck KONZEPT 4.8).
