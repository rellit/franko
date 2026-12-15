# 0010 – Verbindungsschicht: `franko-net`, eigener SMTP-Client, rustls mit ring

- **Status:** angenommen
- **Datum:** 2026-12-15
- **Meilenstein:** M02

## Kontext

M02 verlangt für IMAP und SMTP dasselbe Verhalten beim Verbinden:

- Timeouts für Verbindungsaufbau, TLS und Antworten.
- Kein stilles Downgrade: Pflicht-STARTTLS und Unverschlüsselt nur nach Warnung.
- Zertifikate werden gegen den Systemspeicher geprüft. Ein abgelehntes Zertifikat liefert Details (Grund, Aussteller, Gültigkeit, SHA-256) für den Dialog.
- Gemerkte Zertifikate werden je Konto gepinnt.
- Channel-Binding (`tls-exporter`) für SCRAM-…-PLUS.

Das Konzept (§ Bibliotheken) nennt für „Mail bauen und senden“ `lettre`. lettre 0.11.26 fehlt dafür dreierlei:

- **SASL:** nur PLAIN, LOGIN und XOAUTH2 (`transport::smtp::authentication::Mechanism`), also kein SCRAM und kein CRAM-MD5.
- **Zertifikatsprüfung:** `TlsParametersBuilder` kennt nur zusätzliche Wurzelzertifikate und die Schalter `dangerous_accept_invalid_certs` und `dangerous_accept_invalid_hostnames`. Einen eigenen Prüfer kann man nicht einhängen. Ein gepinntes, selbstsigniertes Serverzertifikat lässt sich deshalb nicht genau für dieses Konto erlauben, und die Details eines abgelehnten Zertifikats bekommt man nicht heraus.
- **Channel-Binding:** kein Zugriff auf den TLS-Exporter.

Krypto-Backend für rustls:

- `aws-lc-rs` scheidet aus. Es bringt OpenSSL-lizenzierten Code und eine C/CMake-Toolchain mit; der Lizenzpunkt steht in ADR 0004.
- `ring` ist in rustls 0.23.48 als *deprecated* markiert, weil es keinen Post-Quanten-Schlüsselaustausch (X25519MLKEM768) anbietet.

## Optionen

| Option | Vorteile | Nachteile | Lizenz |
| --- | --- | --- | --- |
| lettre für SMTP, eigener Code für IMAP | weniger eigener Code | kein SCRAM, kein Pinning, kein Zertifikatsdialog für SMTP; zwei TLS-Pfade | MIT/Apache-2.0 |
| **eigene Verbindungsschicht `franko-net` für beide, eigener kleiner SMTP-Client** | ein TLS-Pfad, gleiche Fehler und Dialoge, SCRAM-PLUS auch für SMTP | eigener Code für EHLO/STARTTLS/AUTH (überschaubar, gut testbar) | – |
| rustls mit aws-lc-rs | Post-Quanten-Schlüsselaustausch | OpenSSL-Lizenzanteile, C-Toolchain | ISC/Apache-2.0/OpenSSL |
| **rustls mit ring** | reines Rust/Assembler, Lizenz unkritisch | vorerst kein Post-Quanten-Schlüsselaustausch | Apache-2.0/ISC |

## Entscheidung

`franko-net` kapselt TCP, TLS (rustls mit ring, `rustls-platform-verifier`) und einen `PinningVerifier`. `franko-imap` und ein eigener SMTP-Client in `franko-smtp` bauen darauf auf. lettre bleibt für das Bauen von Mails (M10) vorgesehen, nicht für den Transport.

## Folgen

- **Neues Crate:** `crates/franko-net` mit Timeouts, `Stream` (Plain/TLS/STARTTLS-Upgrade), `tls_exporter` und `CertInfo` mit `CertProblem`. `NetError::Untrusted` trägt die Zertifikatsdetails bis in die UI.
- **SASL:** liegt rein und ohne I/O in `franko-core::sasl`. IMAP und SMTP nutzen denselben Ablauf (`SaslExchange`).
- **SMTP-Client:** EHLO mit `[127.0.0.1]` statt Rechnername (Datenschutz). Pflicht-STARTTLS prüft, dass nach dem Umschalten keine vorab gepufferten Daten anliegen (Schutz gegen Injection, CVE-2011-0411). Der Versand (MAIL/RCPT/DATA, Postausgang) folgt in M10 auf derselben Sitzung.
- **ring:** `franko_net::crypto_provider()` ist die einzige Stelle, an der der Provider gewählt wird. Der Deprecation-Hinweis ist dort mit Begründung erlaubt. Sobald ring oder ein anderer lizenzverträglicher Provider X25519MLKEM768 anbietet, wird dort umgestellt. Bis dahin entscheidet Tim, ob die Lage so bleibt (Offene Punkte in M02).
- **Konzept:** Die Zeile „Mail bauen und senden – lettre“ gilt jetzt nur noch für das Bauen. M10 nutzt für den Versand `franko-smtp`.
