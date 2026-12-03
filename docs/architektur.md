# Architektur

Stand: 2026-11-30 · Grundlage für M1–M5. Begriffe: Quelle = ein angebundener Speicher (Home, ein
SSH-Host, Proton Drive); Provider = der Code, der eine Art von Quelle bedient.

## 1. Aufteilung

```
FileDeck/
├─ Cargo.toml                 Workspace
├─ crates/filedeck-core/      ohne Tauri, vollständig testbar
│  ├─ model.rs                FileEntry, SourceId, RemotePath, Fehler
│  ├─ provider/               Trait StorageProvider; local.rs, sftp/, proton/
│  ├─ sources.rs              Registry: erkannte + eigene Quellen, Änderungen, „neu“, Beobachten
│  ├─ discovery/              ssh_config.rs, ssh_input.rs, local.rs, reach.rs (M4: proton.rs)
│  ├─ provider/sftp/          … und diagnose.rs (Diagnosekette), keys.rs (Agent, Schlüssel je Host)
│  ├─ ask.rs                  Rückfragen an die Oberfläche (Passwort, Host-Key, Konflikt)
│  ├─ transfer/               Jobs, Planung, Scheduler, Brücke
│  ├─ config.rs               sources.toml, seen.json
│  └─ paths.rs                Orte der Dateien (in Tests ein Temp-Home)
├─ src-tauri/                 Commands, Events, Fenster; dünn, nur Übersetzung zum Kern
└─ src/                       React-Oberfläche; backend.ts kapselt alle Aufrufe (mit Mock für die Vorschau)
```

Regel: Alles Proton-Spezifische steht in `provider/proton/`, alles SSH-Spezifische in
`provider/sftp/` und `discovery/ssh_config.rs`. Der übrige Kern und die Oberfläche fragen nur
`Capabilities`, nie die Art der Quelle.

## 2. Datenmodell

```rust
pub struct FileEntry {
    pub name: String,            // anzeigbarer Name ("(Name nicht lesbar)" als Rückfall)
    pub path: RemotePath,        // POSIX-Pfad zur Anzeige und für Breadcrumbs
    pub locator: Locator,        // wie der Provider den Knoten adressiert (Pfad oder Proton-UID-Pfad)
    pub kind: EntryKind,         // File, Dir, Symlink { target_kind }, Other
    pub size: Option<u64>,       // None, wenn unbekannt (Ordner, Proton ohne Klartextgröße)
    pub modified: Option<DateTime<Utc>>,
    pub source: SourceId,
    pub flags: EntryFlags,       // hidden, name_unreadable, not_transferable (Proton Docs), read_only
}
```

`SourceId` ist stabil und lesbar: `local:home`, `local:mount:<uuid oder pfad>`, `ssh:<host-alias>`,
`ssh-own:<uuid>` (in FileDeck angelegt), `proton:default`.

Fehler: ein Typ `Error { kind, message, hint }` (`crates/filedeck-core/src/error.rs`). `kind` ist eins
von NotFound, AlreadyExists, InvalidName, PermissionDenied, AuthRequired, HostKeyUnknown, HostKeyChanged,
Unreachable, Timeout, Cancelled, Unsupported, NotTransferable, NoSpace, Protocol, Io. `hint` ist der nächste
Schritt für den Nutzer (siehe Gestaltungsregel 7): ein englischer Text als Übersetzungsschlüssel mit
Werten (`Hint { key, params }`). Er wird im Provider gesetzt, weil nur dieser die Ursache kennt.
`tools/i18n-check.mjs` prüft, dass jeder Hinweis eine deutsche Übersetzung hat.

## 3. Provider-Schnittstelle

Stand nach M2 (`crates/filedeck-core/src/provider/mod.rs`):

