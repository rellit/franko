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

- [ ] Konto anlegen, App neu starten: Konto ist da, Passwort kommt aus dem Schlüsselbund, nicht aus der Einstellungsdatei (Test prüft Datei-Inhalt).
- [ ] Verbindungstest gegen Dovecot erfolgreich mit implizitem TLS und mit STARTTLS.
- [ ] Server ohne STARTTLS bei gewähltem STARTTLS → Abbruch mit verständlicher Meldung, keine Klartext-Anmeldung (Test).
- [ ] Selbstsigniertes Zertifikat → Dialog mit Fingerprint; nach „Vertrauen“ klappt die Verbindung; anderes Zertifikat → erneuter Dialog (Test mit Test-CA).
- [ ] SCRAM wird gewählt, wenn angeboten; PLAIN sonst (Test über Dovecot-Konfiguration).
- [ ] Falsches Passwort → Meldung „Anmeldung abgelehnt“, kein Absturz, kein Passwort im Log (Log-Test).
- [ ] SMTP-Verbindungstest gegen Mailpit erfolgreich.

## Tests

Unit: SASL-Mechanismen gegen RFC-Testvektoren (SCRAM RFC 5802/7677), Auswahl-Logik. Integration: Dovecot/Mailpit mit verschiedenen Konfigurationen. UI-Headless: Assistent ausfüllen und speichern.

## Anwenderhilfe

`erste-schritte/konto-einrichten.md` (manuelle Einrichtung), `sicherheit/anmeldung-und-zertifikate.md` aktualisieren.

## Manuelle Prüfung

Echte Konten bei mindestens zwei Anbietern mit App-Passwort.

## Offene Punkte
