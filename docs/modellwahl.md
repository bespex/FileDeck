# Modellwahl je Schritt

Stand: 2026-11-30. Welche Arbeit ein starkes Modell braucht und wo ein schwächeres reicht.

| Stufe | Modell | Wofür |
|---|---|---|
| **stark** | Opus 5.5 oder Fable 5.2 | Entwurf, Nebenläufigkeit, Sicherheit, Fehlersuche ohne klare Spur, Gestaltungsurteil |
| **mittel** | Sonnet 5.5 | gut beschriebene Umsetzung nach Vorgabe, UI-Bausteine nach Muster, Tests |
| **einfach** | Haiku 5.5 | mechanische Arbeit mit eindeutigem Ergebnis, das ein Test sofort prüft |

Faustregel: Je teurer ein unbemerkter Fehler ist (Datenverlust, Hänger, Sicherheitslücke) und je
weniger Muster es schon gibt, desto stärker das Modell. Was ein schwächeres Modell baut, prüft danach
ein starkes im Review (`/code-review`), besonders bei M2, M5 und M8.

| Etappe | Schritt | Stufe | Warum |
|---|---|---|---|
| M1 | Tauri-/React-Gerüst, Workspace, Tailwind | einfach | Vorlage und Muster aus CodeDeck |
| M1 | `@bespex/themes` einbinden, Fensterrahmen mit ziehbaren Breiten | mittel | Muster aus CodeDeck übertragen |
| M1 | `FileEntry`, Fehlertyp, Trait `StorageProvider`, Capabilities | **stark** | prägt alle späteren Etappen; Fehler hier kosten überall |
| M1 | `LocalProvider`, Vertrags-Testsuite | mittel | klare Vorgabe in `docs/architektur.md` |
| M2 | SFTP mit `russh`: Agent, ProxyJump, Pool, Keepalive, Wiederverbinden | **stark** | asynchrone Netzwerkzustände, Abbrüche, wenig Beispiele |
| M2 | Host-Key-Prüfung | **stark** | sicherheitsrelevant |
| M2 | Gestreamte Übertragung mit Fortschritt und Abbruch | mittel | danach Review durch ein starkes Modell |
| M3 | Parser `~/.ssh/config` (Include, erste Fundstelle gewinnt, Wildcards) | mittel | Regeln stehen in `man ssh_config`; viele Testfälle |
| M3 | Erkennung lokal, Beobachtung mit `notify` | mittel | |
| M3 | Erreichbarkeitstest, Konfigurationsdateien | einfach | |
| M3 | Diagnosekette mit Ursache und Abhilfe | **stark** | Fehlerbilder richtig zuordnen, gute Hinweise formulieren |
| M3 | Parser für Eingabezeilen (`user@host:port`, `ssh -p …`) | einfach | durch Tabellentests vollständig prüfbar |
| M3 | Host-Block in `~/.ssh/config` schreiben | mittel | mit Sicherung; nie die echte Datei im Test |
| M4 | Prozess-Wrapper (Timeout, Abbruch, stdin zu) | mittel | Vorgaben in `docs/proton-cli.md` |
| M4 | JSON-Parser, Fixtures, nachgebautes CLI | einfach | |
| M4 | `ProtonProvider`, Login als Unterprozess | mittel | |
| M5 | Transfer-Engine: Planung, Scheduler, Brücke, Konflikte, Move-Sicherheit | **stark** | Nebenläufigkeit, Abbruch, Aufräumgarantie, Datenverlust möglich |
| M5 | Integrationstests der Engine | mittel | Szenarien vorgegeben |
| M6 | Gestaltung und Zusammenspiel der Zonen nach `docs/gestaltung.md` | **stark** | Urteil über Ruhe, Farbe und Hierarchie |
| M6 | Virtualisierte Liste, Breadcrumbs, Aktionen, Transfer-Leiste | mittel | bekannte Muster |
| M6 | Drag & Drop mit Shift und Aufklapp-Menü an der Quellenleiste, Tastatur- und Fokusmodell | mittel | knifflig, aber gut prüfbar |
| M6 | Übersetzungen, Symbole, kleine Texte | einfach | |
| M7 | Willkommensfenster und Assistenten | mittel | Muster aus CodeDeck `welcome.rs` |
| M7 | Texte der Fehlerhinweise und leeren Zustände | **stark** | kurz, richtig und hilfreich formulieren |
| M8 | Hänger und Wettlaufsituationen finden und beheben | **stark** | Fehlersuche ohne klare Spur |
| M8 | Testszenarien ausführen und protokollieren | mittel | |
| M8 | Paketierung (AppImage, .deb) | einfach | Vorlage aus CodeDeck |
