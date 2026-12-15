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

Smartcards/Hardware-Token (nach V1), Autocrypt-Schreiben (nach V1, als Option prüfen).

## Abnahmekriterien

- [ ] Interop-Korpus: Mails von GnuPG, Thunderbird und Outlook (S/MIME) werden korrekt geprüft und entschlüsselt (Fixtures).
- [ ] Von Franko signierte und verschlüsselte Mails werden von GnuPG (`gpg --decrypt --verify`) und OpenSSL (`openssl cms -decrypt/-verify`) akzeptiert (Test in CI mit installierten Werkzeugen).
- [ ] Manipulierte Mail → Siegel „ungültig“, Inhalt wird trotzdem angezeigt mit Warnung (Fixture).
- [ ] Entschlüsselter Text taucht weder im Cache noch im Log auf (Test durchsucht DB und Log).
- [ ] Fehlender Empfängerschlüssel → Chip markiert, Verschlüsseln nicht möglich, kein stiller Versand im Klartext bei eingeschaltetem *Verschlüsseln* (UI-Test).
- [ ] Die Kopie in Gesendet ist mit dem eigenen Schlüssel lesbar (Round-Trip-Test).
- [ ] `cargo deny check` bleibt grün (kein `sequoia-openpgp`).

## Tests

Interop-Fixtures, Round-Trip-Tests, Negativtests (manipuliert, abgelaufen, falscher Schlüssel).

## Anwenderhilfe

`sicherheit/verschluesselung.md`, `sicherheit/schluessel-verwalten.md`.

## Offene Punkte
