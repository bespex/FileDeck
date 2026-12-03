# FileDeck

Linux-Dateibrowser für lokale Pfade, SSH/SFTP-Server und Proton Drive. Tauri 2: Rust-Kern
(`crates/filedeck-core`, `src-tauri/`) und React/TS/Tailwind (`src/`), Farbthemen aus dem be spex kit
(`../kit`). Was ansteht, steht in `ROADMAP.md`: Nimm den nächsten offenen Schritt und lies nur die Dokumente,
die er braucht.

## Dokumente (statt suchen)

| Datei | Wofür |
|---|---|
| `docs/briefing.md` | Umfang von v0.1 und was ausdrücklich nicht dazugehört |
| `docs/architektur.md` | Aufteilung, Datenmodell, Provider-Trait, Quellen, Rückfragen, Transfer-Engine, Kern ↔ UI |
| `docs/gestaltung.md` | Gestaltungsregeln, Farbbedeutung, Fensteraufbau, Drag & Drop |
| `docs/einrichtung.md` | Erkennung, Ersteinrichtung, Assistenten, Konfigurationsdateien |
| `docs/proton-cli.md` | Befunde zum `proton-drive`-CLI (JSON-Felder, Konfliktstrategien, Fallen) |
| `docs/stack.md` | Technologiewahl und Begründung |
| `docs/ENTSCHEIDUNGEN.md` | getroffene Entscheidungen D1 … |
| `docs/modellwahl.md` | welcher Schritt ein starkes Modell braucht |
| `docs/NOTIZEN.md` | Erkenntnisse beim Bauen, eine Zeile je Eintrag |

## Karte (statt suchen)

Pflege sie mit jedem Schritt.

