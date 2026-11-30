# Technologie-Entscheidung

Stand: 2026-11-30 · Status: freigegeben 2026-11-30

## Tauri 2 (Rust-Kern) + React 19 / TypeScript / Tailwind 4 + be spex kit

Gleicher Stack wie CodeDeck: Themes (`@bespex/themes`), künftige Bausteine (`@bespex/ui`, `bespex-desktop`)
und Erfahrungen lassen sich direkt übernehmen. Vorher stand hier Svelte 5; geändert am 2026-11-30
wegen der Einheitlichkeit mit den anderen be-spex-Apps.

Vorgaben: schnell, moderne und vielseitige Oberfläche, kein Python.

| Schicht | Wahl | Warum |
|---|---|---|
| Kern, Provider, Transfer-Engine | Rust, `tokio` | nativ schnell, echte Nebenläufigkeit, Abbruch über `CancellationToken`, kein GC |
| SSH/SFTP | `russh` + `russh-sftp` | rein in Rust und asynchron, spricht ssh-agent über `SSH_AUTH_SOCK` |
| `~/.ssh/config` | `ssh2-config` oder eigener Parser, beobachtet mit `notify` | `Host`, `HostName`, `User`, `Port`, `IdentityFile`, `ProxyJump` |
| Proton Drive | `proton-drive` CLI (Pfad konfigurierbar, gefunden unter `~/apps/proton-drive`) über `tokio::process` mit `--json`, Timeout und Abbruch | JSON-Ausgabe, eingebaute Konfliktstrategien, schnell (Auflisten ca. 0,6 s); Einzelheiten in `docs/proton-cli.md` |
| Oberfläche | React 19 + TypeScript + Vite + Tailwind 4, Symbole `lucide-react` | wie CodeDeck, frei gestaltbar (3 Zonen, Badges, Dialoge) |
| Farbthemen und Stile | `@bespex/themes` | Rollen `--sx-*`, Auswahl `<sx-appearance>`, siehe `docs/gestaltung.md` |
| Große Verzeichnisse | virtualisierte Liste (`@tanstack/react-virtual`) | nur sichtbare Zeilen im DOM, flüssig auch bei 50.000+ Einträgen |
| Kern ↔ UI | Tauri-Commands + Events/Channels | Listings und Fortschritte werden gestreamt, nicht abgefragt |
| Öffnen mit Standard-App | `tauri-plugin-opener` | ruft `xdg-open` auf |

Auf diesem Rechner ist alles schon vorhanden: WebKitGTK 4.1 (2.52), GTK 3, libsoup 3, Rust 1.98,
Node 22. Paketverwaltung ist `npm` wie in CodeDeck.

## Verworfene Alternativen

- **Rust + GTK4/libadwaita:** fügt sich am besten in GNOME ein und ist sehr schnell. Dafür ist die
  Oberfläche weniger frei gestaltbar, Drag & Drop zwischen eigenen Widgets mühsam und die Iteration
  langsam (gtk4-rs mit Ownership-Zwängen in Callbacks). Zweite Wahl, falls ein natives GNOME-Gefühl
  wichtiger ist als gestalterische Freiheit.
- **C++ / Qt 6 (QML):** schnell und vielseitig, aber C++ ist für Netzwerk- und Prozess-Code fehleranfälliger.
  Die Rust-Anbindung über cxx-qt ist noch umständlich.
- **Slint / iced (reines Rust-UI):** schnell, aber noch ohne ausgereifte Tabellen, Virtualisierung und
  Drag & Drop.
- **Electron:** zu schwer (eigenes Chromium und Node zur Laufzeit).

## Bekanntes Risiko

WebKitGTK rendert etwas langsamer als Chromium. Ausgeglichen wird das durch die virtualisierte Liste
und dadurch, dass alle teuren Arbeiten im Rust-Kern laufen und die UI nur fertige Daten anzeigt.
Gemessen wird in M5 mit einem Verzeichnis von 50.000 Einträgen.