```rust
#[async_trait]
pub trait StorageProvider: Send + Sync {
    fn id(&self) -> &SourceId;
    fn capabilities(&self) -> Capabilities;   // server_copy, server_move, trash, dir_size, checksum, terminal
    fn status(&self) -> SourceStatus;
    fn watch_status(&self) -> watch::Receiver<SourceStatus>;   // für die Quellenleiste
    async fn connect(&self) -> Result<()>;    // Operationen verbinden auch von selbst
    async fn disconnect(&self);
    async fn root(&self) -> Result<Locator>;  // Startordner: Home, /my-files

    fn list(&self, dir: &Locator) -> BoxStream<'_, Result<Vec<FileEntry>>>;  // in Paketen
    async fn stat(&self, at: &Locator) -> Result<FileEntry>;
    async fn mkdir(&self, parent: &Locator, name: &str) -> Result<FileEntry>;
    // Standard: eine leere Datei hochladen (Conflict::Fail); lokal direkt angelegt
    async fn create_file(&self, parent: &Locator, name: &str) -> Result<FileEntry>;
    async fn rename(&self, at: &Locator, new_name: &str) -> Result<()>;      // nie über einen bestehenden Namen
    async fn delete(&self, at: &Locator, mode: DeleteMode) -> Result<()>;   // Trash | Permanent

    async fn download(&self, at: &Locator, to: &Path, p: Progress, c: CancellationToken) -> Result<()>;
    async fn upload(&self, from: &Path, parent: &Locator, name: &str, on_conflict: Conflict,
                    p: Progress, c: CancellationToken) -> Result<FileEntry>;   // Conflict: Fail | Overwrite | Rename

    async fn server_copy(&self, at: &Locator, parent: &Locator, name: &str) -> Result<()> { unsupported }
    async fn server_move(&self, at: &Locator, parent: &Locator) -> Result<()> { unsupported }
    async fn dir_size(&self, at: &Locator) -> Result<u64> { unsupported }
    async fn checksum(&self, at: &Locator) -> Result<String> { unsupported }   // SHA-256, hex
    // „Terminal hier“ (D28): lokal eine Shell im Ordner, SFTP `ssh -t` mit tmux-Sitzung `filedeck`
    fn shell_at(&self, dir: &Locator) -> Option<ShellAt> { None }
    // Ziel eines Links, wie im Link geschrieben (Ordnerstatistik: Links nach außen)
    async fn read_link(&self, at: &Locator) -> Result<String> { unsupported }
}
```

Wer fragt (`Asker`) und wo die Geheimnisse liegen (`SecretCache`), bekommt ein Provider beim Anlegen.
Er braucht beides auch für Wiederverbindungen mitten in einer Operation, nicht nur beim ersten Verbinden.

- **Nie halb geschrieben:** Ein Upload schreibt in eine versteckte Datei `.<name>.filedeck-part-<id>`
  neben dem Ziel und benennt sie erst am Ende um (bei SFTP mit `posix-rename`, wo vorhanden). Bei Fehler
  oder Abbruch wird sie gelöscht. Listings blenden solche Dateien aus.

- **Transfers über lokale Dateien:** Up- und Download nehmen einen lokalen Pfad. Das passt zum
  Proton-CLI, das nur mit Dateien arbeitet, und macht jeden Weg gleich: lokal↔Remote direkt,
  Remote↔Remote über die Brücke. SFTP streamt intern in Blöcken und meldet Fortschritt.
- **Listings in Paketen** (etwa 500 Einträge), damit große Verzeichnisse sofort erscheinen. Jedes
  Listing hat eine Anfrage-ID; navigiert man weiter, wird es abgebrochen.
- **Vertrags-Tests:** eine generische Testsuite (`contract::run(provider, ordner, lokaler_ordner)`, Feature
  `contract`), die jeder Provider besteht: Umlaute und Leerzeichen in Namen, leere Ordner, Konflikt beim
  Anlegen, die drei Konfliktregeln beim Upload, Fortschritt, Umbenennen, Abbruch mitten im Upload ohne
  Reste, Kopieren und Verschieben auf dem Server, Prüfsumme und Ordnergröße (wo vorhanden), Löschen eines
  nicht leeren Ordners.

