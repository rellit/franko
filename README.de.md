<p align="center">
  <img src="docs/design/logo.svg" width="72" height="72" alt="Franko-Logo">
</p>

<h1 align="center">Franko</h1>

<p align="center"><b>Deine Post, franko.</b><br>
Ein schlanker, schneller und vollständiger IMAP-Mailclient für Windows, Linux und macOS – in Rust mit Iced.</p>

<p align="center">
  <a href="https://franko-mail.org/">Anwenderhilfe</a> ·
  <a href="docs/konzept/KONZEPT.md">Konzept</a> ·
  <a href="docs/plan/ROADMAP.md">Roadmap</a> ·
  <a href="README.md">English</a>
</p>

![Franko Hauptfenster](docs/design/screens/franko-hauptfenster-hell.png)

> **Stand:** Version 1.0 wird vorbereitet (Meilenstein M15; S/MIME, OpenPGP und OAuth2 werden noch fertiggestellt). Noch nichts zum Herunterladen: Der Release-Workflow baut die Pakete – Windows-MSI (auch über winget), Linux-AppImage, `.tar.gz` und AUR `franko-bin`, macOS-`.dmg` –, sobald `v1.0.0` getaggt ist. Bis dahin [aus dem Quellcode bauen](#bauen). Änderungen: [CHANGELOG.md](CHANGELOG.md).

## Warum „Franko“?

**franko** (auch *franco*) ist ein alter Kaufmanns- und Postbegriff und bedeutet **„portofrei für den Empfänger“**. Er stammt vom italienischen *porto franco*, „Beförderung frei“, und steckt bis heute im Wort *frankieren*.

Genau das ist die Idee: Die Post kommt an, und du zahlst nichts. Franko ist freie Software unter der MIT-Lizenz – ohne Konto, ohne Tracking, ohne Werbung, externe Inhalte standardmäßig blockiert.

Und nebenbei steckt in *franco* auch *frank* – frei und offen. So sollte ein Mailprogramm mit deinen Daten umgehen.

Gesprochen **FRAN-ko**.

## Was Franko kann

- **Nur IMAP, dafür richtig:** implizites TLS, STARTTLS, SCRAM, PLAIN/LOGIN, OAuth2 (XOAUTH2/OAUTHBEARER), Client-Zertifikate; Versand per SMTP-Submission.
- **Sonderordner für Leute mit mehreren Clients:** Liegen `Sent` und `Gesendet` auf dem Server, zeigt Franko beide unter „Gesendet“ und schreibt in den Ordner, den du als Default festlegst.
- **Eine Aktionsleiste:** Archiv, Spam und eigene Verschiebe-Knöpfe mit Icon und Ziel – alles per Tastatur, mit Rückgängig statt Rückfragen.
- **Drei Bereiche nach Wahl:** Ordnerleiste links oder rechts, Liste und Vorschau nebeneinander oder untereinander, hell oder dunkel.
- **Threads, gemeinsamer Posteingang, Kontofarben, Drag & Drop, Mehrfachauswahl.**
- **Text- und HTML-Mails**, externe Bilder nur nach Freigabe.
- **Schreiben als Text oder Markdown**, versendet als Text + HTML; Signaturen je Identität; Rechtschreibprüfung mit den Wörterbüchern des Systems.
- **S/MIME und OpenPGP:** prüfen, entschlüsseln, signieren, verschlüsseln.

## Was Franko nicht ist

Kein Kalender, kein Adressbuch, keine Aufgaben, keine Plugins – nur Mail. Exchange/EWS, Microsoft Graph, Gmail-API, POP3 und JMAP sind in Version 1 nicht enthalten.

## Dokumentation

- **Anwenderhilfe (Deutsch und Englisch):** <https://franko-mail.org/> – Quellen in [`site/`](site/)
- **Konzept und Design:** [`docs/konzept/`](docs/konzept/), [`docs/design/`](docs/design/)
- **Roadmap und Meilensteine:** [`docs/plan/`](docs/plan/)
- **Architekturentscheidungen:** [`docs/adr/`](docs/adr/)

## Bauen

Voraussetzungen: Rust 1.98 oder neuer. Unter Linux zusätzlich die Entwicklungspakete für Wayland/X11, xkbcommon, D-Bus und fontconfig, z. B. unter Debian/Ubuntu:

```sh
sudo apt-get install pkg-config libxkbcommon-dev libwayland-dev libdbus-1-dev libfontconfig1-dev
```

```sh
cargo run -p franko-app                 # Franko starten (Debug-Build)
cargo run --release -p franko-app       # Release-Build
cargo test --workspace                  # Unit- und Headless-UI-Tests
cargo xtask licenses                    # Lizenzprüfung + target/licenses.html
cargo xtask icons                       # Programmsymbole in packaging/icons/ aus docs/design/logo.svg
```

Umgebungsvariablen: `FRANKO_PROFILE_DIR` legt Einstellungen, Daten und Cache unter einen Ordner (praktisch zum Testen); `FRANKO_LOG` setzt die Ausführlichkeit des Protokolls (z. B. `debug`). Die Protokolldatei liegt im Datenverzeichnis unter `logs/`.

## Lizenz

Franko steht unter der [MIT-Lizenz](LICENSE) und nutzt nur Abhängigkeiten mit permissiven Lizenzen. Die vollständige Liste wird beim Build erzeugt und im About-Dialog angezeigt.
