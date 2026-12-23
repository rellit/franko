# Krypto-Fixtures (ohne Wert)

Nur für die Tests von `franko-crypto` (M12). Schlüssel, Zertifikate und Mails sind öffentlich und dürfen nie außerhalb der Testumgebung benutzt werden. Passphrase aller Schlüssel und PKCS#12-Dateien: `franko-test`.

| Datei | Inhalt |
| --- | --- |
| `pgp-ed.*` | GnuPG-Schlüssel `ed@example.org`: Ed25519 (signieren) + Cv25519 (verschlüsseln); `.pub.asc`/`.pub.gpg` öffentlich (Armor/binär), `.sec.asc` geheim (geschützt) |
| `pgp-rsa.*` | GnuPG-Schlüssel `rsa@example.org`: RSA 3072 + RSA 3072 |
| `pgp-multi.pub.asc` | Öffentlicher Schlüssel mit zwei User-IDs (`multi@`, `zweit@example.org`), beide von `rsa@example.org` beglaubigt – für die Import-Hygiene (ADR 0023) |
| `pgp-update-v1.pub.asc`, `pgp-update-v2.pub.asc`, `pgp-update-revoked.pub.asc` | Derselbe Schlüssel (`update@example.org`) mit Ablauf 2027-06-01, verlängert bis 2030-06-01 und widerrufen – für das Zusammenführen von Updates (ADR 0023) |
| `pgp-signed-{ed,rsa}.eml` | PGP/MIME signiert (abgetrennt, SHA-256) |
| `pgp-signed-ed-tampered.eml` | wie oben, ein Wort im signierten Teil geändert → „ungültig“ |
| `pgp-encrypted-{ed,rsa}.eml` | PGP/MIME verschlüsselt an Ed bzw. RSA |
| `pgp-signed-encrypted.eml` | von RSA signiert und an Ed verschlüsselt (eine OpenPGP-Nachricht) |
| `pgp-bzip2.eml` | an Ed verschlüsselt, bzip2-komprimiert → klare Fehlermeldung (ADR 0009) |
| `pgp-inline-{signed,encrypted}.eml` | Inline-PGP (Klarsignatur bzw. `BEGIN PGP MESSAGE` im Text) |
| `smime-ca.crt` | „Franko S-MIME Test CA“ (selbstsigniert, 50 Jahre) |
| `smime-{alice,bob}.{crt,key}` | RSA-2048-Zertifikate der Test-CA mit E-Mail-Schutz; Schlüssel unverschlüsselt (PKCS#8) |
| `smime-expired.{crt,key}` | `old@example.org`, gültig 2020–2021 |
| `smime-alice.p12` | Alice als PKCS#12 (OpenSSL 3: PBES2/AES-256, HMAC-SHA-256), mit CA |
| `smime-alice-legacy.p12` | dasselbe mit `-legacy` (3DES, RC2-40, HMAC-SHA-1) |
| `smime-signed.eml` | S/MIME signiert (`multipart/signed`), Alice an Bob |
| `smime-signed-tampered.eml` | wie oben, verändert |
| `smime-signed-opaque.eml` | S/MIME undurchsichtig signiert (`signed-data`) |
| `smime-signed-expired.eml` | mit dem abgelaufenen Zertifikat signiert |
| `smime-enveloped.eml` | an Alice verschlüsselt (AES-256-CBC, RSA PKCS#1 v1.5) |
| `smime-enveloped-oaep.eml` | wie oben mit RSA-OAEP |
| `smime-signed-enveloped.eml` | von Bob signiert, dann an Alice verschlüsselt |

Neu erzeugen (braucht `gpg` und `openssl`): `bash crates/franko-crypto/tests/make-fixtures.sh` – überschreibt alles; Fingerprints sind nirgends fest verdrahtet. Die Tests prüfen zum Zeitpunkt 15. Januar 2027 und lesen nur diese Dateien; `gpg`/`openssl` brauchen nur die Interop-Prüfungen der von Franko erzeugten Mails, die sich sonst mit einer Meldung überspringen.