**Proton Drive (M4, `provider/proton/`):** jede Operation ein Aufruf des CLI (`cli.rs`: höchstens 3
gleichzeitig, Zeitlimit 60 s außer bei Transfers, Abbruch beendet den Prozess, Fehler aus stderr). Pfade
sind POSIX mit `\/` für einen Schrägstrich im Namen; ein nicht lesbarer Name wird durch die UID ersetzt
(`node.rs`). Jede Antwort setzt den Status (angemeldet, `NeedsUser(Login)`, nicht erreichbar).

## 4. Quellen und Status

`Registry` (`sources.rs`) vereint erkannte Quellen (ssh-config, lokale Orte, Proton) mit den Abweichungen aus
`sources.toml` (ausgeblendet, umbenannt, Startpfad, Reihenfolge) und den in FileDeck angelegten
Quellen. Ändern sich Erkennung oder Status, sendet sie `sources_changed` bzw. `source_status`.

Ids: `local:home`, `local:<pfad>` (XDG-Ordner, Lesezeichen), `local:mount:<pfad>`, `ssh:<alias>`,
`ssh-own:<uuid>`, `proton:default`, `rclone:<remote>`. Eine Quelle ist „neu“, bis der Nutzer sie gesehen hat (`seen.json` im Zustandsordner;
vor dem ersten „Quellen übernehmen“ ist alles neu, selbst angelegte Server nie). Ein gesehener Host, der aus
der ssh-config verschwindet, bleibt mit `Origin::Gone`, bis man ihn entfernt. Eine unlesbare
`sources.toml` wird nie überschrieben. Beobachtet werden mit `notify` die Ordner der ssh-config und
ihrer Includes, `~/.config` (user-dirs), `~/.config/gtk-3.0` und `~/.config/filedeck`; die Laufwerke
alle 5 s über `/proc/self/mountinfo` (inotify sieht dort nichts). Änderungen kommen gebündelt nach
300 ms Ruhe. Tauri sendet die neue Liste als Event `sources_changed`.

```
NotConnected ─(TCP-Test)→ Reachable / Unreachable
     │ öffnen
     ▼
 Connecting ──→ Ready
     │  └──→ NeedsUser(Password | HostKey | Login)  ── Antwort → Connecting
     └────→ Failed(Error)  ── „Erneut versuchen“ → Connecting
```

**SFTP (M2, `provider/sftp/`):** Ein Host aus der ssh-config wird bei jedem Verbinden mit `ssh -G <host>`
aufgelöst (`target.rs`). Das ist OpenSSHs eigene Lesart mit `Include`, `Match`, Wildcards und Vorgaben,
so sehen FileDeck und `ssh <host>` dasselbe. Je Host gibt es eine SSH-Verbindung mit einer SFTP-Sitzung,
Keepalive 30 s × 3, und höchstens 4 gleichzeitige Up- und Downloads. Lesende Operationen (`list`,
`stat`, `root`, `dir_size`, `checksum`) wiederholen sich einmal auf frischer Verbindung, wenn die alte
verloren ging. Schreibende tun das nie von selbst. Ein laufender Transfer meldet den Fehler und kann
wiederholt werden. Angemeldet wird in OpenSSHs Reihenfolge: Agent-Schlüssel (die in der Konfiguration
genannten zuerst), Schlüsseldateien, Keyboard-Interactive, Passwort (`connect.rs`). `known_hosts` liest
`known_hosts.rs` selbst (gehasht, `[host]:port`, Wildcards, `@revoked`), damit eine unlesbare Zeile nicht
die ganze Datei unbrauchbar macht.

