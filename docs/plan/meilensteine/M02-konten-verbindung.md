# M02 – Konten & Verbindung

**Ziel:** Ein Konto lässt sich manuell anlegen und testen; Franko verbindet sich sicher per IMAP und SMTP und speichert Zugangsdaten im Schlüsselbund.

**Voraussetzungen:** M00, ADR 0003 (eigene Sitzungsschicht auf `imap-proto`) · **Konzept:** Konten, Anmeldung und Sicherheit

## Umfang

- Kontomodell in `franko-core`: Anzeigename, Farbe, IMAP/SMTP (Host, Port, Sicherheit, Verfahren, Benutzer), Identitäten (zunächst eine), Bilder-Regel, Sync-Umfang; Persistenz in der Einstellungsdatei.
- Verbindungsaufbau: implizites TLS, STARTTLS (Pflicht, kein Downgrade), unverschlüsselt nur mit Warnung.
- Zertifikatsprüfung über `rustls-platform-verifier`; Dialog mit Aussteller, Gültigkeit, SHA-256-Fingerprint; „Diesem Zertifikat vertrauen“ pinnt pro Konto.
- SASL: SCRAM-SHA-256/-1 (mit und ohne -PLUS), PLAIN, LOGIN, IMAP-LOGIN, CRAM-MD5 (nur auf Wunsch); automatische Wahl des stärksten angebotenen Verfahrens, manuell überschreibbar.
- Schlüsselbund über `franko-secrets` (`keyring`); ohne Schlüsselbund: Abfrage beim Start.
- UI: Assistent „Konto hinzufügen“ (manuelle Eingabe), Knopf „Verbindung testen“ mit klaren Fehlermeldungen (DNS, TCP, TLS, Anmeldung).
- Testumgebung `tests/docker-compose.yml` (Dovecot + Mailpit) und CI-Job für Integrationstests.

## Nicht im Umfang

Autodiscovery, OAuth2, Client-Zertifikate (M13); Ordner und Mails (M03).

## Abnahmekriterien

