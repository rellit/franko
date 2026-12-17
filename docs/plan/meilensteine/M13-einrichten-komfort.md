# M13 – Einrichten-Komfort: Autodiscovery, OAuth2, Client-Zertifikate

**Ziel:** Konten bekannter Anbieter sind mit Adresse und Passwort (oder Browser-Anmeldung) in einer Minute eingerichtet; Client-Zertifikate funktionieren.

**Voraussetzungen:** M02 · **Konzept:** Konten, Anmeldung und Sicherheit (Autodiscovery, OAuth2)

## Umfang

- `franko-discovery`: Reihenfolge laut Konzept – (1) Autoconfig des Anbieters (`autoconfig.<domain>`, dann `/.well-known/autoconfig/`), (2) Thunderbird-ISPDB, (3) MX auflösen und Hoster in der ISPDB nachschlagen, (4) DNS-SRV nach RFC 6186 (`hickory-resolver`), (5) Raten (`imap.`, `mail.`, `smtp.`) mit Test-Verbindung; jede Quelle mit Zeitlimit; Ergebnis immer anzeigen und editierbar; nur per HTTP geladene Konfigurationen als unsicher markieren.
- Assistent: E-Mail + Passwort → Vorschlag → „Verbindung testen“ → fertig; manuelle Eingabe jederzeit.
- OAuth2 (`oauth2`): Authorization Code + PKCE mit System-Browser und Loopback-Redirect; SASL `OAUTHBEARER` und `XOAUTH2`; Token-Erneuerung; Tokens im Schlüsselbund. Generisch mit konfigurierbaren Endpunkten und Client-ID; vorkonfigurierte Anbieter erst nach Registrierung (siehe Offene Punkte). App-Passwörter bleiben der Weg ohne OAuth.
- Client-Zertifikate (TLS-Client-Auth, SASL `EXTERNAL`) als PKCS#12 oder PEM.

## Abnahmekriterien

- [x] Autoconfig-XML-Fixtures (inkl. kaputter) werden korrekt bzw. fehlertolerant gelesen (Unit). *(`franko-discovery`, Unit-Tests in `autoconfig.rs`)*
- [x] Lokaler Test-HTTP-Server mit Autoconfig + lokaler DNS-Resolver mit SRV-Einträgen → Assistent schlägt die richtigen Server vor (Integration). *(Suche: `crates/franko-discovery/tests/discovery.rs` mit lokalem HTTP- und UDP-DNS-Server; Übernahme in den Assistenten: `crates/franko-app/tests/account_wizard.rs::discovered_settings_fill_the_form` mit eingespieltem Ergebnis, ohne Netz)*
- [x] Vorschlag mit unverschlüsselter Verbindung wird nur mit ausdrücklicher Bestätigung übernommen. *(`account_wizard.rs::unencrypted_proposal_needs_confirmation`)*
- [x] OAuth2-Ablauf gegen einen lokalen Test-Autorisierungsserver: Login, Token, IMAP-Anmeldung mit `OAUTHBEARER` (Dovecot mit OAuth2-Passdb oder Mock), Token-Erneuerung (Integration). *(gegen Mock: `crates/franko-discovery/tests/oauth.rs`, `crates/franko-imap/tests/sync.rs`; Assistent: `account_wizard.rs::oauth2_needs_sign_in_and_stores_tokens`)*
- [ ] Client-Zertifikat-Anmeldung gegen Dovecot mit Test-CA (Integration). *(Test `client_certificate_with_external` geschrieben, ohne Docker nie gelaufen – siehe Offene Punkte; gegen Mock-Server und als Unit-Test in `franko-app/src/access.rs` geprüft)*

## Tests

Unit (Parser), Integration (lokaler HTTP-/DNS-/OAuth-Server), manuelle Prüfung mit echten Anbietern.

## Anwenderhilfe

`erste-schritte/konto-einrichten.md` (automatisch), `sicherheit/anmeldung-und-zertifikate.md` (OAuth2, Client-Zertifikate).

## Manuelle Prüfung

Gmail und Outlook.com per OAuth2 über IMAP (nicht deren eigene APIs), GMX/Web.de, Posteo, mailbox.org, eigener Server.

## Offene Punkte

- OAuth2-Client-IDs bei Google und Microsoft registrieren (Maintainer). Google verlangt für den IMAP-Scope eine Verifizierung der App; Zeitbedarf einplanen. Bis dahin: Meldet die Autoconfig OAuth2, schlägt der Assistent die Anmeldung mit (App-)Passwort vor und weist auf OAuth2 mit eigener Registrierung hin.
- Stand Oberfläche: Assistent mit Suche (**Weiter**) und **Manuell einrichten**, Quelle und Hinweis bei HTTP-Konfiguration, OAuth2-Abschnitt mit **Im Browser anmelden**, Client-Zertifikat je Server (geschützte Dateien behalten ihren Pfad, ungeschützte Schlüssel werden zur geschützten PKCS#12-Kopie unter `<Daten>/client-certs`). Kontoseite mit Abschnitt **SERVER**: **Server ändern …** (auch „Vertrauenswürdige Zertifikate“ entfernen) und **Konto entfernen** (Nachfrage in der Seite; löscht Cache, Postausgang, Schlüsselbund-Einträge, Zertifikatskopie). Engine, Postausgang und Größenabfrage laden den Zugang über `franko_app::access` (Passwort, OAuth2-Token, Client-Zertifikat); der Postausgang erneuert ein abgelehntes OAuth2-Token einmal.
- Die Suche selbst läuft im Assistenten nicht gegen lokale Server (die Adresse ist fest `SystemNet`); der Pfad „Weiter → Suche → Formular“ ist im Assistenten nicht automatisiert geprüft (nur Suche und Übernahme getrennt). Die manuelle Prüfung mit echten Anbietern steht aus.
- Stand Backend (ADR 0017): OAuth2 (`oauth::start_authorization`, `tokens::TokenStore`, OAUTHBEARER/XOAUTH2 in IMAP und SMTP, Erneuerung in der Sync-Engine), Client-Zertifikate (`franko_net::ClientIdentity`, EXTERNAL), Integrationstests für Autodiscovery (lokaler HTTP- und UDP-DNS-Server) und OAuth2 (lokaler Anmeldeserver, Mocks). Assistent und Einstellungen fehlen noch; damit auch die Bestätigung unverschlüsselter Vorschläge (`Proposal::unencrypted()`, `Source::insecure()` sind da).
- Dovecot „cert“ (`tests/dovecot/cert.conf`, Port 13993, Test `client_certificate_with_external`) ist ohne laufendes Docker entstanden und noch nie gelaufen – beim ersten Lauf Einstellungsnamen (`ssl_server { ca_file, request_client_cert, require_crl }`, `auth_ssl_username_from_cert`, passdb mit `nopassword`) prüfen.
- OAuth2 gegen Dovecot (OAuth2-Passdb mit lokalem Introspection-Endpunkt) gibt es nicht; die Anmeldung ist gegen die Mock-Server getestet.
- Windows: Einträge der Anmeldeinformationsverwaltung fassen höchstens 1280 Zeichen. Lange Zugangs-Tokens (Microsoft-JWTs) bleiben dann nur im Arbeitsspeicher (wird toleriert); ein Refresh-Token über dieser Grenze ließe sich nicht speichern – mit echten Anbietern prüfen.
- Push-Verbindung (IDLE) meldet sich mit dem Token vom Verbindungsaufbau an; läuft es während einer Sitzung ab und trennt der Server, verbindet die Engine neu und holt ein frisches.