| Datei | Zuständig für |
|---|---|
| `crates/filedeck-core/src/model.rs` | `SourceId`, `Locator` (POSIX-Pfad: `join`, `name`, `parent`), `FileEntry`, `EntryKind`, `DeleteMode`, `Conflict`, `SourceStatus`, `Progress` |
| `crates/filedeck-core/src/error.rs` | `Error { kind, message, hint }`, `ErrorKind`, `Hint` (Übersetzungsschlüssel mit Werten); `From<io::Error>` |
| `crates/filedeck-core/src/provider/mod.rs` | Trait `StorageProvider`, `Capabilities`, `ShellAt`/`shell_at` (D28), `read_link`, `create_file` (Standard: leere Datei hochladen), `check_name`, `numbered_name` („Beide behalten“), `copy_with_progress`, Teildateien (`part_name`, `is_part_name`) |
| `crates/filedeck-core/src/provider/local.rs` | `LocalProvider`: lokale Ordner, Papierkorb über `trash`, Kopie und Größe über den Blocking-Pool; `home()` |
| `crates/filedeck-core/src/provider/sftp/mod.rs` | `SftpProvider`: Verbindung je Host (`conn`, `lost`, Makro `reading!` für einmaliges Wiederholen beim Lesen), alle Operationen, `TargetSpec` (Alias oder fest), `SftpOptions.shell_allowed` (D7), Status mit `NeedsUser` während einer Rückfrage (`StatusAsker`) |
| `crates/filedeck-core/src/provider/sftp/target.rs` | `SshTarget`; Auflösen eines Hosts mit `ssh -G` (`resolve`, `from_ssh_g`), ProxyJump-Hops, `AgentChoice` |
| `crates/filedeck-core/src/provider/sftp/connect.rs` | TCP oder über Hops, Host-Key-Prüfung im `ClientHandler`, Anmeldung (Agent, Schlüsseldateien mit Passphrase, Keyboard-Interactive, Passwort; Merken nach D5), Fehler mit Hinweis |
| `crates/filedeck-core/src/provider/sftp/keysetup.rs` | „Schlüssel einrichten“ (D37): `plan` (Schlüsselpfad, Befehle, Storage Box), `script` (geführter Terminal-Lauf mit Texten der Oberfläche, Statusdatei `keygen`/`copy`/`agent`/`done`/`failed:…`) |
| `crates/filedeck-core/src/provider/sftp/known_hosts.rs` | `check` (Known, Unknown, Changed, Revoked), `learn` (gehasht nach `HashKnownHosts`) |
| `crates/filedeck-core/src/provider/sftp/server_ops.rs` | Shell-Befehle (`exec`, `quote`, `cp -r`, `rm -rf`, `du`, `sha256sum`) und `copy-data` über eine rohe SFTP-Sitzung; `terminal_script` (tmux-Sitzung `filedeck`, D28) |
| `crates/filedeck-core/src/provider/proton/mod.rs` | `ProtonProvider`: alle Operationen über das CLI, Status aus jeder Antwort (`note`), Zwischenordner für Up-/Download (`Staging`), `ROOT` = `/my-files` |
| `crates/filedeck-core/src/provider/proton/cli.rs` | `Cli`: Aufruf (`run`: JSON, stdin zu, Zeitlimit, Abbruch), `login` (Zeilen gestreamt), `find` (Konfiguration, PATH, `~/apps` …), Fehler aus stderr (`error_from`) |
| `crates/filedeck-core/src/provider/proton/node.rs` | JSON der Knoten → `FileEntry` (Namen als Ergebnis, UID als Rückfall, Proton-Dokumente, geschätzte Größe), Pfade mit `\/` (`child`, `split`, `escape`) |
| `crates/filedeck-core/src/provider/rclone/mod.rs` | `RcloneProvider` (M6c, D29): Remote als Quelle, Pfade `/a/b` ↔ `NAME:a/b`, Capabilities aus `fsinfo`, Papierkorb je Typ, Google-Docs nicht übertragbar (D30) |
| `crates/filedeck-core/src/provider/rclone/rcd.rs` | `Rcd`: ein `rclone rcd` auf Unix-Socket (starten, neu starten), `call` (HTTP/1.0 + JSON), `job` (async mit Fortschritt und `job/stop`), `error_from` |
| `crates/filedeck-core/src/discovery/rclone.rs` | Remotes aus `rclone.conf` (`read`, nur Name und Typ), `find` (das Programm) |
| `crates/filedeck-core/src/bin/fake_proton_drive.rs` | nachgebautes CLI für die Tests (nur mit Feature `contract`); bricht ab, wenn bei einem Konflikt die Strategie fehlt |
| `crates/filedeck-core/src/transfer.rs` | `Engine` (M5): `submit`, `cancel`, `retry`, `jobs`, `wait`; `JobRequest`, `JobInfo`, `Route`, `Event`; Planung, Ausdehnen von Ordnern, Brücke (`free_space`), Prüfung vor dem Löschen (`verify`) |
| `crates/filedeck-core/src/stats.rs` | Ordnerstatistik: `scan` über `list` (4 Ordner zugleich, Fortschritt, Abbruch), `DirStats`, Links nach außen über `read_link` |
| `crates/filedeck-core/src/terminal.rs` | „Terminal hier“ (D28): Terminal finden (Einstellung, `$TERMINAL`, bekannte), Argumente je Terminal, `launch` |
| `crates/filedeck-core/src/open.rs` | `Providers`: Provider je Quelle (`ProviderSource`), Quelle `local:opened` für D16, `local:system` (ab `/`) für Dateien anderer Programme (M9) |
| `crates/filedeck-core/src/opened.rs` | `Opened`: geöffnete entfernte Dateien im Cache, beobachtet (D16) |
| `crates/filedeck-core/src/ask.rs` | `Question`, `Answer`, Trait `Asker`, `AskHub` (Rückfragen an die Oberfläche und Antworten zurück) |
| `crates/filedeck-core/src/secrets.rs` | `SecretCache`: Passwort und Passphrase im Speicher (D5) |
| `crates/filedeck-core/src/paths.rs` | `Paths`: wo ssh-config, `~/.config`, Konfigurations- und Zustandsordner, `rclone.conf` und der Socket-Ordner liegen (`from_env`, `under` für Tests) |
| `crates/filedeck-core/src/sources.rs` | `Registry`: Quellenliste (`SourceInfo`, `Group`, `Origin`), Änderungen (`set_override`, `set_order`, `add_own`, `update_own`, `remove`), Ziele (`targets`, `set_targets`, `subscribe_targets`), „neu“ (`mark_seen`), `target` (wie ein Server erreicht wird), `reachability`, `watch` |
| `crates/filedeck-core/src/config.rs` | `SourcesFile` (sources.toml: `order`, `source` = `Override`, `own` = `OwnServer`, `target` = `Target`, D48), `Seen` (seen.json) |
| `crates/filedeck-core/src/discovery/ssh_config.rs` | Hosts der ssh-config lesen (`read`: Include, Match, Wildcards); `HostBlock`, `preview`, `append` (vor `Host *`, Sicherung, Kontrolle mit `ssh -F -G`) |
| `crates/filedeck-core/src/discovery/ssh_input.rs` | `parse`: das eine Eingabefeld des Assistenten (`user@host:port`, URLs, `ssh`/`sftp`-Befehlszeilen, Aliase) |
| `crates/filedeck-core/src/discovery/local.rs` | `discover`: Home, XDG-Ordner, GTK-Lesezeichen, Laufwerke |
| `crates/filedeck-core/src/discovery/reach.rs` | Erreichbarkeitstest (TCP, 4 parallel, 3 s) |
| `crates/filedeck-core/src/provider/sftp/diagnose.rs` | Diagnosekette (`diagnose`, `Step`, `StepReport`, `DiagnoseOptions`: Schreibtest, Shell-Test) |
| `crates/filedeck-core/src/provider/sftp/keys.rs` | `check`: Agent, Schlüsseldateien (gesperrt, zu offen, im Agent), was anmelden wird, Host bekannt |
| `crates/filedeck-core/src/contract.rs` | Vertrags-Testsuite für jeden Provider (Feature `contract`) |
| `crates/filedeck-core/tests/` | `local.rs` (Vertrag lokal), `sftp.rs` (gegen Docker, über `tools/sftp-test.sh`), `proton.rs` (gegen das nachgebaute CLI), `rclone.rs` (gegen das echte rclone mit lokalem Remote; ohne rclone übersprungen) |
| `crates/filedeck-core/examples/` | nur lesend gegen das echte System: `list_host.rs` (einen Host auflisten), `discover.rs` (Quellen, Erreichbarkeit, Schlüssel), `proton_read.rs` (Proton: Anmeldung, Wurzel, Größen), `rclone_read.rs` (alle rclone-Remotes: Anmeldung, Fähigkeiten, Wurzel); **schreibend** nur von Hand durch den Nutzer: `proton_roundtrip.rs -- --yes` |
| `src-tauri/src/lib.rs` | Tauri-Commands: Einstellungen (`settings`, `set_setting`, `ui_state`, `set_ui_state`), Rückfragen (`answer`; Event `ask`), Quellen (`sources`, `mark_seen`, `set_source_override`, `set_source_order`, `targets`, `set_targets` (Event `targets_changed`), `add_server`, `remove_source`; Event `sources_changed`), `check_reachability` (Event `source_reach`), `check_keys`, `parse_connection_input`, `diagnose` (Channel), `key_setup_plan`, `key_setup_start`, `key_setup_state` (Skript und Status in `~/.cache/filedeck/terminal/`), `update_server`, `ssh_config_preview`, `ssh_config_append`, Proton (`proton_status`, `proton_login` mit Channel, `proton_login_cancel`) |
| `src-tauri/src/deck.rs` | Befehle des Decks: `list_dir` (Channel), `stat_entry`, `make_folder`, `make_file`, `rename_entry`, `delete_entries`, `open_entry` (D16, D32, D35: Rolle Anzeigen/Bearbeiten; Anzeigen ohne Beobachtung, geänderte Kopie wird nie überschrieben; Fortschritt über Channel), `file_apps`, `choose_file_app`, `open_entry_cancel`, `open_in_file_manager`, `open_terminal` (D28), `dir_stats` (Channel), `dir_stats_cancel`, `upload_opened`, `keep_opened`, `transfer`, `cancel_job`, `retry_job`, `jobs`, `clear_jobs`; Events `source_status`, `job_updated`, `dir_changed`, `opened_changed` |
| `src-tauri/src/apps.rs` | „Öffnen mit“ (D35, wie CodeDeck): je Dateiart ein Programm für Anzeigen (`view`) und Bearbeiten (`edit`) in `~/.config/bespex/apps.json`, gemeinsam mit CodeDeck (D42, einmalige Übernahme der alten `~/.config/filedeck/apps.json`), Kandidaten über GIO (`for_file`, `choose`, `open`) |
| `src-tauri/src/clipboard.rs` | Zwischenablage für Dateien über GTK (M9): `clipboard_set` (Pfade für Nemo, Stempel), `clipboard_read` (eigene Kopie oder Dateien anderer Programme) |
| `src-tauri/src/settings.rs` | `Store`: `~/.config/filedeck/config.toml` (Einstellungen), `~/.local/state/filedeck/ui.json` (Fensterzustand) |
| `src/backend.ts` | einziger Weg zum Kern, mit Mock für die Vorschau; Typen der Kern-Antworten (`SourceInfo`, `StepReport`, `KeyReport` …) |
| `src/i18n.ts`, `src/i18n.de.ts` | Sprache (D12): `t()`, `<T>`, `plural()`, Wahl „Wie das System“/Englisch/Deutsch |
| `src/theme.ts`, `public/theme-early.js` | Farbthema und Stil aus dem Kit, `AXES_USED`, frühes Setzen vor dem ersten Bild |
| `src/layout.ts`, `src/App.tsx` | Breiten der drei Zonen (`LIMITS`, gemerkt), Fensteraufbau, Stufen bei schmalem Fenster (D15) |
| `src/state/` | Stores (`store.ts`): `sources.ts` (Quellen, Status, Erreichbarkeit, letzte Ordner D4), `deck.ts` (Panes, Teilung, Tauschen, Öffnen einer Quelle rückgängig (`undoStore`, `undoOpen`, D40), Ansicht merken (`view` in ui.json), Laden, Sortieren, Auswahl, Aktionen, Zwischenablage), `transfers.ts`, `targets.ts` (Ziele D48: merken, umbenennen, sortieren, `targetName`), `asks.ts`, `ui.ts` (Menü, Dialoge, Ziehen: `dragging`, vorgemerkte Ablage `armDrop`/`runArmedDrop` für Seite und Tauri, `SYSTEM_SOURCE`) |
| `src/keys.ts` | Tastatur nach D35 (Bereiche Strg+0–3, F3 Anzeigen, F4 Bearbeiten, F5/F6 Kopieren/Verschieben, F9, Strg+U, Strg+N, Auswahl, Zwischenablage) |
| `src/components/Connect.tsx` | Assistent „Quelle anbinden“ (M7): Eingabe mit Deutung, Vorlage Storage Box, Einzelfelder, Diagnosekette mit Abhilfe, `KeySetup` (D37: Schritte vorab, Fortschritt aus der Statusdatei, danach neu prüfen), `Save` (FileDeck oder ssh-config); Modus „Prüfen und reparieren“ mit Bearbeiten/Entfernen eigener Server. Geöffnet über `uiStore.connect` (Knopf, Einfügen in der Quellenleiste, Kontextmenü) |
| `src/components/KeyBar.tsx` | Tastenzeile (D35): Tasten, bei Shift/Strg die Varianten; Knopf ruft `onKey` wie die Taste; Einstellung `keybar` |
| `src/format.ts` | Größen, Daten, gekürzte Pfade |
| `src/components/` | `SourceBar` (Quellenleiste: Kopfzeile mit Symbol und Zahnrad, Schnelleinstellungen im Kopf (D49: Ausgeblendete anzeigen), Gruppe „Ziele“ oben (`TargetRow`, einzeilig, ausblendbar, D48/D49), Quellen mit zweiter Zeile, offene Quellen mit Pane-Zahl 1/2 (D41), Ablegen nach D4, Umbenennen in der Zeile mit F2 oder Kontextmenü), `Deck` + `DeckBar` (D25: ein/zwei Panes, Tauschen, versteckte Dateien, Teilung) + `Pane` (Pfadleiste mit Schloss, gefalteten Ordnern und Flagge eines Ziels, Untermenüs „Kopieren/Verschieben nach“ (`sendItem`), Schnelleinstellungen im Kopf der Symbolspalte mit Schalter Belegung (D46), Größenspalte `SizeCell`, wartende Namen `PendingName` (D47), Ablagezonen für gezogene Quellen und Hinweis „Rückgängig“ (D40), virtualisierte Liste, Bearbeiten in der Zeile, Ziehen), `Transfers`, `ContextMenu` (mit Untermenüs: `items`), `Dialogs` (Konflikt, Host-Key, Passwort, Löschen, F5, Zielwahl, gesperrtes Pane, Ordnerstatistik, Meldung, Etikett beim Ziehen), `AppPicker` (Anzeigen/Bearbeiten mit …), `Dot`, `Divider`, `Settings` |
| `design/icon/` + `tools/icons.sh` | App-Symbol (D23): `filedeck.svg`, `filedeck-small.svg` (16/24 px), `filedeck-symbolic.svg`; das Skript macht alle PNGs in `src-tauri/icons/` |
| `run.sh` | App starten wie in CodeDeck: Entwicklung mit Hot-Reload, `--release`, `--link` |
| `tools/` | `sftp-test.sh` + `sftp-test/` (drei OpenSSH-Server in Docker: mit Shell, nur SFTP, ohne SFTP), `i18n-check.mjs`, `shot.mjs` (Screenshots der Vorschau, aus CodeDeck) |

