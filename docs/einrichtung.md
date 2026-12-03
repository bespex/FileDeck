# Einrichtung, Auto-Konfiguration und Anbinden von Quellen

Stand: 2026-11-30 · Status: abgestimmt

Leitsatz wie in CodeDeck (KONZEPT 4.8): **FileDeck sieht selbst nach und zeigt das Ergebnis, statt zu
fragen.** Jeder Schritt lässt sich überspringen und später wieder aufrufen.

## 1. Erkennung (läuft bei jedem Start und auf Anstoß)

Alle Erkennungen laufen parallel, sind schnell (keine Netzwerkzugriffe außer dem optionalen
Erreichbarkeitstest) und liefern Vorschläge, keine fertigen Einträge.

| Bereich | Quelle der Erkennung | Ergebnis |
|---|---|---|
| Lokal | `$HOME`, XDG-Benutzerverzeichnisse (`user-dirs.dirs`), GTK-Lesezeichen (`~/.config/gtk-3.0/bookmarks`), eingehängte Datenträger (`/proc/self/mountinfo`, Filter auf `/media`, `/run/media`, `/mnt`) | Home und Lesezeichen vorgewählt, Datenträger als Vorschlag |
| Server | `~/.ssh/config` samt `Include`. Hosts ohne Wildcard werden Quellen, Wildcard-Blöcke vererben nur ihre Einstellungen. Ausgewertet werden `HostName`, `User`, `Port`, `IdentityFile`, `ProxyJump` | eine Quelle je Host, gruppiert wie in der Datei |
| Schlüssel | `SSH_AUTH_SOCK` (Agent da? wie viele Schlüssel?), Schlüsseldateien in `~/.ssh`, Rechte der Dateien | Hinweis je Host, ob ein passender Schlüssel verfügbar ist |
| Host-Keys | `~/.ssh/known_hosts` (auch gehashte Einträge) | Host bekannt oder beim ersten Verbinden zu bestätigen |
| Cloud | `proton-drive` im `PATH` und an üblichen Orten (`~/apps`, `~/.local/bin`, `~/bin`, `/opt`); ein in `config.toml` gesetzter Pfad hat Vorrang | Proton Drive mit Status: bereit, anmelden, CLI fehlt |
| Cloud (rclone) | `rclone` im `PATH` (und `~/.local/bin`, `~/bin`, `/usr/local/bin`), Remotes aus `rclone.conf` (`$RCLONE_CONFIG` oder `~/.config/rclone/rclone.conf`; nur Name und Typ, keine Zugangsdaten; verschlüsselte Konfiguration: keine) | eine Quelle je Remote unter „Cloud“, mit Typ; beim Start ein Blick je Remote, damit eine abgelaufene Anmeldung sofort am Punkt steht |
| Hilfsprogramme | `ssh-keygen`, `ssh-copy-id`, `xdg-open` | für Assistent und „Öffnen mit“ |

**Laufend:** FileDeck beobachtet `~/.ssh/config` (mit Includes) und die Liste der eingehängten Datenträger
(`notify`). Neue Hosts und Datenträger erscheinen in der Quellenleiste mit grünem „neu“. Ein entfernter Host bleibt
als „nicht mehr in ssh-config“ stehen, bis man ihn entfernt; er wird nie still gelöscht, weil an der
Quelle gemerkte Pfade hängen.

**Status ohne aufdringliches Verbinden:** Beim Start baut FileDeck keine SSH-Sitzungen auf. Ein optionaler,
günstiger Erreichbarkeitstest (TCP-Verbindung auf den Port, 3 s Timeout, höchstens 4 gleichzeitig) setzt
den Punkt auf „erreichbar“ oder „nicht erreichbar“. Hosts hinter `ProxyJump` werden nicht getestet. Verbunden
wird erst beim Öffnen.

## 2. Ersteinrichtung (Willkommensfenster, eine Seite)

Gleiches Muster wie CodeDecks Willkommensfenster: Blöcke mit Ergebnis, Status, Erläuterung, kopierbarem
Befehl und „Erneut prüfen“.

| Block | Was FileDeck zeigt und tut |
|---|---|
| **Lokal** | gefundene Orte mit Häkchen. Home ist immer dabei. |
| **Server** | „6 Hosts in ~/.ssh/config gefunden“, Liste mit Häkchen (vorgewählt: alle). Je Host ein Satz zum Schlüssel („Agent hat passenden Schlüssel“, „IdentityFile fehlt“). Knopf „Erreichbarkeit testen“. Hinweis, wenn kein ssh-agent läuft, samt Befehl. |
| **Cloud** | Proton Drive: Status und genau ein nächster Schritt: CLI-Pfad wählen, anmelden (startet `auth login`, der Browser öffnet sich) oder bereit. Nach dem Login prüft FileDeck von selbst nach. |
| **Aussehen** | `<sx-appearance>` mit Farbthema und Stil, Vorgabe Graphit mit Stil „Ruhig“ und Effekten „Reich“ (D33). |

