// German for the interface (see `i18n.ts`). Keys are the English texts exactly as in the code,
// `{name}` placeholders included. Technical terms stay: SFTP, SSH, Host-Key, Upload, Download (D12).

/** Nouns counted with `plural`: singular and plural. */
export const nouns: Record<string, [string, string]> = {
  file: ["Datei", "Dateien"],
  folder: ["Ordner", "Ordner"],
  transfer: ["Transfer", "Transfers"],
  source: ["Quelle", "Quellen"],
  item: ["Eintrag", "Einträge"],
};

export const de: Record<string, string> = {
  // Zones
  Sources: "Quellen",
  Deck: "Deck",
  Transfers: "Transfers",
  Local: "Lokal",
  "Servers (SSH)": "Server (SSH)",
  Cloud: "Cloud",
  "Connect source": "Quelle anbinden",
  "Open a source in the source bar to see its files here.": "Öffne eine Quelle in der Quellenleiste, um ihre Dateien hier zu sehen.",
  "Sources appear here once FileDeck has looked for them.": "Hier erscheinen die Quellen, sobald FileDeck nach ihnen gesucht hat.",
  "No transfers": "Keine Transfers",
  "Drag files onto another pane or onto a source to copy them.":
    "Zieh Dateien auf das andere Pane oder auf eine Quelle, um sie zu kopieren.",
  "Fold transfers": "Transfers zuklappen",
  "Show transfers": "Transfers zeigen",
  "Drag to resize, double-click for the default width": "Ziehen ändert die Breite, Doppelklick stellt die Standardbreite her",

  // Settings
  Settings: "Einstellungen",
  Close: "Schließen",
  Language: "Sprache",
  "As the system": "Wie das System",
  English: "English",
  Deutsch: "Deutsch",
  Appearance: "Aussehen",

  // Hints from the core (error.rs, provider/*.rs)
  "A name must not be empty and must not contain “/”.": "Ein Name darf nicht leer sein und kein „/“ enthalten.",
  "“{name}” already exists here.": "„{name}“ gibt es hier schon.",
  "You have no permission for “{path}” on this server.": "Du hast auf diesem Server keine Rechte für „{path}“.",
  "Servers have no trash: deleting here is for good.": "Server haben keinen Papierkorb: Löschen ist hier endgültig.",
  "The server has no SFTP. Ask its admin for “Subsystem sftp” in sshd_config.":
    "Der Server bietet kein SFTP. Bitte den Admin um „Subsystem sftp“ in der sshd_config.",
  "Shell commands are off for this server. Switch on “Allow shell commands” in its settings.":
    "Shell-Befehle sind für diesen Server aus. Schalte in seinen Einstellungen „Shell-Befehle erlauben“ ein.",
  "This server runs no shell commands. Switch off “Allow shell commands” for it.":
    "Dieser Server führt keine Shell-Befehle aus. Schalte „Shell-Befehle erlauben“ für ihn aus.",
  "This server does not answer like a shell. Switch off “Allow shell commands” for it.":
    "Dieser Server antwortet nicht wie eine Shell. Schalte „Shell-Befehle erlauben“ für ihn aus.",
  "The server could not run the command. Details: {detail}": "Der Server konnte den Befehl nicht ausführen. Einzelheiten: {detail}",
  "FileDeck does not run ProxyCommand. Use ProxyJump for “{host}” instead.":
    "FileDeck führt kein ProxyCommand aus. Nutze für „{host}“ stattdessen ProxyJump.",
  "{host} does not answer. Check the network, a VPN or a firewall.":
    "{host} antwortet nicht. Prüfe Netzwerk, VPN oder Firewall.",
  "{host} cannot be reached. Check the network, a VPN or a firewall.":
    "{host} ist nicht erreichbar. Prüfe Netzwerk, VPN oder Firewall.",
  "The name “{host}” cannot be resolved. Check the spelling or HostName.":
    "Der Name „{host}“ lässt sich nicht auflösen. Prüfe die Schreibweise oder HostName.",
  "Nothing answers on port {port} of {host}. Check the port (Hetzner Storage Boxes use 23).":
    "Auf Port {port} von {host} antwortet nichts. Prüfe den Port (Hetzner Storage Boxen nutzen 23).",
  "The jump host cannot reach {host} on port {port}.": "Der Jump-Host erreicht {host} auf Port {port} nicht.",
  "No SSH server answers on {host}, port {port}.": "Auf {host}, Port {port}, antwortet kein SSH-Server.",
  "The server's key has changed. This can be an attack. If the server was set up again, remove the old key with “ssh-keygen -R {host}” (known_hosts line {line}).":
    "Der Schlüssel des Servers hat sich geändert. Das kann ein Angriff sein. Wurde der Server neu aufgesetzt, entferne den alten Schlüssel mit „ssh-keygen -R {host}“ (known_hosts, Zeile {line}).",
  "The server's key is marked as revoked in known_hosts. FileDeck does not connect.":
    "Der Schlüssel des Servers ist in known_hosts als widerrufen markiert. FileDeck verbindet nicht.",
  "{host} accepted none of your keys and no password. It offers: {methods}.":
    "{host} hat keinen deiner Schlüssel und kein Passwort angenommen. Angeboten wird: {methods}.",
  "FileDeck needs the OpenSSH client (“ssh”) to read your SSH configuration.":
    "FileDeck braucht den OpenSSH-Client („ssh“), um deine SSH-Konfiguration zu lesen.",
  "Your SSH configuration has an error. Run “ssh -G {host}” in a terminal to see it.":
    "Deine SSH-Konfiguration enthält einen Fehler. „ssh -G {host}“ im Terminal zeigt ihn.",

  // M3: discovery, diagnosis, keys, sources.toml, writing ~/.ssh/config
  "“{path}” has an error and is not changed by FileDeck until it is fixed.":
    "„{path}“ enthält einen Fehler und wird von FileDeck nicht verändert, bis er behoben ist.",
  "“{value}” cannot be used here: no spaces, quotes or “#”.": "„{value}“ geht hier nicht: keine Leerzeichen, Anführungszeichen oder „#“.",
  "A name for a server must not contain “*”, “?” or “!”.": "Der Name eines Servers darf kein „*“, „?“ oder „!“ enthalten.",
  "~/.ssh/config already has a host “{name}”. Choose another name.": "In ~/.ssh/config gibt es schon einen Host „{name}“. Wähle einen anderen Namen.",
  "OpenSSH does not read the new entry as intended. ~/.ssh/config is unchanged.":
    "OpenSSH liest den neuen Eintrag nicht wie gedacht. ~/.ssh/config ist unverändert.",
  "The server's key was not confirmed. FileDeck does not connect without it.":
    "Der Schlüssel des Servers wurde nicht bestätigt. Ohne Bestätigung verbindet FileDeck nicht.",
  "Something answers on this port, but it is not an SSH server (it said {answer}). Check the port.":
    "Auf diesem Port antwortet etwas, aber kein SSH-Server (Antwort: {answer}). Prüfe den Port.",
  "You can read “{path}” but not write there.": "Du kannst „{path}“ lesen, aber dort nicht schreiben.",
  "This server runs no shell commands (SFTP only). Leave “Allow shell commands” off.":
    "Dieser Server führt keine Shell-Befehle aus (nur SFTP). Lass „Shell-Befehle erlauben“ aus.",
  "No ssh-agent answers. Keys with a passphrase then need it at every start of FileDeck.":
    "Kein ssh-agent antwortet. Schlüssel mit Passphrase brauchen sie dann bei jedem Start von FileDeck.",
  "“{path}” can be read by others; OpenSSH refuses such keys. Fix it with “chmod 600 {path}”.":
    "„{path}“ ist für andere lesbar; OpenSSH lehnt solche Schlüssel ab. Behebe es mit „chmod 600 {path}“.",
  "Your key is locked. Unlock it once with “ssh-add {path}”, or FileDeck asks for its passphrase.":
    "Dein Schlüssel ist gesperrt. Entsperre ihn einmal mit „ssh-add {path}“, sonst fragt FileDeck nach der Passphrase.",
  "No key for {host}: FileDeck will ask for the password. A key is more convenient and safer.":
    "Kein Schlüssel für {host}: FileDeck fragt nach dem Passwort. Ein Schlüssel ist bequemer und sicherer.",
  "This source comes from your system. FileDeck can hide it, but not remove it.":
    "Diese Quelle kommt aus deinem System. FileDeck kann sie ausblenden, aber nicht entfernen.",

  // M4: Proton Drive
  "Proton Drive is not signed in. Sign in to continue.": "Proton Drive ist nicht angemeldet. Melde dich an, um weiterzumachen.",
  "You have no permission for “{path}” in Proton Drive.": "Du hast in Proton Drive keine Rechte für „{path}“.",
  "Proton Drive cannot be reached. Check the network.": "Proton Drive ist nicht erreichbar. Prüfe das Netzwerk.",
  "The Proton Drive CLI cannot be started: {path}": "Das Proton-Drive-CLI lässt sich nicht starten: {path}",
  "Proton Drive does not answer. Check the network and try again.": "Proton Drive antwortet nicht. Prüfe das Netzwerk und versuche es erneut.",
  "The sign-in to Proton Drive did not finish.": "Die Anmeldung bei Proton Drive wurde nicht abgeschlossen.",
  "“{name}” is a Proton Docs document. It can only be opened in Proton Drive itself.":
    "„{name}“ ist ein Proton-Docs-Dokument. Es lässt sich nur in Proton Drive selbst öffnen.",
  "Proton Drive delivered no file for “{name}”.": "Proton Drive hat für „{name}“ keine Datei geliefert.",

  // M5: transfers
  "This source is not in the source bar any more.": "Diese Quelle ist nicht mehr in der Quellenleiste.",
  "This server is not in ~/.ssh/config any more.": "Dieser Server steht nicht mehr in ~/.ssh/config.",
  "{failed} of {total} items failed. Retry repeats only those.": "{failed} von {total} Einträgen sind fehlgeschlagen. „Erneut versuchen“ wiederholt nur diese.",
  "A folder cannot be copied or moved into itself.": "Ein Ordner lässt sich nicht in sich selbst kopieren oder verschieben.",
  "“{name}” was skipped: it already exists at the target.": "„{name}“ wurde übersprungen: Es gibt ihn am Ziel schon.",
  "Not enough free space for the transfer between the two sources: {need} needed in {path}, {free} free.":
    "Nicht genug freier Platz für den Transfer zwischen den beiden Quellen: {need} nötig in {path}, {free} frei.",
  "“{name}” is a link to a folder or a special file and was left out.": "„{name}“ ist ein Link auf einen Ordner oder eine Spezialdatei und wurde ausgelassen.",
  "The copy of “{name}” differs in size ({copy} instead of {original} bytes). The original was kept.":
    "Die Kopie von „{name}“ hat eine andere Größe ({copy} statt {original} Bytes). Das Original bleibt erhalten.",
  "The copy of “{name}” differs from the original. The original was kept.": "Die Kopie von „{name}“ weicht vom Original ab. Das Original bleibt erhalten.",
  "“{name}” could not be transferred.": "„{name}“ ließ sich nicht übertragen.",
  "No application opens this file.": "Keine Anwendung öffnet diese Datei.",

  // M6: Deck
  "One pane (F3)": "Ein Pane (F3)",
  "Two panes (F3)": "Zwei Panes (F3)",
  "Empty pane": "Leeres Pane",
  Path: "Pfad",
  "New folder": "Neuer Ordner",
  Reload: "Neu laden",
  Name: "Name",
  Size: "Größe",
  Modified: "Geändert",
  today: "heute",
  Open: "Öffnen",
  Rename: "Umbenennen",
  "Copy to the other pane": "Ins andere Pane kopieren",
  "Move to the other pane": "Ins andere Pane verschieben",
  "Copy to …": "Kopieren nach …",
  "Move to …": "Verschieben nach …",
  "Copy to {target}": "Kopieren nach {target}",
  "Move to {target}": "Verschieben nach {target}",
  "Move to trash": "In den Papierkorb",
  "Delete for good": "Endgültig löschen",
  Paste: "Einfügen",
  "Paste here": "Hier einfügen",
  Details: "Einzelheiten",
  "Fewer details": "Weniger Einzelheiten",
  "Try again": "Erneut versuchen",
  "Sign in to Proton Drive": "Bei Proton Drive anmelden",
  "The browser opens for the sign-in. FileDeck waits until it is done.": "Der Browser öffnet sich zur Anmeldung. FileDeck wartet, bis sie abgeschlossen ist.",
  "Connecting to {name} …": "Verbinde mit {name} …",
  "Loading {path} …": "Lade {path} …",
  Cancel: "Abbrechen",
  "Only hidden files here.": "Hier gibt es nur versteckte Dateien.",
  "This folder is empty.": "Dieser Ordner ist leer.",
  "(name not readable)": "(Name nicht lesbar)",

  // M6: source bar
  Ready: "Bereit",
  "Connecting …": "Verbinde …",
  "Needs you: sign in or confirm": "Braucht dich: anmelden oder bestätigen",
  "Not reachable or failed": "Nicht erreichbar oder Fehler",
  "Reachable, not connected": "Erreichbar, nicht verbunden",
  "Not connected": "Nicht verbunden",
  "Open on the left": "Links öffnen",
  "New file": "Neue Datei",
  "Copy path": "Pfad kopieren",
  "Open in file manager": "Im Dateimanager öffnen",
  "Folder statistics": "Ordnerstatistik",
  encrypted: "verschlüsselt",
  alias: "Verweis",
  "The sign-in to {remote} has run out. Renew it in a terminal: rclone config reconnect {remote}:": "Die Anmeldung bei {remote} ist abgelaufen. Erneuere sie im Terminal: rclone config reconnect {remote}:",
  "“{name}” is a Google Docs document. It can only be opened in the browser.": "„{name}“ ist ein Google-Docs-Dokument. Es lässt sich nur im Browser öffnen.",
  "rclone could not be started ({path}).": "rclone ließ sich nicht starten ({path}).",
  "rclone did not start in time.": "rclone ist nicht rechtzeitig gestartet.",
  "The cloud storage does not answer.": "Der Cloud-Speicher antwortet nicht.",
  "Lost the connection to rclone.": "Die Verbindung zu rclone ist abgerissen.",
  "rclone is not installed any more.": "rclone ist nicht mehr installiert.",
  "Statistics: {folder}": "Statistik: {folder}",
  "Directly in it": "Direkt darin",
  "{n} entries, {dirs} of them folders": "{n} Einträge, davon {dirs} Ordner",
  "Files in all": "Dateien insgesamt",
  "Folders in all": "Ordner insgesamt",
  Depth: "Tiefe",
  empty: "leer",
  "1 (flat)": "1 (flach)",
  "Space taken": "Belegter Platz",
  "Largest file": "Größte Datei",
  Links: "Verknüpfungen",
  "Other entries": "Andere Einträge",
  "{n} links point out of the folder": "{n} Verknüpfungen zeigen aus dem Ordner heraus",
  "{n} folders could not be read": "{n} Ordner ließen sich nicht lesen",
  "1 folder could not be read": "1 Ordner ließ sich nicht lesen",
  "1 link points out of the folder": "1 Verknüpfung zeigt aus dem Ordner heraus",
  "Counting … {n} folders read so far": "Zähle … bisher {n} Ordner gelesen",
  Stop: "Anhalten",
  "Open terminal here": "Terminal hier öffnen",
  "That did not work": "Das hat nicht geklappt",
  OK: "OK",
  "No terminal was found. Name one under Settings → Terminal.": "Kein Terminal gefunden. Trage eines unter Einstellungen → Terminal ein.",
  "The terminal “{name}” could not be started.": "Das Terminal „{name}“ ließ sich nicht starten.",
  "No file manager opens this folder.": "Kein Dateimanager öffnet diesen Ordner.",
  Terminal: "Terminal",
  "Program for “Open terminal here”. Empty: $TERMINAL, else the first one found.": "Programm für „Terminal hier öffnen“. Leer: $TERMINAL, sonst das erste gefundene.",
  "Lock to this source": "Pane sperren: Quelle bleibt",
  "Locked to this source: click to unlock": "Gesperrt auf diese Quelle – Klick entsperrt",
  "This pane is locked to {source}": "Dieses Pane ist auf {source} gesperrt",
  "Where should {source} open?": "Wo soll {source} geöffnet werden?",
  "Unlock and open here": "Entsperren und hier öffnen",
  "Both panes": "Beide Panes",
  "Drag to move the split, double-click to even it out": "Ziehen verschiebt die Teilung, Doppelklick teilt gleich",
  "Drag to the left for a second pane": "Nach links ziehen für ein zweites Pane",
  "Swap panes (Ctrl+F3)": "Panes tauschen (Strg+F3)",
  "Hide hidden files (Ctrl+H)": "Versteckte Dateien ausblenden (Strg+H)",
  "Show hidden files (Ctrl+H)": "Versteckte Dateien zeigen (Strg+H)",
  "Show the folders in between": "Ordner dazwischen zeigen",
  "Open on the right": "Rechts öffnen",
  "Left click": "Linksklick",
  "Several files here have this name: FileDeck cannot tell them apart and leaves them alone.": "Hier haben mehrere Dateien diesen Namen: FileDeck kann sie nicht unterscheiden und lässt sie unberührt.",
  "A document of the cloud service: open it in the browser; it is not copied.": "Ein Dokument des Cloud-Dienstes: im Browser öffnen; es wird nicht kopiert.",
  "Several files here are called “{name}”, which Google Drive allows. FileDeck cannot tell them apart: rename them in Google Drive, or merge them with: rclone dedupe {folder}": "Hier heißen mehrere Dateien „{name}“, was Google Drive erlaubt. FileDeck kann sie nicht unterscheiden: benenne sie in Google Drive um oder führe sie zusammen mit: rclone dedupe {folder}",
  "Middle click": "Mittelklick",
  Hide: "Ausblenden",
  "Allow shell commands": "Shell-Befehle erlauben",
  new: "neu",
  gone: "fehlt",
  "Show hidden sources": "Ausgeblendete Quellen zeigen",
  "Hide hidden sources": "Ausgeblendete Quellen verbergen",

  // M6: transfers
  Waiting: "Wartet",
  Running: "Läuft",
  Done: "Fertig",
  Cancelled: "Abgebrochen",
  Failed: "Fehler",
  "{first} and {n} more": "{first} und {n} weitere",
  move: "verschieben",
  copy: "kopieren",
  "{n} failed": "{n} fehlgeschlagen",
  "{n} skipped": "{n} übersprungen",
  "{n} running": "{n} laufen",
  "Clear finished": "Erledigte entfernen",
  "“{name}” changed – upload?": "„{name}“ geändert – hochladen?",
  Upload: "Hochladen",
  "Keep only here": "Nur hier behalten",

  // M6: dialogs
  Overwrite: "Überschreiben",
  Skip: "Überspringen",
  "Keep both": "Beide behalten",
  "“{name}” already exists": "„{name}“ gibt es schon",
  "In {target}": "In {target}",
  New: "Neu",
  Folder: "Ordner",
  There: "Vorhanden",
  "Overwriting a folder merges into it: files of the same name are replaced.":
    "Überschreiben führt die Ordner zusammen: Dateien gleichen Namens werden ersetzt.",
  "Same for the next {n}": "Genauso für die nächsten {n}",
  Passphrase: "Passphrase",
  Password: "Passwort",
  "Passphrase for {key}": "Passphrase für {key}",
  "Sign in to {who}": "Anmelden bei {who}",
  "That was not right. Please try again.": "Das war nicht richtig. Bitte noch einmal.",
  "Codes are not kept.": "Codes werden nicht gemerkt.",
  "FileDeck keeps it in memory until it ends, never on disk.": "FileDeck behält es bis zum Beenden im Arbeitsspeicher, nie auf der Platte.",
  "Sign in": "Anmelden",
  "Trust {host}?": "{host} vertrauen?",
  "FileDeck connects to this server for the first time. Compare the key with the one the server's admin gives you.":
    "FileDeck verbindet sich zum ersten Mal mit diesem Server. Vergleiche den Schlüssel mit dem, den dir der Admin des Servers nennt.",
  "Trusting writes the key into known_hosts, as ssh does.": "Vertrauen trägt den Schlüssel in known_hosts ein, wie ssh es tut.",
  "Trust and connect": "Vertrauen und verbinden",
  "Delete {what} for good?": "{what} endgültig löschen?",
  "Move {what} to the trash?": "{what} in den Papierkorb legen?",
  "This cannot be undone.": "Das lässt sich nicht rückgängig machen.",
  Move: "Verschieben",
  Copy: "Kopieren",
  "start folder": "Startordner",
  "Downloading to open …": "Wird zum Öffnen geladen …",
};