## So läuft jeder Schritt

1. **Lesen:** den Schritt in `ROADMAP.md` und die dazu genannten Abschnitte der Dokumente.
2. **Prüfen, bevor gebaut wird:** Liefert die Technik (Crate, CLI, Tauri-API), was das Dokument
   annimmt? Unklares in der Dokumentation des Werkzeugs klären, nicht schätzen. Passt es zu
   `docs/gestaltung.md` und `docs/ENTSCHEIDUNGEN.md`?
3. **Rückfrage:** Weicht das Ergebnis vom Dokument ab oder gibt es mehrere sinnvolle Wege, erst den
   Nutzer fragen, mit Vorschlag. Dann bauen.
4. **Abschließen:** Prüfungen (unten) grün; Schritt in `ROADMAP.md` abhaken; Erkenntnisse in einer Zeile
   in `docs/NOTIZEN.md`; geänderte Abläufe in den Dokumenten nachziehen; neue Entscheidungen als D-Eintrag.

## Regeln

- **Kapselung:** Proton-Spezifisches nur in `provider/proton/`, rclone-Spezifisches nur in `provider/rclone/` und `discovery/rclone.rs`, SSH-Spezifisches nur in `provider/sftp/`
  und `discovery/ssh_*.rs`. Kern und Oberfläche fragen `Capabilities`, nie die Art der Quelle.