**rclone (M6c, `provider/rclone/`, D29):** Jedes Remote der `rclone.conf` ist eine Quelle; alle teilen
sich einen `rclone rcd`, den FileDeck beim ersten Gebrauch als Kindprozess startet (`rcd.rs`): Unix-Socket
im privaten Ordner `$XDG_RUNTIME_DIR/filedeck-run` (0700), kein TCP-Port, `PR_SET_PDEATHSIG`, damit er mit
FileDeck endet; antwortet er nicht mehr, startet der nächste Aufruf ihn neu. Aufrufe sind HTTP/1.0-POSTs
mit JSON (Zeitlimit 90 s). Up-, Downloads und Kopien auf dem Server laufen als rclone-Job
(`_async`, eigene `_group`): Fortschritt aus `core/stats`, Abbruch über `job/stop`. Was ein Remote auf dem
Server kann, sagt `operations/fsinfo` (`Copy`, `Move`, `DirMove` → `Capabilities`); den Papierkorb kennt
FileDeck je Typ (Google Drive, OneDrive), endgültiges Löschen über einen Verbindungs-Parameter
(`NAME,use_trash=false:`). Fehlertexte von rclone werden zu Fehlerarten; eine abgelaufene Anmeldung wird
`AuthRequired` mit dem Befehl `rclone config reconnect NAME:` als Hinweis.

## 5. Rückfragen (`ask`)

Ein Mechanismus für alles, was den Nutzer braucht: Host-Key bestätigen, Passwort, Passphrase,
Keyboard-Interactive (2FA), Konflikt, „geändert – hochladen?“ (D16). Der Kern sendet das Event `ask { id, kind, … }` und wartet
asynchron. Die Oberfläche antwortet mit `answer(id, …)`. Bleibt eine Antwort aus, wartet nur der
betroffene Vorgang, alles andere läuft weiter.

**Passwörter (D5):** Passwort und Passphrase liegen bis zum Beenden nur im Speicher des laufenden
Programms (`secrecy`/`zeroize`), damit Wiederverbindungen ohne erneute Frage gehen. Sie werden nie
geschrieben und nie protokolliert. 2FA-Codes werden nicht gemerkt; eine Wiederverbindung mit 2FA fragt
erneut, und betroffene Transfers warten so lange.

## 5a. Öffnen entfernter Dateien (D16)

`open_default` lädt eine entfernte Datei nach `~/.cache/filedeck/open/<quelle>/<pfad>` und übergibt sie
an `xdg-open`. FileDeck beobachtet die Kopie (`notify`). Ändert sie sich, erscheint in der
Transfer-Leiste „geändert – hochladen?“; erst ein Klick legt einen normalen Upload-Job an (mit
Konfliktprüfung gegen den Stand am Ziel). Die Kopien werden beim Beenden behalten, solange eine Änderung
nicht hochgeladen ist, sonst gelöscht.

## 6. Transfer-Engine

```
Auftrag (Copy/Move, Quellen, Ziel) → Planung → Aufgaben je Datei → Scheduler → Ausführung → Events
```

1. **Planung:** Ordner werden rekursiv aufgelistet. Für jedes oberste Element prüft der Planer das Ziel
   auf Namenskonflikt und stellt bei Bedarf eine Rückfrage (Überschreiben, Überspringen, Beide behalten,
   jeweils mit „für alle“). Nicht übertragbare Einträge (Proton Docs) werden übersprungen und gemeldet.
2. **Weg wählen:** gleiche Quelle mit `server_copy`/`server_move` → serverseitig (SFTP: `rename`;
   Kopie über `copy-data`, oder `cp -r`, wenn für den Host Shell-Befehle erlaubt sind, D7; Löschen dann mit `rm -rf`, D22); lokal
   beteiligt → direkt; sonst → **Brücke** (D9): Datei für Datei nach `~/.cache/filedeck/bridge/<job>/`
   herunterladen, hochladen und lokal löschen. Vorher wird geprüft, ob Platz für die größten gleichzeitig
   laufenden Dateien frei ist. Das Verzeichnis räumt ein Guard nach jedem Ende auf (auch bei Fehler oder
   Abbruch) und zusätzlich der Programmstart.
3. **Scheduler:** begrenzte Parallelität je Quelle (lokal 8, SFTP 4 je Host, Proton 2), Reihenfolge der
   Warteschlange bleibt erhalten.
