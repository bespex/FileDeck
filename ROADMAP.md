# ROADMAP: FileDeck MVP v0.1

<!-- Status: [ ] offen, [~] in Arbeit, [x] erledigt. Etappen in Reihenfolge der Umsetzung. -->

Ziel: Ein Linux-Dateibrowser (Tauri 2, Rust, React, be spex kit), der lokale Pfade, SSH/SFTP-Server und
Proton Drive in einer 3-Zonen-Oberfläche vereint, sich weitgehend selbst einrichtet und Transfers
zwischen allen Quellen verlässlich ausführt.
Umfang: `docs/briefing.md` · Architektur: `docs/architektur.md` · Gestaltung: `docs/gestaltung.md` · Einrichtung: `docs/einrichtung.md` · Entscheidungen: `docs/ENTSCHEIDUNGEN.md` · Modellwahl: `docs/modellwahl.md`
Stand: 2026-12-01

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
- [~] Etikett beim Ziehen folgt Shift (Kopieren/Verschieben), auch ohne Mausbewegung (in Arbeit: Prüfung in der echten App, ob WebKitGTK Shift während des Ziehens meldet)
- [x] Kontextmenü der Quelle: „Links öffnen“/„Rechts öffnen“, Mittelklick öffnet rechts, Schalter mit Haken statt wechselndem Text, Trennstrich nach den Öffnen-Punkten
- [x] Kontextmenü im Pane: „Neue Datei“ (Kern: Datei anlegen für alle Provider), Kopieren und Verschieben getrennt, Löschen eigene Gruppe
- [x] Pfadleiste: lange Pfade besser kürzen, Pfad kopierbar
- [x] Vertikale Werkzeugleiste zwischen/neben den Panes (Ton der Quellenleiste): ein/zwei Panes (F3), Panes tauschen (Strg+F3), versteckte Dateien für beide Seiten; Ziehen an der Leiste verschiebt die Teilung bzw. zieht das zweite Pane heraus; Panes je mit neuer Ordner, neue Datei, Neu laden (D-Eintrag)
- [x] Panes erhaben oder eingesunken gegenüber Quellenleiste und Werkzeugleiste (Gestaltung, D-Eintrag): nach Stilachse „structure“, Vorgabe eingesunken (D26)
- [x] Ansicht merken: Anzahl Panes, Quellen und Ordner beim nächsten Start
- [x] Ansicht sperren je Pane (Schalter in der Pane-Leiste): Wechsel der Quelle fragt nach
- [~] Im Dateimanager öffnen und Terminal hier (lokal; SSH mit tmux-Sitzung je Quelle, falls vorhanden; Terminal `$TERMINAL`, dann `x-terminal-emulator`, in den Einstellungen änderbar; über `Capabilities`, nicht für Proton) (in Arbeit: in der echten App ausprobieren)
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

## M7: Ersteinrichtung und Verbindungsassistent
Status: offen
Ziel: Beim ersten Start steht eine brauchbare Quellenleiste ohne Handarbeit bereit, und eine neue Quelle lässt sich geführt anbinden.
Voraussetzung: M3, M4, M6b

- [ ] Willkommensfenster: Blöcke Lokal, Server, Cloud, Aussehen, mit „Erneut prüfen“ und Befehlen zum Kopieren
- [ ] Assistent SSH als schwebendes Panel: ein Eingabefeld, Vorlage Hetzner Storage Box, sichtbare Diagnosekette
- [ ] Schlüssel einrichten: `ssh-keygen` auf Knopfdruck, `ssh-copy-id`-Befehl, danach automatische Neudiagnose
- [ ] Speichern in FileDeck oder in `~/.ssh/config`
- [ ] Assistent Proton Drive: CLI-Pfad, Login mit Ausgabe im Panel, Startordner
- [ ] Hilfreiche leere Zustände (ein Satz mit nächstem Schritt)

Prüfung: Ein frisches Benutzerkonto kommt ohne Doku von „nichts“ zu einer Quellenleiste mit Home, einem SSH-Host und Proton Drive.

## M8: Stabilisierung und Alltagstest
Status: offen
Ziel: FileDeck übersteht reale Störungen ohne Hänger, mit verständlichen Meldungen, und lässt sich installieren.
Voraussetzung: M7

- [ ] Verbindungsabbruch während eines SSH-Transfers (Fehlerzustand, Retry setzt korrekt neu auf)
- [ ] Langsames, hängendes oder abgemeldetes Proton-CLI (Timeouts, UI bleibt bedienbar)
- [ ] Große Verzeichnisse, viele kleine Dateien
- [ ] Fehlertexte und Ladezustände überarbeiten, in beiden Sprachen
- [x] App-Symbol (D23): Papierschiff, alle Größen, vereinfachte und symbolische Fassung
- [ ] Eintrag in `bespex.github.io` (`apps.ts` mit `say`/`ipa`, App-Seite `bespex.run/filedeck`)
- [ ] Paketierung (AppImage und/oder .deb)

Prüfung: Testprotokoll der Szenarien ohne offenen Hänger; installierbares Paket.

## Später
- Persistente Transfer-Warteschlange über Neustarts hinweg.
- Vergleichsansicht zweier Verzeichnisse über die reine Dual-Pane-Ansicht hinaus.
- Tutorial auf der echten Oberfläche (wie CodeDeck KONZEPT 4.8).