- **Nichts blockiert:** keine synchronen Netzwerk- oder Prozessaufrufe auf dem Haupt-Thread; jeder
  Aufruf nach außen hat Timeout und Abbruch.
- **Proton-CLI:** immer `--json`, immer `-f`/`-d`-Strategie bei Up- und Download, stdin geschlossen.
  Sonst fragt das CLI nach und hängt.
- **Geheimnisse:** Passwörter und Passphrasen nur im Speicher (`secrecy`/`zeroize`), nie in Dateien,
  Logs, Events an die Oberfläche (außer dem Eingabefeld) oder Testausgaben.
- **Echte Daten in Tests nie anfassen:** `HOME` auf ein Temp-Verzeichnis setzen (für `~/.ssh/config`,
  `known_hosts`, `~/.config/filedeck`). Nie das echte Proton-Konto in automatischen Tests; dafür gibt es
  das nachgebaute CLI. SFTP-Tests laufen gegen einen Docker-Container.
- **Oberfläche:** nur Rollen `var(--sx-…)`, eigene Stufen `--fd-*`, keine Farbwerte. Alle Aufrufe des
  Kerns nur über `src/backend.ts`; jede Funktion dort bekommt einen Mock, damit die Vorschau läuft.
- Code-Kommentare auf Englisch und mit dem Warum.
- **Sprache (D12):** UI-Texte stehen englisch im Code und gehen durch `t()` / `<T>` / `plural()` aus
  `src/i18n.ts`; jede neue Zeichenkette bekommt ihre deutsche Übersetzung in `src/i18n.de.ts` (Schlüssel =
  englischer Text). Fehlermeldungen und Abhilfe-Texte aus dem Kern kommen als Schlüssel mit Parametern, nicht
  als fertiger Satz, damit auch sie übersetzt werden.
