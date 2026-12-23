# 0009 – OpenPGP mit rPGP, S/MIME mit RustCrypto `cms`

- **Status:** angenommen – offen: RSA-Advisory (Wechsel auf `rsa` 0.10); die bzip2-Lizenz ist erledigt (rPGP ohne das Feature `bzip2`, M12)
- **Datum:** 2026-12-15
- **Meilenstein:** M01

## Kontext

V1 soll S/MIME- und OpenPGP-Mails prüfen, entschlüsseln, signieren und verschlüsseln, und zwar so,
dass GnuPG, Thunderbird und Outlook die Ergebnisse lesen. Das Konzept nennt rPGP (`pgp`) und
RustCrypto `cms`. Entschlüsselte Inhalte landen nie im Cache (CLAUDE.md, harte Regel).

Spike: `spikes/crypto`. `crypto/make-fixtures.sh` erzeugt mit **GnuPG 2.4.9** zwei Schlüssel
(Ed25519/Cv25519 und RSA-3072) sowie Signaturen und verschlüsselte Nachrichten und mit **OpenSSL
4.1.1** ein S/MIME-Zertifikat (RSA-2048), SignedData und EnvelopedData (PKCS#1 v1.5 und RSA-OAEP,
AES-256-CBC). `cargo run -p spike-crypto -- <ordner>` liest diese und erzeugt Gegenstücke, die dann
`gpg` und `openssl cms` prüfen.

## Ergebnisse

| Prüfung | Ed25519/Cv25519 | RSA-3072 |
| --- | --- | --- |
| GnuPG-Signatur mit rPGP prüfen, Manipulation wird erkannt | ok | ok |
| GnuPG-verschlüsselte Nachricht mit rPGP entschlüsseln | ok | ok |
| rPGP signiert, `gpg --verify` akzeptiert | ok | ok |
| rPGP verschlüsselt (SEIPDv1, AES-256), `gpg --decrypt` liest | ok | ok |

| Prüfung (S/MIME, RSA-2048) | Ergebnis |
| --- | --- |
| OpenSSL-SignedData prüfen (messageDigest + RSA/SHA-256 über signierte Attribute) | ok |
| OpenSSL-EnvelopedData entschlüsseln, PKCS#1 v1.5 + AES-256-CBC | ok |
| OpenSSL-EnvelopedData entschlüsseln, RSA-OAEP + AES-256-CBC | ok |
| `cms`-Builder signiert, `openssl cms -verify` akzeptiert | ok |
| `cms`-Builder verschlüsselt, `openssl cms -decrypt` liest | ok |

Befunde aus `cargo deny` über den Spike:

- `pgp` 0.22.1 zieht mit dem Default-Feature `bzip2` die Crate `libbz2-rs-sys` unter der Lizenz
  **`bzip2-1.0.6`** (permissiv, BSD-artig) – nicht auf der Erlaubt-Liste.
- **RUSTSEC-2023-0071** (Marvin-Angriff, Zeit-Seitenkanal bei RSA-Entschlüsselung) betrifft `rsa`
  0.9.10, das sowohl `pgp` 0.22.1 als auch `cms` 0.2.3 verwenden; eine behobene `rsa` 0.10 nutzen
  erst `cms` 0.3 (Release-Kandidat) und künftige `pgp`-Versionen.
- RUSTSEC-2026-0387 (`crypto-bigint` 0.5, über `cx448`) und RUSTSEC-2026-0620 (`curve25519-dalek`
  4.1.3, nur AVX-512-Backend auf Nightly) betreffen Franko nicht praktisch: Ed448 wird nicht
  angeboten, gebaut wird mit stabilem Rust.
- `cms` 0.2.3 hat für S/MIME keine fertige MIME-Schicht; Prüfen und Entschlüsseln sind ca. 100 Zeilen
  eigener Code (Signaturattribute, Schlüsseltransport, AES-CBC). Der Builder kann nur RSA-Empfänger
  (keine ECDH-Schlüsselvereinbarung) und nur PKCS#1 v1.5 beim Verschlüsseln.

## Optionen

| Option | Vorteile | Nachteile | Lizenz |
| --- | --- | --- | --- |
| **A: rPGP + RustCrypto `cms`** | reines Rust, Interop im Spike vollständig grün, keine Systembibliothek | RSA-Advisory bis zum Wechsel auf `rsa` 0.10; S/MIME-Schicht selbst schreiben | MIT/Apache-2.0 |
| B: GnuPG/GPGME und OpenSSL anbinden | ausgereift | Systemabhängigkeiten auf drei Plattformen, LGPL (GPGME), OpenSSL-Pakete unter Windows/macOS | LGPL-2.1 / Apache-2.0 |
| C: Sequoia-PGP | ausgereift | LGPL-2.0 – verboten | LGPL |

## Entscheidung

**A:** OpenPGP mit `pgp` (rPGP) **ohne das Feature `bzip2`**, S/MIME mit `cms` und eigener
MIME-/Prüfschicht in `franko-crypto`. Wechsel auf `cms` 0.3 und eine `pgp`-Version mit `rsa` 0.10, sobald
diese stabil sind – spätestens vor der Phase „Signieren und Verschlüsseln“.

## Folgen

- Bzip2-komprimierte OpenPGP-Nachrichten (selten; GnuPG nutzt ZIP/ZLIB) werden ohne das Feature nicht
  gelesen und mit einem klaren Hinweis angezeigt. So umgesetzt in M12; eine Einzelfreigabe der
  Lizenz `bzip2-1.0.6` für `libbz2-rs-sys` ist damit nicht nötig.
- RUSTSEC-2023-0071: Bis zum Wechsel auf `rsa` 0.10 wird das Advisory in `deny.toml` mit Begründung
  ausgenommen, sobald die Krypto-Crates in den Workspace kommen. Risiko-Einschätzung: Franko
  entschlüsselt lokal und nur auf Aktion des Nutzers; ein Angreifer kann die Zeit nicht in großer Zahl
  messen. Vor Release muss die Ausnahme weg sein.
- Interop-Tests aus dem Spike wandern als Integrationstests nach `franko-crypto` (Fixtures mit
  Test-Schlüsseln ohne Wert); ergänzt um echte Mails aus Thunderbird und Outlook (Aufgabe für den
  Maintainer, siehe Teststrategie).
- Entschlüsselte Inhalte bleiben im Speicher; Cache und Index sehen nur die verschlüsselte Form.
