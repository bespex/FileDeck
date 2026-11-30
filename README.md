# QuaiDeck

Aussprache: „Kai-Deck“ [ˈkaɪ̯dɛk]

Ein ruhiger Dateibrowser für Linux, der lokale Ordner, eigene Server (SSH/SFTP) und Proton Drive an
einem Ort zusammenbringt, ohne FUSE-Mounts. Links liegt der **Quai** mit allen Quellen und ihrem Status, in
der Mitte das **Deck** mit einer oder zwei Dateiansichten, rechts die **Transfers**. Dateien zieht man
zwischen beliebigen Quellen hin und her; Remote-zu-Remote läuft als ein Vorgang.

**Stand:** v0.1 in Arbeit. Nutzbar sind lokale Ordner, SSH-Server und Proton Drive in ein oder zwei Panes, mit Kopieren und Verschieben zwischen allen Quellen (M1–M6). Es fehlen noch Willkommensfenster und Assistent zum Anbinden neuer Quellen (M7) sowie Stabilisierung und Pakete (M8, siehe `ROADMAP.md`).

Entwickeln: `./run.sh` (installiert bei Bedarf und startet mit Hot-Reload; `--release` für einen optimierten Start). Tests: `cargo test --workspace`, SFTP gegen Docker mit `./tools/sftp-test.sh`.

| Thema | Dokument |
|---|---|
| Umfang v0.1 | `docs/briefing.md` |
| Aufbau des Programms | `docs/architektur.md` |
| Gestaltung | `docs/gestaltung.md` |
| Einrichtung und Anbinden von Quellen | `docs/einrichtung.md` |
| Entscheidungen | `docs/ENTSCHEIDUNGEN.md` |

Technik: Tauri 2, Rust, React, be spex kit. Lizenz: MIT (`LICENSE`). Teil der be-spex-Familie (CodeDeck, Tasqlet, Maillet …).
