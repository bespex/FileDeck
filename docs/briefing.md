# Projekt-Briefing: QuaiDeck (MVP v0.1)

## 1. Vision & Leitidee

QuaiDeck ist ein moderner, fokussierter Linux-Dateibrowser, der heterogene Speicherwelten unter einer
ruhigen, verlässlichen Oberfläche vereint. Statt entfernte Speicher durch fragile System-Mounts
(FUSE/SSHFS) wie lokale Festplatten aussehen zu lassen – was bei Latenzen, Verbindungsabbrüchen oder
CLI-basierten Cloud-Diensten oft zu Hängern führt – setzt QuaiDeck auf bewusste Kontrolle, Transparenz
und asynchrone Verlässlichkeit.

Wie an einem gut organisierten Hafen-Quai, an dem verschiedene Schiffe anlegen, docken hier lokale
Verzeichnisse, entfernte Server (SSH/SFTP) und verschlüsselte Cloud-Speicher (Proton Drive via CLI) an
einem Ort an. Auf dem Deck – der zentralen Arbeitsfläche – behält der Nutzer jederzeit den Überblick,
vergleicht Stände und steuert Transfers zwischen beliebigen Quellen, ohne zwischen Terminal-Fenstern und
verschiedenen Clients wechseln zu müssen.

## 2. Kernprinzipien für Design & UX

- **Ehrliche Asynchronität:** Die Oberfläche friert niemals ein. Langsame Verzeichnisabfragen oder
  Uploads zeigen klare, unaufdringliche Status- und Ladeindikatoren pro Speicherort.
- **Subtile Metaphorik:** Quai (Speicherquellen-Leiste) und Deck (Arbeitsfläche) strukturieren die
  Oberfläche; wo technische Eindeutigkeit gefragt ist (Transfers, Fehlerlogs, Pfade, Berechtigungen),
  gilt klare Fachsprache.
- **Reduktion auf das Wesentliche:** QuaiDeck ersetzt nicht den System-Dateimanager, sondern löst das
  gezielte Verwalten, Verschieben und Abgleichen zwischen lokalem System, eigenen Servern und
  Cloud-Backends.

## 3. Funktionaler Umfang (MVP v0.1)

### A. Speicher-Backends (einheitliche Abstraktionsschicht)

Alle Speicherorte hängen an einer gemeinsamen Schnittstelle (`StorageProvider`) mit mindestens diesen
asynchronen Operationen: Verzeichnis auflisten, Ordner erstellen, Umbenennen, Löschen, Datei
herunterladen, Datei hochladen.

- **Lokal:** direkter Zugriff auf Home-Verzeichnis und lokale Pfade.
- **Server (SSH/SFTP):** Hosts aus `~/.ssh/config` automatisch einlesen (inkl. SSH-Keys/ssh-agent),
  neue Verbindungen manuell anlegen.
- **Cloud (Proton Drive):** Anbindung über ein bestehendes CLI-Tool als asynchroner Prozess-Wrapper,
  inkl. Prüfung auf gültige Authentifizierung.

### B. UI-Layout (3 Zonen)

- **Links – Quai:** dauerhaft sichtbar, gruppiert nach Lokal, Server (SSH), Cloud. Statusindikator je
  Quelle (Verbunden/Bereit, Nicht verbunden, Authentifizierungs-/CLI-Fehler). Klick öffnet im aktiven
  Pane, Mittelklick/Kontextmenü im zweiten Pane.
- **Mitte – Deck:** Single-/Dual-Pane umschaltbar (Button, F3). Editierbare Pfadleiste (Breadcrumbs),
  Dateiliste (Name, Größe, Änderungsdatum), Basis-Aktionen (Ordner erstellen, Umbenennen, Löschen,
  Öffnen mit System-Standardanwendung). Dezente Ladeanzeige je Pane.
- **Rechts – Transfers & Status:** klappt bei laufenden Operationen auf oder zeigt ein Badge.
  Geordnete Warteschlange mit Quelle, Ziel, Fortschritt, Status (Wartet, Läuft, Abgeschlossen, Fehler);
  fehlgeschlagene Transfers erneut starten oder abbrechen.

### C. Cross-Provider-Transfers & Konfliktlösung

- **Drag & Drop** zwischen den Panes und von einem Pane auf eine Quelle im Quai.
- **Remote-zu-Remote** (z. B. SSH → Proton Drive) erscheint als ein Vorgang, läuft intern über ein
  temporäres lokales Arbeitsverzeichnis, das danach bereinigt wird.
- **Konfliktdialog** bei Namenskonflikten: Überschreiben, Überspringen, Beide behalten (umbenennen).

### D. Nicht Teil von v0.1

- Keine Datei-Viewer, Editoren oder Media-Player.
- Keine automatische Hintergrund-Synchronisation, keine Zeitpläne.
- Keine eigene Passwortverwaltung (System-SSH-Agent und bestehende CLI-Sessions).
