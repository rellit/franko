# M12 – S/MIME & OpenPGP

**Ziel:** Signierte und verschlüsselte Mails lesen und schreiben – mit S/MIME und OpenPGP, interoperabel mit gängigen Clients.

**Voraussetzungen:** M05, M10, ADR 0009 (rPGP + `cms`; vorher Wechsel auf `rsa` 0.10) · **Konzept:** S/MIME und OpenPGP

## Umfang

- `franko-crypto`: rPGP für OpenPGP (PGP/MIME, Inline-PGP nur lesen), `cms` für S/MIME (signed/enveloped, `application/pkcs7-mime` und `multipart/signed`).
- Lesen: Siegel im Mailkopf – grün „Signatur gültig“, gelb „gültig, Schlüssel unbekannt oder neu“, rot „ungültig oder verändert“; Klick zeigt Zertifikat bzw. Fingerprint; Schloss für verschlüsselte Mails. Entschlüsselung im Speicher, nie im Cache.
- Schreiben: Schalter *Signieren* und *Verschlüsseln*; Verfahren und Standard pro Identität; fehlende Empfängerschlüssel am Chip markiert, mit WKD-Suche oder „Nur signieren“; liegen alle Schlüssel vor, schlägt Franko Verschlüsseln vor; die Kopie in Gesendet wird zusätzlich für den Absender verschlüsselt.
- Eigene Schlüssel: OpenPGP erzeugen oder importieren, S/MIME als PKCS#12 importieren; private Schlüssel im Schlüsselbund des Systems oder passphrasegeschützt im Datenverzeichnis.
- Fremde Schlüssel: aus signierten Mails übernehmen, Autocrypt-Header auswerten, WKD beim Verfassen, manueller Import.
- Vertrauen: OpenPGP „Trust on first use“ mit Fingerprint-Vergleich; S/MIME-Ketten gegen den Trust-Store des Systems; Ablaufwarnungen.
- Einstellungsseite *Schlüssel & Zertifikate*.
- Suche indexiert verschlüsselte Inhalte nicht.

## Nicht im Umfang

Smartcards/Hardware-Token (nach V1), Autocrypt-Schreiben (kommt mit [M17](M17-openpgp-vollstaendig.md), ADR 0023).

## Abnahmekriterien

- [ ] Interop-Korpus: Mails von GnuPG, Thunderbird und Outlook (S/MIME) werden korrekt geprüft und entschlüsselt (Fixtures). *Teilweise:* `tests/fixtures/crypto/` enthält Mails von GnuPG (PGP/MIME, Inline, Ed25519 und RSA, signiert+verschlüsselt) und OpenSSL (`multipart/signed`, opak, enveloped mit RSA-PKCS#1 und OAEP, PKCS#12 modern und Legacy); `franko-crypto/tests/interop.rs` prüft und entschlüsselt alle. Echte Mails aus Thunderbird (RNP) und Outlook fehlen noch – siehe Offene Punkte.
- [x] Von Franko signierte und verschlüsselte Mails werden von GnuPG (`gpg --decrypt --verify`) und OpenSSL (`openssl cms -decrypt/-verify`) akzeptiert – `franko-crypto/tests/roundtrip.rs`; CI installiert `gnupg` und `openssl` unter Linux und setzt `FRANKO_REQUIRE_INTEROP=1`, damit die Prüfung dort nicht übersprungen wird.
- [x] Manipulierte Mail → Siegel „ungültig“, Inhalt wird trotzdem angezeigt mit Warnung – Fixtures `pgp-signed-ed-tampered.eml`, `smime-signed-tampered.eml` (Bibliothek) und `crypto::tests::tampered_signed_mail_is_red_and_still_readable` (App: rotes Siegel, Inhalt sichtbar); der Englisch-Test zeichnet Warnung und Details.
- [x] Entschlüsselter Text taucht weder im Cache noch im Log auf – `tests/crypto.rs::decrypted_text_is_shown_but_never_cached_indexed_or_logged`: Plattencache, Volltextindex abgearbeitet, alle Dateien im Profil und das mitgeschnittene `tracing`-Protokoll (bis TRACE) werden nach dem Klartext durchsucht.
- [x] Fehlender Empfängerschlüssel → Chip markiert, Verschlüsseln nicht möglich, kein stiller Versand im Klartext bei eingeschaltetem *Verschlüsseln* – `tests/crypto.rs::missing_recipient_key_marks_the_chip_and_never_sends_plaintext` (Postausgang und SMTP bleiben leer; „Nur signieren“ sendet signiert).
- [x] Die Kopie in Gesendet ist mit dem eigenen Schlüssel lesbar – `tests/crypto.rs::encrypted_mail_goes_out_encrypted_and_the_sent_copy_opens_with_the_own_key` (App, gegen Mock-IMAP/SMTP) sowie `roundtrip.rs` für OpenPGP und S/MIME.
- [x] `cargo deny check` bleibt grün (kein `sequoia-openpgp`; `bzip2-1.0.6` seit 23.12.2026 als Einzelausnahme für `libbz2-rs-sys`, ADR 0009).

## Tests

Interop-Fixtures, Round-Trip-Tests, Negativtests (manipuliert, abgelaufen, falscher Schlüssel).

## Anwenderhilfe

`sicherheit/verschluesselung.md`, `sicherheit/schluessel-verwalten.md`.

## Offene Punkte

- **Interop mit echten Clients:** von Tim mit echten Mails aus Thunderbird und Outlook bestätigt (tägliche Nutzung seit 0.9, 23.12.2026). Automatische Tests laufen weiter nur gegen GnuPG und OpenSSL; eigene Fixtures aus beiden Programmen gibt es nicht.
- **`rsa` 0.10 und Advisories – entschieden (Tim, 23.12.2026):** bleibt für jetzt bei `rsa` 0.9, die Ausnahmen in `deny.toml` dürfen auch in 1.0 stehen (ADR 0009). Ein externer Krypto-Review findet nicht statt.
- **Keine Sperrprüfung:** S/MIME ohne CRL/OCSP. Eigene S/MIME-Schlüssel nur RSA.
- **Erkennung nur auf oberster MIME-Ebene:** Eine signierte oder verschlüsselte Mail als Anhang einer anderen prüft Franko nicht.
- **Bcc und Verschlüsselung:** Bcc-Empfänger bekommen dieselbe verschlüsselte Mail; ihre Schlüsselkennungen sind für alle Empfänger sichtbar. Die Hilfe sagt das; getrennter Versand an Bcc wäre eine spätere Option.
- **Schloss in der Mailliste:** Das Mockup zeigt ein Schloss-Symbol in der Listenzeile; die Liste kennt die Krypto-Art aber erst nach dem Öffnen (Erkennung braucht die ganze Mail). Bisher zeigt nur die Vorschau „Verschlüsselte Mail“ statt eines Ausschnitts, sobald die Mail einmal geöffnet war.
- **Versiegelte Entwürfe (ADR 0020):** Entwürfe mit *Verschlüsseln* und Antworten auf verschlüsselte Mails liegen lokal und auf dem Server nur verschlüsselt an den eigenen Schlüssel.