- **Name (D13):** „FileDeck“ im Text, `filedeck` für Befehl, Paket, Dateien und Verzeichnisse
  (`~/.config/filedeck`, `FILEDECK_*`).
- Builds landen in `/shared/cargo-target` (über `~/.cargo/config.toml`). Paketverwaltung ist `npm`
  wie in CodeDeck (das `pnpm` dieses Rechners ist eine kaputte corepack-Installation).
- Prüfen: `cargo test --workspace` · `cargo clippy --workspace --all-targets --features filedeck-core/contract` (ohne Warnung) ·
  `cargo fmt --all` · `./tools/sftp-test.sh` (SFTP gegen Docker) · `npx tsc --noEmit -p .` ·
  `node tools/i18n-check.mjs`. Vorschau: `setsid npx vite --port 5401 --strictPort >/dev/null 2>&1 &`, dann
  `node tools/shot.mjs http://localhost:5401/ .scratch/shots/<name> …`, beenden mit
  `pkill -f "^node .*vite --port 5401"`. In der Vorschau sind die Stores als `window.fd` lesbar (für `eval:`). App: `./run.sh` (`--release`, `--link` für `filedeck-dev`).
- Echte Daten nur lesend ansehen: `cargo run -p filedeck-core --example discover` (Quellen, Erreichbarkeit,
  Schlüssel), `--example list_host -- <alias>`.