4. **Verschieben:** Die Quelle wird erst gelöscht, wenn die Kopie gelungen und geprüft ist (Größe;
   bei erlaubter Shell zusätzlich `sha256sum`; bei Proton Exit-Code und `stat`). Danach wird die Quelle
   endgültig gelöscht: Sie liegt geprüft am Ziel (D18).
5. **Events:** `job_updated` höchstens 10-mal pro Sekunde je Job; `dir_changed(source, dir)` nach jeder
   Schreiboperation, damit offene Panes nachladen.

Zustände: Waiting → Running → Done | Failed(Error) | Cancelled. „Erneut versuchen“ plant nur die nicht
erledigten Aufgaben neu.

**Umsetzung (M5, `transfer.rs`):** höchstens 2 Jobs und je Job 3 Dateien gleichzeitig. Die Frage
nach einem Konflikt kommt über `ask` (`Question::Conflict`, Antwort `Resolve`). Ein Ordner, den der
Job selbst angelegt hat, gilt beim Wiederholen als „hineinschreiben“ und löst keine Frage aus. Was
übertragen ist, merkt sich der Job, ein Wiederholen macht nur den Rest. Eine Brücke-Datei zählt halb
beim Herunterladen, halb beim Hochladen. `JobRequest.on_conflict` gibt die Antwort vorab (D16).
`open.rs` liefert zu jeder Quelle ihren Provider (einmal erzeugt, `forget` nach geänderten
Einstellungen), `opened.rs` beobachtet geöffnete entfernte Dateien (D16).

## 7. Kern ↔ Oberfläche

| Richtung | Mittel | Beispiele |
|---|---|---|
| UI → Kern | Tauri-Command | `sources`, `list` (mit Channel), `mkdir`, `make_file`, `rename`, `delete`, `open_default`, `transfer`, `cancel_job`, `retry_job`, `answer`, `diagnose`, `discover` |
| Kern → UI, laufend | Channel je Anfrage | Pakete eines Listings, Schritte der Diagnose |
| Kern → UI, Ereignisse | Event | `sources_changed`, `source_status`, `job_updated`, `dir_changed`, `ask` |

**Andere Programme (M9).** Mit `dragDropEnabled` nimmt Tauri jede Ablage, die Dateipfade trägt
(`text/uri-list`), der Seite weg und meldet sie als `onDragDropEvent`; das gilt auch für eigene
Ziehvorgänge lokaler Einträge, die ihre Pfade für andere Programme mitnehmen. Deshalb legt jede
Ablagezone beim `dragover` fest, was ein Ablegen tut (`armDrop` in `src/state/ui.ts`); ausgeführt wird
es beim `drop` der Seite oder bei Tauris Drop, mit den gemeldeten Pfaden aus der Quelle `local:system`
(ein lokaler Provider ab `/`, nicht in der Quellenleiste). Die Zwischenablage für Dateien läuft über GTK
im Haupt-Thread (`src-tauri/src/clipboard.rs`): `x-special/gnome-copied-files` und `text/uri-list` für
andere Programme, dazu ein eigener Stempel, an dem Einfügen erkennt, ob FileDecks Kopie noch die neueste ist.

Die Oberfläche hält ihren Zustand in kleinen Stores (`src/state/`: Quellen, Deck, Transfers,
Rückfragen, schwebende Elemente). `src/backend.ts` ist die einzige Stelle mit `invoke`/`listen`. Jede Funktion dort hat einen Mock,
damit die Oberfläche mit `vite` allein in der Vorschau läuft (wie bei CodeDeck).

## 8. Protokoll

`tracing`, Datei unter `~/.local/state/filedeck/filedeck.log` (rotierend). Protokolliert werden
Befehle, Aufrufe des Proton-CLI (ohne Umgebung) und Fehler. Passwörter, Passphrasen und Antworten auf
Keyboard-Interactive werden nie protokolliert.
