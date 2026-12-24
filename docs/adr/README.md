# Architekturentscheidungen (ADR)

Jede Grundsatzentscheidung, die das Konzept ergänzt oder davon abweicht, bekommt eine nummerierte Datei nach der [Vorlage](0000-vorlage.md). Status: *vorgeschlagen*, *angenommen*, *abgelöst durch NNNN*.

| Nr. | Titel | Status |
| --- | --- | --- |
| [0001](0001-entscheidungen-konzeptphase.md) | Entscheidungen aus der Konzeptphase | angenommen |
| [0002](0002-html-engine.md) | HTML-Engine: litehtml oder Blitz | vorgeschlagen – Entscheidungsvorlage (echte Mails, MPL-Frage) |
| [0003](0003-imap-bibliothek.md) | IMAP-Bibliothek: eigene Sitzungsschicht auf `imap-proto` | angenommen |
| [0004](0004-lizenzen-fundament.md) | Lizenzfunde im Fundament: Plattformpfade (`etcetera`) und CC0 in wgpu | angenommen |
| [0005](0005-virtualisierte-liste.md) | Virtualisierte Nachrichtenliste | angenommen |
| [0006](0006-drag-and-drop.md) | Drag & Drop: eigener Code, kein Datei-Drop unter Wayland | angenommen |
| [0007](0007-editor.md) | Editor: farbige Fehlermarkierung, eigenes Kontextmenü | angenommen |
| [0008](0008-rechtschreibpruefung.md) | Rechtschreibprüfung: System-APIs, Hunspell unter Linux | umgesetzt mit `libhunspell` (L2); MPL-Freigabe nicht nötig |
| [0009](0009-krypto.md) | OpenPGP mit rPGP, S/MIME mit `cms` | angenommen – offener Punkt: RSA-Advisory |
| [0010](0010-verbindungsschicht.md) | Verbindungsschicht: `franko-net`, eigener SMTP-Client, rustls mit ring | angenommen – offener Punkt: Post-Quanten-Schlüsselaustausch |
| [0011](0011-sync-engine.md) | Sync-Engine und Cache: Arbeits- und Push-Verbindung, Abgleich mit QRESYNC/CONDSTORE/UID-Vergleich, Cache-Ablage | angenommen |
| [0012](0012-statusleiste-und-schlanker-mailkopf.md) | Statusleiste, Vorrang für geöffnete Mails, schlanker Mailkopf mit „…“-Menü | angenommen |
| [0013](0013-oberflaeche-englisch.md) | Oberfläche auf Deutsch und Englisch: deutscher Text als Schlüssel, eigener Katalog | angenommen |
| [0014](0014-eigene-fensterleiste.md) | Eigene Fensterleiste mit Minimieren, Maximieren, Schließen; Systemleiste wählbar | angenommen |
| [0015](0015-kontakte.md) | Kontakte: kleines Adressbuch als vCard, Adressbücher des Systems (Linux, später macOS) | angenommen / Systemadressbücher vorgeschlagen |
| [0016](0016-autodiscovery-oauth2.md) | Autodiscovery mit hickory-resolver und roxmltree, OAuth2 (PKCE, Loopback) ohne `oauth2`-Crate | angenommen |
| [0017](0017-client-zertifikate-oauth2-tokens.md) | Client-Zertifikate mit `p12-keystore`, OAuth2-Tokens getrennt im Schlüsselbund, Erneuerung vor der Anmeldung | angenommen (Backend) |
| [0018](0018-infobereich-und-benachrichtigungen.md) | Infobereich und Benachrichtigungen: eigenes D-Bus unter Linux, `tray-icon`/`notify-rust` unter Windows und macOS | angenommen |
| [0019](0019-pakete-und-release.md) | Pakete und Release: WiX 5 ohne WixUI, appimagetool, hdiutil; Dateinamen und Kennungen | angenommen – AppImage-Laufzeit (libfuse, LGPL) freigegeben, AUR/winget automatisch |
| [0020](0020-krypto-passphrasen-und-versiegelte-entwuerfe.md) | Krypto in der App: Schlüssel passphrasegeschützt im Datenordner, Passphrase im Schlüsselbund; versiegelte Entwürfe vertraulicher Mails | angenommen |
| [0021](0021-wysiwyg-editor.md) | WYSIWYG-Editor zum Verfassen: eigenes Iced-Widget auf cosmic-text, Modell in `franko-core`, Bilder als `multipart/related` | angenommen |
| [0022](0022-cosmic-text-patch.md) | Gepatchtes cosmic-text 0.15 (`vendor/`, `[patch.crates-io]`): Stilwechsel mitten im Wort, bis Iced cosmic-text ≥ 0.16 mitbringt | angenommen |
| [0023](0023-openpgp-vollstaendig.md) | OpenPGP vollständig: Autocrypt in jeder Mail, Übernahme fremder Schlüssel nach Bestätigung, Suche in WKD/DANE/keys.openpgp.org, Veröffentlichen auf Klick, Lebenszeit des eigenen Schlüssels | angenommen |
| [0024](0024-mailto-links.md) | `mailto:`-Links: Anmeldung in Starter und MSI, Übergabe an ein laufendes Franko über Socket bzw. Named Pipe | angenommen – macOS offen |
| [0025](0025-linux-pakete-und-repository.md) | deb und rpm mit nFPM, gemeinsames Paket-Repository `rellit/packages` auf GitHub Pages | angenommen |
| [0026](0026-flatpak.md) | Flatpak aus dem fertigen Archiv, selbst gehostet unter `packages.rellit.de/flatpak` | Angenommen |