- [x] Konto anlegen, App neu starten: Konto ist da, Passwort kommt aus dem Schlüsselbund, nicht aus der Einstellungsdatei (Test prüft Datei-Inhalt). – `franko-app/tests/account_wizard.rs` (`wizard_creates_account_after_certificate_trust_and_survives_restart`): Datei enthält `[[account]]` und den gepinnten Fingerprint, aber nicht das Passwort; nach Neustart kommt das Passwort aus dem Speicher. Im Test ist das `MemoryStore`. Für den echten Schlüsselbund gibt es `franko-secrets` `real_keyring_roundtrip` (`--ignored`, schreibt in den Schlüsselbund der Sitzung; siehe Offene Punkte).
- [x] Verbindungstest gegen Dovecot erfolgreich mit implizitem TLS und mit STARTTLS. – `franko-imap/tests/dovecot.rs` `implicit_tls_chooses_scram` (Port 10993) und `starttls_chooses_scram` (Port 10143), lokal am 2026-12-15 mit `docker compose -f tests/docker-compose.yml up -d --wait` (Dovecot 2.4.5, Mailpit 1.35.1) und `cargo test -p franko-imap -p franko-smtp --features it -- --ignored --skip header_sync_100k`, viermal hintereinander grün. Der erste Lauf deckte einen Fehler in der Testkonfiguration auf: Dovecot 2.4.5 verlangt für `imap4rev2_enable` zusätzlich `mail_utf8_extensions = yes` (`tests/dovecot/full.conf`, `alt.conf`). Gegen den Mock-Server ebenfalls grün (`implicit_tls_prefers_scram_sha256`, `starttls_upgrades_and_then_offers_mechanisms`).
- [x] Server ohne STARTTLS bei gewähltem STARTTLS → Abbruch mit verständlicher Meldung, keine Klartext-Anmeldung (Test). – `missing_starttls_aborts_before_any_login` (IMAP), `missing_starttls_aborts_without_auth` (SMTP), dazu Injection nach STARTTLS (`data_injected_after_starttls_is_refused`, `injected_data_after_starttls_is_refused`); Dovecot-Variante in `basic_server_plain_and_missing_starttls`.
- [x] Selbstsigniertes Zertifikat → Dialog mit Fingerprint; nach „Vertrauen“ klappt die Verbindung; anderes Zertifikat → erneuter Dialog (Test mit Test-CA). – Protokoll: `certificate_dialog_pinning_and_other_certificate` (IMAP), `untrusted_certificate_and_pinning` (SMTP); UI: `account_wizard.rs` findet Dialog und Fingerprint, klickt „Diesem Zertifikat vertrauen“, beide Tests danach grün.
- [x] SCRAM wird gewählt, wenn angeboten; PLAIN sonst (Test über Dovecot-Konfiguration). – Auswahl-Logik in `franko-core::sasl` (Unit-Tests), Mock-Server: `implicit_tls_prefers_scram_sha256`, `scram_plus_is_used_with_tls13_channel_binding`, `plain_when_no_scram_and_without_sasl_ir`. Gegen Dovecot grün: `full.conf` → SCRAM (`implicit_tls_chooses_scram`, `starttls_chooses_scram`), `basic.conf` → PLAIN (`basic_server_plain_and_missing_starttls`).
- [x] Falsches Passwort → Meldung „Anmeldung abgelehnt“, kein Absturz, kein Passwort im Log (Log-Test). – `franko-imap/tests/log_redaction.rs` (globaler Subscriber auf TRACE, weder Passwort noch Adresse im Log); UI: `wrong_password_and_missing_fields_are_reported`.
- [x] SMTP-Verbindungstest gegen Mailpit erfolgreich. – `franko-smtp/tests/mailpit.rs` `starttls_submission` (Port 11587) und `implicit_tls_submission` (Port 11465), lokal am 2026-12-15 mit `docker compose -f tests/docker-compose.yml up -d --wait` (Dovecot 2.4.5, Mailpit 1.35.1) und `cargo test -p franko-imap -p franko-smtp --features it -- --ignored --skip header_sync_100k`, viermal hintereinander grün. Gegen den Mock-Server ebenfalls grün (`implicit_tls_with_scram`, `starttls_then_plain_login_and_cram`).

## Tests

Unit: SASL-Mechanismen gegen RFC-Testvektoren (SCRAM RFC 5802/7677), Auswahl-Logik. Integration: Dovecot/Mailpit mit verschiedenen Konfigurationen. UI-Headless: Assistent ausfüllen und speichern.

## Anwenderhilfe

`erste-schritte/konto-einrichten.md` (manuelle Einrichtung), `sicherheit/anmeldung-und-zertifikate.md` aktualisieren.

## Manuelle Prüfung

Echte Konten bei mindestens zwei Anbietern mit App-Passwort.

## Offene Punkte

- Integrationstests gegen Dovecot und Mailpit laufen lokal (siehe Kriterien); in CI (Job `integration`) laufen sie, sobald das GitHub-Repo da ist (M00).
- **Für Tim – manuelle Prüfung:** zwei echte Konten mit App-Passwort über den Assistenten anlegen (Verbindungstest, Neustart, Schlüsselbund-Eintrag „franko: <Name> (IMAP)“ prüfen); vorher einmal `cargo test -p franko-secrets -- --ignored` (legt einen Testeintrag an und löscht ihn wieder).
- **Für Tim – Post-Quanten-TLS:** rustls läuft mit ring, das noch keinen X25519MLKEM768 kann (ADR 0010). Bleibt das bis auf Weiteres so?
- Die Kontoverwaltung in den Einstellungen (Farbe, Name, Server ändern, gemerkte Zertifikate, Konto entfernen) ist Teil von M14; in M02 gibt es nur den Assistenten.
