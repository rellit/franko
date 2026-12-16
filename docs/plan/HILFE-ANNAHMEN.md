# Festlegungen der Anwenderhilfe, die das Konzept offenlässt

Die Anwenderhilfe in `site/` beschreibt den geplanten V1-Stand. An einigen Stellen nennt sie konkrete Namen, Kürzel oder Pfade, die das Konzept nicht vorgibt. Diese Liste macht sie sichtbar. Beim Umsetzen gilt: entweder genau so bauen, oder Hilfe und diese Liste im selben PR ändern. Erledigte Punkte abhaken.

## Bedienung

- [ ] Einstellungen öffnen mit **Strg+,** (macOS: Cmd+,); F1 öffnet die Hilfe zur aktuellen Ansicht (M14).
- [ ] Senden mit **Strg+Enter**; Fett/Kursiv/Link mit **Strg+B / Strg+I / Strg+K** im Modus *Formatiert* (M10).
- [ ] **Esc** beendet die Suche und stellt die vorherige Ansicht her (M09).
- [ ] Dialog **Über Franko** ist erreichbar (Ort, z. B. über das „…“-Menü, in M14 festlegen und in der Hilfe nennen).
- [x] Kontextmenü Konto: **Sonderordner …**, **Alle Ordner anzeigen** mit Häkchen (M07).
- [x] Kontextmenü Ordner (Rechtsklick, auch auf gemeinsame Ansichten): **Als Konversationen anzeigen** mit Häkchen (M06).
- [x] Konversationen (M06): Pfeil in der Thread-Zeile bzw. →/← klappt auf/zu; Ungelesen-Zahl als „2 neu“; eigene Antworten mit Markierung **Gesendet** und als „ich“/„Ich“; Vorschau als Verlauf, Klick auf eine Mail klappt sie auf/zu; **Einstellungen → Lesen**: **Mails als Konversationen zeigen**, **Eigene Antworten in Konversationen zeigen** (`settings.toml`: `[reading] threads`, `own-replies`, `thread-exceptions`) (`lesen/threads.md`).
- [x] Aktionen (M08): Namen in Leiste, Kontextmenü und Hilfe gleich (**Archivieren**, **Spam**/**Kein Spam**, **Löschen**, **Endgültig löschen**, **Gelesen umschalten**, **Markieren**, Menüeinträge mit Kürzel in Klammern); Hinweisleiste „N Nachrichten nach X verschoben“ mit **Rückgängig** und ×, 8 Sekunden; Rückfrage nur bei endgültigem Löschen, Verschieben zwischen Konten, Ordner löschen/leeren (**Enter**/**Esc**); Ordner-Kontextmenü **Neuer Unterordner …**, **Umbenennen …**, **Ordner löschen …**, **Abonnieren**/**Abbestellen**, **Alle als gelesen markieren**, **Leeren …** (nur Spam/Papierkorb), Name direkt im Menü; Mac: Rückschritt = Entf (`ordnen/aktionen.md`, `ordnen/sonderordner.md`, `referenz/tastenkuerzel.md`). Kürzel stehen in `settings.toml` unter `[keys]` (z. B. `archive = "E"`); die Einstellungsseite folgt mit M14.
- [ ] Postausgang erscheint im Ordnerbaum nur, wenn er etwas enthält; fehlgeschlagene Mails tragen die Server-Meldung (M10).
- [ ] Verfassen-Fenster schließen fragt **Verwerfen** / Entwurf behalten (M10).
- [x] Verschiebe-Knöpfe (M08): **Einstellungen → Aktionsleiste** mit **Knopf hinzufügen**, je Knopf Auge (ausblenden), ↑/↓ (Reihenfolge), Zahnrad (bearbeiten), × (entfernen); Felder **Bezeichnung**, **Ziel** („Rolle Archiv“ oder „Konto · Ordner“), **Icon** mit Suchfeld (Namen der eingebauten Lucide-Icons), **Kopieren statt verschieben**, **Zusätzlich als gelesen markieren**, **Bezeichnung neben dem Icon zeigen**. Alt+1 … Alt+9 folgen den sichtbaren Knöpfen. `settings.toml`: `[[toolbar.buttons]]` (`label`, `icon`, `target`, `copy`, `mark-read`, `show-label`, `hidden`) (`ordnen/verschiebe-knoepfe.md`).
- [x] Sonderordner-Seite (M07), erreichbar über **Einstellungen → KONTEN → <Konto> → Sonderordner**: Herkunft „\Sent vom Server“ / „Namensvorschlag“ / „Von dir zugeordnet“, Radio **Ziel**; statt eines Knopfs **Ordner hinzufügen** wie im Mockup **Weiteren Ordner einer Rolle zuordnen** mit Rolle, Ordner und **Zuordnen**; **Zugeordnete Ordner im Ordnerbaum nicht noch einmal zeigen**; **Standardziele auch am Server markieren** (gesperrt mit „Dein Server unterstützt das nicht.“ ohne METADATA); Abschnitt **Gemeinsame Ansicht** (Vorgabe Gesendet, Entwürfe). `settings.toml`: `[account.folders]` (`hide-assigned`, `mark-on-server`, `show-all`; je Rolle `[account.folders.sent]` usw. mit `added`, `removed`, `target`, nur wenn geändert), `[shared] roles` (`ordnen/sonderordner.md`).
- [ ] Sprache der Rechtschreibprüfung unten im Verfassen-Fenster; nicht installierte Sprachen als „nicht verfügbar“ markiert (M11).
- [ ] OpenPGP-Schlüssel: **Als überprüft markieren**, **Öffentlichen Schlüssel exportieren**, **An Mail anhängen**, **Exportieren → Mit privatem Schlüssel** (M12).
- [ ] OAuth2 mit eigenen Endpunkten unter **Server → Anmeldung → OAuth2 → Erweitert** (M13).
- [ ] Einstellung **Synchronisation** mit Abfrageintervall und Zahl der Verbindungen pro Konto (M03/M14). M03: Werte je Konto in `settings.toml` (`[account.sync]`: `prefetch-days` 30, `poll-interval-secs` 300, `max-connections` 2) und in der Engine wirksam; Hilfe nennt die Standardwerte und dass bei 1 Verbindung Push entfällt. Offen: die Einstellungsseite (M14).
- [x] Hinweise unter dem Konto in der Ordnerleiste: „Offline – Franko versucht es weiter“, „Anmeldung abgelehnt“ mit Knopf **Passwort eingeben**, „Zertifikat nicht vertrauenswürdig“ (M03, `hilfe/fehlerbehebung.md`).
- [x] Lesen (M04): Kopf mit **Details** / **Quelltext** (zweiter Klick zurück), **Als Datei speichern** im Quelltext; Anhangleiste: Klick öffnet, Pfeilsymbol **Speichern unter …**, **Alle speichern** (Namenskonflikt → „(2)“); eingebettete Mails per Klick auf „Weitergeleitete Nachricht“ aufklappen; Statuszeile mit Linkziel (`lesen/mails-lesen.md`).
- [x] **Einstellungen → Lesen** (M04, vorläufige Seite): **Als gelesen markieren** mit *Sofort beim Anzeigen*, *Nach 2 Sekunden*, *Nach 5 Sekunden*, *Nie automatisch*; **Schrift für Textmails** proportional oder feste Zeichenbreite (`settings.toml`: `[reading] mark-read`, `monospace`).
- [x] Mail-Fenster (M04): Knöpfe **Vorherige Mail** / **Nächste Mail**, ↑/↓ blättern in der Listenreihenfolge beim Öffnen, **Esc** schließt. Liste: Bild↑/Bild↓, Pos1/Ende (`referenz/tastenkuerzel.md`).
- [x] HTML (M05): Umschalter **HTML / Text** im Mailkopf (nur bei Mails mit HTML-Fassung); Leiste „Externe Inhalte wurden blockiert.“ mit **Einmal laden**, **Immer für diesen Absender**, **Immer für diese Domain**; eingebettete Bilder nicht doppelt in der Anhangleiste (`lesen/mails-lesen.md`, `lesen/bilder-und-datenschutz.md`).
- [x] **Einstellungen → Lesen** (M05): **Bevorzugte Fassung** *HTML* / *Nur Text*; **Externe Inhalte** *Nie automatisch* / *Vertrauenswürdige Absender* / *Immer*; **Freigegebene Absender** mit Entfernen (`settings.toml`: `[reading] prefer`, `external`, `[reading.approved] senders`, `domains`). „Nie automatisch“ lädt für ausdrücklich freigegebene Absender trotzdem. Die Regel pro Konto (`[account] images`) wirkt schon, ihre Einstellungsseite folgt mit M14.
- [x] Mail-Fenster mit eigener Aktionsleiste (M08): **Archivieren**, **Spam** bzw. **Kein Spam**, **Löschen**, **Gelesen umschalten**, **Markieren**; wirkt auf die Mail im Fenster, danach springt das Fenster zur nächsten Mail oder schließt sich (`erste-schritte/oberflaeche.md`, `ordnen/aktionen.md`).
- [ ] Bild-Vorschauen in der Anhangleiste (Konzept „Bild-Thumbnails“, `lesen/mails-lesen.md` nennt sie nicht mehr).
- [ ] Update-Hinweis beim Start, abschaltbar unter **Einstellungen → Allgemein** (M15).

## Einstellungsseiten (M14)

Allgemein · Darstellung · Konten · Sonderordner · Aktionsleiste · Lesen · Schreiben · Signaturen · Schlüssel & Zertifikate · Tastenkürzel · Erweitert. Inhalte siehe `site/src/content/docs/referenz/einstellungen.md`.

## Pakete und Pfade (M00, M15)

- [ ] winget-ID `rellit.Franko`, AUR-Paket `franko-bin`, Dateinamen `Franko-<Version>-x86_64.AppImage`, `Franko-<Version>.dmg`.
- [x] Datenpfade wie in `erste-schritte/installation.md` (Windows `%APPDATA%\Franko`, `%LOCALAPPDATA%\Franko`; Linux `~/.config/franko`, `~/.local/share/franko`, `~/.cache/franko`; macOS `~/Library/Application Support/Franko`, `~/Library/Caches/Franko`). M00: umgesetzt in `franko-app/src/paths.rs`; macOS-Daten (Cache-Datenbank) liegen in *Application Support*, die Hilfe ist angepasst (ADR 0004).
- [x] Schlüsselbund-Einträge beginnen mit „franko“. M02: Dienst `franko`, Benutzer `<Konto-ID>:imap|smtp`, Bezeichnung „franko: <Konto> (IMAP)“ (`franko-secrets`).
- [ ] Systemvoraussetzungen (Windows 10+, die zwei aktuellen macOS-Hauptversionen) nach M01 bestätigen.
