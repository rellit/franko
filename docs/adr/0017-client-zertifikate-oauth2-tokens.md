# 0017 – Client-Zertifikate mit `p12-keystore`, OAuth2-Tokens im Schlüsselbund

- **Status:** angenommen (Backend); Assistent und Einstellungen folgen
- **Datum:** 2026-12-17
- **Meilenstein:** M13

## Kontext

M13 verlangt Client-Zertifikate (TLS-Client-Authentifizierung, SASL `EXTERNAL`) als PKCS#12 oder
PEM und OAuth2-Tokens im Schlüsselbund. Harte Regeln: Geheimnisse nur im Schlüsselbund oder
passphrasegeschützt, nie im Klartext, nie im Log; nur freie Lizenzen ohne Copyleft.

PKCS#12 kommt in zwei Fassungen vor: modern (PBES2 mit AES-256, MAC SHA-256 – Standard von
OpenSSL 3) und alt (3DES/RC2 mit SHA-1 – Windows-Exporte, ältere Werkzeuge). Beide müssen gehen.

## Optionen (PKCS#12)

| Option | Vorteile | Nachteile | Lizenz |
| --- | --- | --- | --- |
| **A: `p12-keystore` 0.4** | liest und schreibt PKCS#12, modern und alt; gepflegt; reines Rust | zieht `x509-parser`, `cms`/`pkcs12` als Vorabversionen (`-rc`) und eine zweite `der`-Generation (0.8) in den Baum | MIT/Apache-2.0 |
| B: `p12` 0.6 | klein | nur die alten Verfahren (RC2/3DES), scheitert an OpenSSL-3-Exporten; kaum gepflegt | MIT/Apache-2.0 |
| C: OpenSSL über `openssl`-Crate | kann alles | Systembibliothek bzw. gebündeltes OpenSSL auf allen drei Plattformen, zweiter TLS-Stapel | Apache-2.0 (OpenSSL 3) |
| D: eigener Parser auf `pkcs12`/`pkcs5` (RustCrypto) | volle Kontrolle | dieselben Vorabversionen, viel ASN.1-Handarbeit, eigene Pflege | MIT/Apache-2.0 |

## Entscheidung

- **PKCS#12: A** (`p12-keystore`, Standard-Feature `pbes1` für die alten Verfahren). Verschlüsselte
  PEM-Schlüssel (PKCS#8 mit PBES2) entschlüsselt `pkcs8` 0.11 (Feature `encryption`), das ohnehin
  mitkommt. PKCS#1- und SEC1-Schlüssel verpackt `franko-net` selbst nach PKCS#8 (wenige Zeilen DER).
  Das alte OpenSSL-Format mit `Proc-Type: 4,ENCRYPTED` wird nicht gelesen; die Meldung nennt
  PKCS#8 oder PKCS#12 als Ausweg.
- **TLS:** `rustls` mit `ResolvesClientCert`; das Zertifikat geht nur an Server, die eines
  verlangen. Ablehnungen des Servers (TLS-Warnungen `certificate_required`, `unknown_ca`,
  `bad_certificate` …) werden zu eigenen Fehlern (`NetError::ClientCertRequired`,
  `NetError::ClientCertRejected`) – unter TLS 1.3 kommen sie erst beim ersten Lesen.
- **Ablage Zertifikat:** Die Kontoeinstellungen verweisen auf eine Datei (`client-cert.path`, bei
  PEM optional `key-path`); die Passphrase liegt im Schlüsselbund (`<konto>:<imap|smtp>:cert`). Ein
  **unverschlüsselter** PEM-Schlüssel wird nicht als Verweis übernommen: Die Oberfläche legt mit
  `ClientIdentity::to_pkcs12` eine verschlüsselte Kopie im Datenverzeichnis an (zufällige
  Passphrase, 100 000 PBKDF2-Runden) und speichert deren Passphrase im Schlüsselbund.
- **OAuth2-Tokens:** kontoweit (IMAP und SMTP teilen sich die Freigabe) in getrennten Einträgen:
  `<konto>:oauth2-refresh` (der eigentliche Zugang), `<konto>:oauth2-access` (Zwischenspeicher mit
  Ablaufzeit; scheitert das Speichern, bleibt es im Arbeitsspeicher) und
  `<konto>:oauth2-client-secret` (nur falls der Anbieter eines verlangt). Getrennt, weil die
  Windows-Anmeldeinformationsverwaltung Einträge auf 2560 Byte (1280 UTF-16-Zeichen) begrenzt.
  Endpunkte und Client-ID stehen in den Kontoeinstellungen (`[oauth2]`); sie sind nicht geheim.
- **Erneuerung:** `franko-discovery::tokens::TokenStore` erneuert zwei Minuten vor Ablauf und
  implementiert `franko_core::credentials::TokenSource`. Die Sync-Engine holt vor jeder Anmeldung
  ein Token und versucht es nach einer Ablehnung genau einmal mit einem erzwungen erneuerten; ist
  die Freigabe widerrufen, meldet sie „Anmeldung abgelehnt“ mit dem Hinweis auf die Anmeldung im
  Browser.

## Folgen

- Neue Abhängigkeiten: `p12-keystore`, `pkcs8` (direkt), indirekt u. a. `x509-parser`,
  `asn1-rs`, `nom`, `cms`/`pkcs12` (Vorabversionen), `des`, `rc2`, `scrypt`. Alle MIT/Apache-2.0;
  `cargo deny check` grün. Die doppelte `der`-Generation verschwindet, wenn `x509-cert`/`cms` im
  übrigen Baum auf 0.3/`der` 0.8 gehen.
- Tests: Client-Zertifikate in allen Formaten (`tests/fixtures/tls/generate-client.sh`), TLS 1.2 und
  1.3 gegen einen rustls-Server mit Client-Prüfung, `EXTERNAL` gegen die Mock-Server von IMAP und
  SMTP, Dovecot „cert“ (Port 13993) als `#[ignore]`-Integrationstest.
- Anwenderhilfe `sicherheit/anmeldung-und-zertifikate.md` beschreibt das Verhalten, sobald
  Assistent und Einstellungen es zeigen.
