# Proton-Drive-CLI: Befunde für den Adapter

Stand: 2026-11-30 · untersucht: `~/apps/proton-drive` (ELF-Binary, ca. 97 MB)

## Befehle, die FileDeck braucht

| Operation | Aufruf |
|---|---|
| Auflisten | `fs list -j <pfad>` (`/` zeigt die Bereiche, eigener Bereich ist `/my-files`) |
| Metadaten | `fs info -j <pfad>` |
| Ordner anlegen | `fs create-folder <eltern> <name>` |
| Umbenennen | `fs rename <pfad> <neuer-name>` |
| Löschen | `fs trash <pfad>…` (Vorgabe, umkehrbar); endgültig nur über den Papierkorb: erst `fs trash`, dann `fs delete /trash/<name>` (`delete` nimmt nur Einträge im Papierkorb, und dort nur über den Namen; die UID nur bei unlesbarem oder mehrdeutigem Namen; geprüft) |
| Ordnergröße | `fs size -j <pfad>` → `{size, numberOfDescendants}`, zählt Inhalte im Papierkorb mit |
| Hochladen | `fs upload -f <strategie> -d <strategie> <lokal>… <eltern>` |
| Herunterladen | `fs download -f <strategie> -d <strategie> <pfad>… <lokaler-ordner>` |
| Kopieren/Verschieben innerhalb von Proton | `fs copy`, `fs move` (serverseitig, ohne Umweg über die Platte) |
| Anmelden | `auth login` (öffnet den Browser, Prozess muss bis zum Abschluss laufen) |

## Befunde

- **JSON:** `-j` liefert eine Liste von Knoten mit `uid`, `parentUid`, `type` (`file`/`folder`),
  `mediaType`, `creationTime`, `modificationTime` (ISO 8601), `totalStorageSize` und `activeRevision`.
- **Namen sind ein Ergebnis-Objekt** `{"ok": bool, "value": …}`: Lässt sich ein Name nicht
  entschlüsseln, ist `ok` falsch. Dann adressiert FileDeck den Knoten über seine `uid` (die das CLI als
  Pfadteil annimmt) und zeigt ihn als „(Name nicht lesbar)“ an.
- **Pfade:** POSIX-Pfade; ein `/` in Namen wird mit `\` maskiert.
- **Größe:** `activeRevision.claimedSize` ist die echte Dateigröße, `claimedModificationTime` das
  Änderungsdatum der Datei; beides liefern `fs info` und für normale Dateien auch `fs list`.
  `totalStorageSize` und `storageSize` sind die verschlüsselte Speichergröße (etwas größer). Fehlt
  `claimedSize` (Proton-Dokumente), zeigt FileDeck die Speichergröße mit `size_estimated`.
- **UIDs in Pfaden:** `/my-files/<uid>` erreicht einen Knoten auch ohne lesbaren Namen (geprüft).
- **Fehler:** Exit-Code 1, eine Zeile auf stderr, z. B. `Node not found: <name>` (geprüft). Der
  Wortlaut für „nicht angemeldet“ ist noch nicht gesehen; erkannt wird er an Wörtern wie „logged in“,
  „login“, „sign in“, „unauthorized“ (`cli.rs`, `about_login`).
- **Proton Docs/Sheets** (`mediaType application/vnd.proton.doc` …) werden beim Download übersprungen.
  FileDeck kennzeichnet sie und bietet sie nicht zum Transfer an.
- **Interaktive Rückfragen:** Ohne Strategie fragt das CLI bei Konflikten nach und würde hängen.
  FileDeck übergibt daher **immer** `-f` und `-d` und schließt stdin. Der eigene Konfliktdialog
  entscheidet vorher, und die Antwort wird so übersetzt: Überschreiben → `create-new-revision` (Upload einer Datei: die alte
  bleibt als Version, D35; `replace` nur, wenn ein Ordner im Weg ist, und legt die alte in den Papierkorb) bzw.
  `remove` (Download), Überspringen → `skip`, Beide behalten → `rename`. Für Ordner: `merge`.
- **Anmeldestatus:** Es gibt keinen eigenen Befehl dafür. Geprüft wird mit `fs list -j /my-files`
  (Timeout 15 s); ein Fehler mit Anmeldebezug bedeutet „nicht angemeldet“. Den genauen Text halten
  Fixture-Tests fest, sobald eine abgemeldete Ausgabe vorliegt.
- **Login ohne Terminal:** `auth login` lässt sich als Unterprozess starten. FileDeck zeigt dessen
  Ausgabe (Link, Hinweise) im Panel an und wartet auf das Ende.
- **Fortschritt:** Das CLI hat keine Fortschrittsausgabe. Beim Download wächst die Datei in einem
  Zwischenordner neben dem Ziel; FileDeck misst sie alle 300 ms. Beim Upload gibt es nur Beginn und Ende
  (die Transferzeile zeigt dann einen unbestimmten Balken).
- **Upload und Download benennen nach Datei:** Upload nimmt den lokalen Dateinamen, Download legt in
  einen Ordner. FileDeck legt deshalb einen Hardlink mit dem gewünschten Namen neben die Quelldatei bzw.
  lädt in einen versteckten Zwischenordner und benennt danach um.
- **Geschwindigkeit:** `fs list -j /my-files` braucht etwa 0,5 s, `/` etwa 0,14 s; der erste Aufruf
  nach dem Start (Anmeldeprüfung) etwa 2 s.
- **Bereiche von `/`:** my-files, devices, shared-by-me, shared-with-me, trash, albums, photos,
  photos-shared-by-me, photos-shared-with-me, photos-trash.
