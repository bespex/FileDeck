# FileDeck

Ein ruhiger Dateibrowser für Linux, der lokale Ordner, eigene Server (SSH/SFTP) und Proton Drive an
einem Ort zusammenbringt, ohne FUSE-Mounts. Links liegt die **Quellenleiste** mit allen Quellen und ihrem Status, in
der Mitte das **Deck** mit einer oder zwei Dateiansichten, rechts die **Transfers**. Dateien zieht man
zwischen beliebigen Quellen hin und her; Remote-zu-Remote läuft als ein Vorgang.

**Stand:** erstes Release v0.1.0 (`.deb` und AppImage unter Releases). Nutzbar sind lokale Ordner, SSH-Server, Proton Drive und rclone-Speicher in ein oder zwei Panes, mit Kopieren und Verschieben zwischen allen Quellen, Commander-Tasten und einem geführten Assistenten zum Anbinden von Servern. Es fehlen noch das geführte Anbinden von Cloud und lokalen Ordnern, das Willkommensfenster und die Stabilisierung (M7b, M7c, M8, siehe `ROADMAP.md`).

Release: Version in `src-tauri/tauri.conf.json`, `package.json` und `Cargo.toml` setzen, Text in `release-notes/<version>.md`, dann Tag `v<version>` pushen; `.github/workflows/release.yml` baut und veröffentlicht.

Entwickeln: `./run.sh` (installiert bei Bedarf und startet mit Hot-Reload; `--release` für einen optimierten Start). Tests: `cargo test --workspace`, SFTP gegen Docker mit `./tools/sftp-test.sh`.

| Thema | Dokument |
|---|---|
| Umfang v0.1 | `docs/briefing.md` |
| Aufbau des Programms | `docs/architektur.md` |
| Gestaltung | `docs/gestaltung.md` |
| Einrichtung und Anbinden von Quellen | `docs/einrichtung.md` |
| Entscheidungen | `docs/ENTSCHEIDUNGEN.md` |

Technik: Tauri 2, Rust, React, be spex kit. Lizenz: MIT (`LICENSE`). Teil der be-spex-Familie (CodeDeck, Tasqlet, Maillet …).