Am Ende steht „Quellen übernehmen“. Danach ist das Fenster über *Einstellungen → Einrichtung* wieder
erreichbar. Ein Tutorial ist für v0.1 nicht vorgesehen; stattdessen steht in leeren Zuständen jeweils ein
Satz mit nächstem Schritt („Zieh Dateien auf eine Quelle in der Quellenleiste, um sie dorthin zu kopieren“).

## 3. Assistent „Quelle anbinden“ (schwebendes Panel)

### 3.1 SSH/SFTP

**Eingabe:** ein einziges Feld, das versteht, was man ohnehin kopiert hat: `user@host`, `user@host:port`,
`sftp://user@host:port/pfad`, eine ganze Zeile `ssh -p 2222 -i ~/.ssh/key user@host` oder den Namen eines
Hosts aus der ssh-config. Daneben aufklappbar die Einzelfelder. Als Vorlage gibt es **Hetzner Storage
Box**: Port 23, Benutzer `uXXXXX`, nur SFTP, keine Shell.

**Diagnosekette:** Sie läuft Schritt für Schritt sichtbar. Jeder Schritt zeigt Häkchen, Fehler oder
„braucht dich“, und im Fehlerfall Ursache und Abhilfe:

| Schritt | Fehler → Abhilfe |
|---|---|
| Name auflösen | DNS-Fehler → Schreibweise prüfen, `HostName` setzen |
| TCP zum Port | Zeitüberschreitung/verweigert → Port, Firewall, VPN; Hinweis auf Port 23 bei Storage Box |
| SSH-Kennung | kein SSH-Dienst → falscher Port |
| Host-Key | unbekannt → Fingerabdruck (SHA256) zeigen, bestätigen, in `known_hosts` eintragen; **geändert → rot, keine Verbindung**, Hinweis auf `ssh-keygen -R` |
| Anmeldeverfahren | Server bietet nur Passwort an → Passwort abfragen oder Schlüssel einrichten (siehe unten); Agent gesperrt → `ssh-add`; Schlüsseldatei mit zu offenen Rechten → `chmod 600` |
| SFTP-Subsystem | fehlt → Server-Konfiguration (`Subsystem sftp`), Text zum Weitergeben |
| Probe-Listing | Startverzeichnis lesen, Schreibrecht testen (anlegen und löschen einer Probedatei, nur auf Wunsch) |

Die Diagnose nutzt **nur SSH und SFTP, nie Shell-Befehle auf dem Server**. Das ist nötig für Storage
Boxen und Server ohne Shell. Am Ende bietet der Assistent den Schalter „Shell-Befehle erlauben“ an
(D7, Vorgabe aus). Eingeschaltet prüft er einmal mit `true`, ob eine Shell antwortet, und nennt, was
dadurch schneller wird (Kopien auf dem Server, Ordnergrößen, Prüfsummen).

**Passwort, Passphrase, 2FA (D5):** Bietet der Server nur Passwort oder Keyboard-Interactive (z. B.
2FA) an oder ist der Schlüssel mit einer Passphrase gesperrt und nicht im Agent, fragt FileDeck danach.
Passwort und Passphrase hält es bis zum Beenden im Arbeitsspeicher, damit Wiederverbindungen ohne
Rückfrage laufen, nie auf der Platte. Daneben steht der Hinweis, dass ein Schlüssel im Agent bequemer
und sicherer ist.

**Schlüssel einrichten (D37):** Hat man nur ein Passwort, richtet FileDeck einen Schlüssel in **einem
Terminal-Lauf** ein. Das Panel erklärt vorher, was im Terminal geschieht und wonach es fragt, und zeigt die
Befehle (auch zum Kopieren):

1. Schlüssel erzeugen: `ssh-keygen -t ed25519 -f ~/.ssh/filedeck_<name>` (übersprungen, wenn es ihn schon
   gibt). Das Terminal fragt nach einer Passphrase; sie schützt den Schlüssel, leer lassen ist bequemer.
2. Schlüssel auf den Server bringen: `ssh-copy-id -i ~/.ssh/filedeck_<name>.pub …`, bei Storage Boxen mit
   `-p 23 -s`. Der Server fragt einmal nach dem Passwort.
3. Läuft ein ssh-agent: `ssh-add ~/.ssh/filedeck_<name>`, damit die Passphrase nicht bei jeder Verbindung
   nötig ist.

