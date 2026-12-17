# M13 – Einrichten-Komfort: Autodiscovery, OAuth2, Client-Zertifikate

**Ziel:** Konten bekannter Anbieter sind mit Adresse und Passwort (oder Browser-Anmeldung) in einer Minute eingerichtet; Client-Zertifikate funktionieren.

**Voraussetzungen:** M02 · **Konzept:** Konten, Anmeldung und Sicherheit (Autodiscovery, OAuth2)

## Umfang

- `franko-discovery`: Reihenfolge laut Konzept – (1) Autoconfig des Anbieters (`autoconfig.<domain>`, dann `/.well-known/autoconfig/`), (2) Thunderbird-ISPDB, (3) MX auflösen und Hoster in der ISPDB nachschlagen, (4) DNS-SRV nach RFC 6186 (`hickory-resolver`), (5) Raten (`imap.`, `mail.`, `smtp.`) mit Test-Verbindung; jede Quelle mit Zeitlimit; Ergebnis immer anzeigen und editierbar; nur per HTTP geladene Konfigurationen als unsicher markieren.
- Assistent: E-Mail + Passwort → Vorschlag → „Verbindung testen“ → fertig; manuelle Eingabe jederzeit.
- OAuth2 (`oauth2`): Authorization Code + PKCE mit System-Browser und Loopback-Redirect; SASL `OAUTHBEARER` und `XOAUTH2`; Token-Erneuerung; Tokens im Schlüsselbund. Generisch mit konfigurierbaren Endpunkten und Client-ID; vorkonfigurierte Anbieter erst nach Registrierung (siehe Offene Punkte). App-Passwörter bleiben der Weg ohne OAuth.
- Client-Zertifikate (TLS-Client-Auth, SASL `EXTERNAL`) als PKCS#12 oder PEM.

## Abnahmekriterien

- [ ] Autoconfig-XML-Fixtures (inkl. kaputter) werden korrekt bzw. fehlertolerant gelesen (Unit).
- [ ] Lokaler Test-HTTP-Server mit Autoconfig + lokaler DNS-Resolver mit SRV-Einträgen → Assistent schlägt die richtigen Server vor (Integration).
- [ ] Vorschlag mit unverschlüsselter Verbindung wird nur mit ausdrücklicher Bestätigung übernommen.
- [ ] OAuth2-Ablauf gegen einen lokalen Test-Autorisierungsserver: Login, Token, IMAP-Anmeldung mit `OAUTHBEARER` (Dovecot mit OAuth2-Passdb oder Mock), Token-Erneuerung (Integration).
- [ ] Client-Zertifikat-Anmeldung gegen Dovecot mit Test-CA (Integration).

## Tests

Unit (Parser), Integration (lokaler HTTP-/DNS-/OAuth-Server), manuelle Prüfung mit echten Anbietern.

## Anwenderhilfe

`erste-schritte/konto-einrichten.md` (automatisch), `sicherheit/anmeldung-und-zertifikate.md` (OAuth2, Client-Zertifikate).

## Manuelle Prüfung

Gmail und Outlook.com per OAuth2 über IMAP (nicht deren eigene APIs), GMX/Web.de, Posteo, mailbox.org, eigener Server.

## Offene Punkte

- OAuth2-Client-IDs bei Google und Microsoft registrieren (Maintainer). Google verlangt für den IMAP-Scope eine Verifizierung der App; Zeitbedarf einplanen.
- Stand Backend (ADR 0017): OAuth2 (`oauth::start_authorization`, `tokens::TokenStore`, OAUTHBEARER/XOAUTH2 in IMAP und SMTP, Erneuerung in der Sync-Engine), Client-Zertifikate (`franko_net::ClientIdentity`, EXTERNAL), Integrationstests für Autodiscovery (lokaler HTTP- und UDP-DNS-Server) und OAuth2 (lokaler Anmeldeserver, Mocks). Assistent und Einstellungen fehlen noch; damit auch die Bestätigung unverschlüsselter Vorschläge (`Proposal::unencrypted()`, `Source::insecure()` sind da).
- Dovecot „cert“ (`tests/dovecot/cert.conf`, Port 13993, Test `client_certificate_with_external`) ist ohne laufendes Docker entstanden und noch nie gelaufen – beim ersten Lauf Einstellungsnamen (`ssl_server { ca_file, request_client_cert, require_crl }`, `auth_ssl_username_from_cert`, passdb mit `nopassword`) prüfen.
- OAuth2 gegen Dovecot (OAuth2-Passdb mit lokalem Introspection-Endpunkt) gibt es nicht; die Anmeldung ist gegen die Mock-Server getestet.
- Windows: Einträge der Anmeldeinformationsverwaltung fassen höchstens 1280 Zeichen. Lange Zugangs-Tokens (Microsoft-JWTs) bleiben dann nur im Arbeitsspeicher (wird toleriert); ein Refresh-Token über dieser Grenze ließe sich nicht speichern – mit echten Anbietern prüfen.
- Push-Verbindung (IDLE) meldet sich mit dem Token vom Verbindungsaufbau an; läuft es während einer Sitzung ab und trennt der Server, verbindet die Engine neu und holt ein frisches.