Vor jedem Schritt steht im Terminal ein Satz in der Sprache der App, was gleich passiert. Das Panel zeigt,
bei welchem Schritt das Terminal ist (das Skript schreibt ihn in eine Statusdatei), und meldet Erfolg oder,
woran es scheiterte. Am Ende wartet das Terminal auf Enter. Danach läuft die Diagnose von selbst erneut;
der neue Schlüssel wird beim Speichern als `IdentityFile` übernommen. Passphrase und Passwort sieht FileDeck
nie.

**Speichern:** Wahl zwischen
- *in FileDeck* (Vorgabe): `~/.config/filedeck/sources.toml`, ohne Geheimnisse;
- *in ~/.ssh/config*: als neuer `Host`-Block, vor dem ersten `Host *` bzw. `Match all` (sonst gewännen
  dessen Vorgaben, in der ssh-config gilt der erste Wert), sonst am Ende. Die Vorschau zeigt Block und
  Stelle. Vorher entsteht eine Sicherung `~/.ssh/config.filedeck-<zeit>.bak`. Danach liest OpenSSH die
  Datei zur Kontrolle (`ssh -F … -G <name>`); stimmt der Host nicht, kommt die Sicherung zurück. So kann
  man den Host danach auch im Terminal mit `ssh <name>` nutzen.

### 3.2 Proton Drive

1. `proton-drive` suchen (siehe Erkennung). Fehlt es: Pfad wählen oder Weg zur Installation zeigen.
2. Anmeldung prüfen (`fs list -j /my-files`). Fehlt sie: „Anmelden“ startet `auth login` als
   Unterprozess und zeigt seine Ausgabe im Panel. Der Browser öffnet sich, und FileDeck wartet auf das Ende
   und prüft dann erneut. Ein Terminal ist nicht nötig.
3. Startordner wählen, Vorgabe `/my-files`. Die übrigen Bereiche (`/shared-with-me`, `/trash` …) sind
   als Unterordner der Quelle erreichbar. Einzelheiten zum CLI: `docs/proton-cli.md`.

### 3.3 rclone-Speicher (D36)

FileDeck legt keine Zugangsdaten an (D29). Der Assistent fragt nach dem Typ (Google Drive, OneDrive, Dropbox,
S3 wie Hetzner Object Storage, WebDAV/Nextcloud, anderer) und einem Namen, zeigt den passenden Befehl
(`rclone config create <name> <typ>` oder `rclone config`) und startet ihn auf Wunsch geführt im Terminal,
mit derselben Führung wie beim Schlüssel. Bei Diensten mit Browser-Anmeldung öffnet rclone den Browser.
Sobald das Remote in `rclone.conf` steht (FileDeck beobachtet die Datei), bietet das Panel „Öffnen“ an.
Eine abgelaufene Anmeldung repariert `rclone config reconnect <name>:` im Terminal. Fehlt `rclone`, zeigt
das Panel den Weg zur Installation.

### 3.4 Lokaler Ordner (D38)

Ein beliebiger Ordner wird über die Ordnerwahl (D39) eine eigene Quelle unter „Lokal“, gespeichert in
`sources.toml`.

### 3.5 Prüfen und reparieren

Jede Server-Quelle hat im Kontextmenü „Prüfen und reparieren …“: dasselbe Panel mit der Diagnosekette für
diese Quelle, den Knöpfen zur Abhilfe und dem Schlüssel-Einrichten. Eigene Server lassen sich dort auch
bearbeiten und entfernen.

## 4. Konfiguration auf der Platte

| Datei | Inhalt |
|---|---|
| `~/.config/filedeck/config.toml` | Aussehen, Pfad zum Proton-CLI, Parallelität. Drag & Drop kopiert, mit Shift verschiebt es (fest, keine Einstellung) |
| `~/.config/filedeck/sources.toml` | eigene Quellen, Reihenfolge und Ausblendungen der erkannten Quellen, Startpfade, „Shell-Befehle erlauben“ je Host (D7), Ziele (`[[target]]`: Quelle, Pfad, Name; D48) |
| `~/.local/state/filedeck/` | `ui.json` (Fensteraufteilung, Breiten), `seen.json` (gesehene Quellen, für „neu“), zuletzt geöffnete Pfade je Quelle, Protokoll |
| `~/.cache/filedeck/bridge/` | temporäre Dateien der Remote-zu-Remote-Brücke (nach jedem Job und beim Start aufgeräumt; D9) |
| `~/.cache/filedeck/open/` | Kopien entfernter Dateien, die mit der Standard-Anwendung geöffnet wurden (D16) |

Erkannte Quellen werden nicht kopiert, sondern bei jedem Start neu gelesen. `sources.toml` merkt sich
nur, was der Nutzer daran geändert hat (ausgeblendet, umbenannt, Startpfad). So bleibt `~/.ssh/config`
die einzige Wahrheit für Host-Daten. Plant das kit `bespex-desktop` (Konfiguration, Einzelinstanz), wird
es übernommen, sobald es da ist.
