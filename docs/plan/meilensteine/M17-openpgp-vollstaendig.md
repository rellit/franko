# M17 – OpenPGP vollständig

**Ziel:** Franko verteilt den eigenen OpenPGP-Schlüssel mit jeder Mail, übernimmt fremde Schlüssel nach Bestätigung, verknüpft sie mit Kontakten, sucht sie in WKD, DNS und Schlüsselverzeichnissen, veröffentlicht den eigenen Schlüssel dort und pflegt ihn über seine Lebenszeit.

**Voraussetzungen:** M12, ADR 0015 (Kontakte), ADR 0023 (angenommen) · **Konzept:** S/MIME und OpenPGP („Schlüssel und Zertifikate“)

> Der Umfang folgt ADR 0023; Tim hat den Vorschlag am 22.12.2026 bestätigt. Umsetzung in drei PRs (Teile A–C), je mit Hilfe, Changelog und Release.

## Umfang

### Teil A – Mitschicken und Bestätigen (ohne neue Netzverbindungen)

- `Autocrypt:` in jeder Mail einer Identität mit eigenem OpenPGP-Schlüssel (verkleinerter Schlüssel), je Identität **Meinen Schlüssel mitschicken (Autocrypt)** und **Verschlüsselung bevorzugen**.
- `Autocrypt-Gossip:` beim Verschlüsseln an mehrere Empfänger; Gossip lesen.
- `OpenPGP:`-Kopfzeile in signierten Mails; lesen.
- **Öffentlichen Schlüssel anhängen** je Identität; angehängte Schlüssel erkennen.
- **Betreff verschlüsseln** (RFC 9788) für OpenPGP und S/MIME.
- **Verschlüsseln, wenn möglich** je Identität; Autocrypt-Empfehlung bei beidseitig `mutual`.
- Zustände angeboten/angenommen/überprüft, Leiste im Mailkopf mit **Schlüssel übernehmen** / **Nicht übernehmen** (Rückgängig), Chip-Hinweis im Verfassen-Fenster, Gruppe **ANGEBOTENE SCHLÜSSEL**, Einstellung **Schlüssel aus Mails**.
- Updates gleicher Fingerabdrücke zusammenführen, Import-Hygiene, Autocrypt-Zustand je Adresse, Bestand bleibt angenommen.

### Teil B – Adressbuch und Suchen

- Kontakte mit Abschnitt **OpenPGP-Schlüssel**, `KEY:openpgp4fpr:` in `contacts.vcf`, **Mit Schlüsseln exportieren**, eingebettete Schlüssel beim Import.
- Modul `franko-discovery::keys`: WKD (zieht aus `franko-app` um), DANE mit DNSSEC, keys.openpgp.org, keys.mailvelope.com, HKP nach Fingerabdruck.
- **Automatisch suchen** beim Verfassen und für neue Kontakte; **Schlüssel suchen** im Siegel; Knopf **Schlüssel suchen** im Verfassen-Fenster für alle gewählten Verzeichnisse.
- **Schlüssel regelmäßig aktualisieren** (gestreut, etwa alle 7 Tage).
- Gruppe **SCHLÜSSELVERZEICHNISSE** auf **Schlüssel & Zertifikate**.
- Datenschutzerklärung Ziffer 8.

### Teil C – Veröffentlichen und eigener Schlüssel

- **Veröffentlichen …** mit keys.openpgp.org (upload + request-verify, **Adresse bestätigen**), Web Key Service des Anbieters (**Veröffentlichung bestätigen**), keys.mailvelope.com, keyserver.ubuntu.com (Warnung); Stand auf der Karte; automatische Aktualisierung an dieselben Ziele.
- **WKD-Dateien exportieren** für eigene Domains.
- Ablauf 3 Jahre für neue Schlüssel, **Gültigkeit verlängern …**, Hinweis 30 Tage vorher.
- Widerrufszertifikat beim Erzeugen/Import, **Widerrufen …** mit Grund, Verteilung des Widerrufs.
- **Adresse hinzufügen**.
- **Auf anderes Gerät übertragen …** und **Schlüssel einrichten** (Autocrypt Setup Message).
- Datenschutzerklärung Ziffer 8 (Hochladen, WKS-Mails).

## Nicht im Umfang

Web of Trust (Beglaubigungen), Autocrypt v2 / v6-Schlüssel / Post-Quanten, Smartcards und GnuPG, Schlüssel aus Adressbüchern des Systems (ADR 0023, „Nicht dabei“).

## Abnahmekriterien

### Teil A

- [x] Eine von Franko gesendete Mail trägt genau eine `Autocrypt:`-Kopfzeile für die Absenderadresse; `keydata` enthält nur Primärschlüssel, einen Signier- und einen Verschlüsselungsunterschlüssel und eine User-ID, und `gpg --import` liest ihn (Round-Trip). Abgeschaltet an der Identität fehlt die Kopfzeile.
- [x] Verschlüsselt an zwei Empfänger: der innere Teil trägt je Empfänger `Autocrypt-Gossip:`; Franko liest Gossip nur aus verschlüsselten Mails mit gültiger Signatur, als Angebot.
- [x] Signierte Mail trägt `OpenPGP: id=<FPR>`; `url=` nur, wenn der Schlüssel veröffentlicht ist (Veröffentlichen kommt mit Teil C, bis dahin nie); `preference` folgt **Verschlüsselung bevorzugen**.
- [x] **Betreff verschlüsseln:** außen der Platzhalter `[...]`, innen der Betreff mit `hp="cipher"` (RFC 9788) und zusätzlich `protected-headers="v1"` für ältere Leser; Franko und GnuPG (`gpg --decrypt`) zeigen den echten Betreff; S/MIME ebenso mit OpenSSL.
- [x] Mail mit unbekanntem Autocrypt-Schlüssel: Siegel gelb, Leiste mit **Schlüssel übernehmen**; vor dem Klick bleibt der Empfänger-Chip markiert und Verschlüsseln gesperrt, danach geht die Mail verschlüsselt hinaus (UI-Test gegen Mock-IMAP/-SMTP).
- [x] **Nicht übernehmen** entfernt das Angebot, **Rückgängig** stellt es wieder her; derselbe Schlüssel wird nicht erneut angeboten.
- [x] *Automatisch übernehmen* und *Nie* wirken wie beschrieben (Unit).
- [x] Ein Update desselben Fingerabdrucks (verlängerter Ablauf, Widerruf) wird ohne Nachfrage zusammengeführt; ein anderer Fingerabdruck wird nur angeboten – die Leiste nennt den Wechsel, in den Siegel-Details bleibt **Neuen Schlüssel annehmen** (Unit, Fixtures `pgp-update-*`).
- [x] Beglaubigungen Dritter und Foto-IDs fehlen nach dem Import; ein Schlüssel über der Größengrenze wird abgelehnt (Unit).
- [x] Bestehende `state.toml` aus 0.10 öffnet sich, alle bisherigen Schlüssel gelten weiter als angenommen (Unit).
- [x] Angehängter Schlüssel (`application/pgp-keys`, Aufbau wie bei Thunderbird nachgebaut, quoted-printable) erscheint als Angebot.

### Teil B

- [x] Kontakt mit Schlüssel: `contacts.vcf` enthält `KEY;PREF=1:openpgp4fpr:<FPR>`; Export **Mit Schlüsseln exportieren** bettet den Schlüssel ein, Import einer solchen Datei (4.0 und 3.0) übernimmt ihn (Unit).
- [x] Suche gegen Mock-Server: WKD erweitert → direkt → DANE → keys.openpgp.org → Mailvelope in dieser Reihenfolge, erster Treffer gewinnt, abgeschaltete Verzeichnisse werden nicht gefragt (Integration im Prozess).
- [x] DANE: Antwort ohne gültige DNSSEC-Signatur wird verworfen (Unit mit nachgebauten Antworten).
- [x] HKP wird nie nach Adresse gefragt; ein Ergebnis mit anderem Fingerabdruck wird verworfen.
- [x] Treffer nach Adresse aus WKD/DANE/keys.openpgp.org sind sofort angenommen; Treffer nach Fingerabdruck sind Angebote.
- [x] Aktualisierung: Zeitpunkte gestreut, höchstens eine Anfrage gleichzeitig, nur angenommene fremde Schlüssel (Unit mit Uhr).
- [x] Kein Netzzugriff aus dem UI-Thread; Abrufe ohne Cookies und Referrer (Test am Mock-Server).
- [x] `cargo deny check` grün mit `hickory-resolver/dnssec-ring` (neu: `linked-hash-map` 0.5.6, `lru-cache` 0.1.2, beide MIT/Apache-2.0; Lizenzen, Verbote, Quellen grün – Advisories melden nur RUSTSEC-2026-0716 für `ammonia`, siehe Offene Punkte).
- [x] Datenschutzerklärung Ziffer 8 nennt alle neuen Verbindungen.

### Teil C

- [x] keys.openpgp.org gegen Mock: `upload`, `request-verify` mit den Adressen; die Bestätigungsmail im Cache zeigt **Adresse bestätigen**; der Stand erscheint auf der Karte.
- [x] Web Key Service gegen `gpg-wks-server` (Docker-Testumgebung, `--ignored`): Einreichung, Bestätigungsanfrage, **Veröffentlichung bestätigen**, danach liefert WKD den Schlüssel. *(Gegen einen lokalen `gpg-wks-server` im normalen Testlauf, siehe Offene Punkte.)*
- [x] **WKD-Dateien exportieren** erzeugt `hu/<hash>` und `policy`, die der WKD-Abruf von Franko und `gpg --locate-keys` (lokaler Server) finden. *(GnuPG-Gegenprobe mit `gpg-wks-client`, siehe Offene Punkte.)*
- [x] Neuer Schlüssel läuft nach 3 Jahren ab; **Gültigkeit verlängern …** verschiebt den Ablauf, GnuPG sieht das neue Datum; die Veröffentlichung wird automatisch aktualisiert (Mock).
- [x] **Widerrufen …** fragt in der Karte nach; danach ist der Schlüssel widerrufen (GnuPG bestätigt), signiert nicht mehr, fehlt in `Autocrypt:` und der Widerruf ging an alle Ziele (Mock).
- [x] **Adresse hinzufügen** ergänzt eine User-ID, GnuPG sieht sie.
- [x] Setup Message: Franko → Franko (zweites Profil) überträgt den geheimen Schlüssel mit dem Setup-Code; falscher Code scheitert ohne Absturz.
- [x] Kein geheimer Schlüssel, kein Setup-Code, keine Passphrase im Log oder im Cache (Test wie in M12).

### Für alle Teile

- [x] `tests/english.rs` zeichnet die neuen Leisten, Gruppen und Karten auf Englisch.
- [x] Hilfe de/en beschreibt den Stand des jeweiligen Teils; `HILFE-ANNAHMEN.md` nachgezogen.

## Tests

Unit in `franko-crypto` (Kopfzeilen, Zusammenführen, Zustände, Lebenszeit), `franko-core` (vCard, Einstellungen), `franko-discovery` (Mock-HTTP, nachgebaute DNS-Antworten); Round-Trip gegen GnuPG und OpenSSL; Headless-UI gegen Mock-IMAP/-SMTP; Integration mit `gpg-wks-server` in der Docker-Testumgebung.

## Anwenderhilfe

`sicherheit/schluessel-verwalten.md`, `sicherheit/verschluesselung.md`, `schreiben/kontakte.md`, `schreiben/identitaeten-und-signaturen.md`, `referenz/einstellungen.md`; Datenschutzerklärung (`site/src/components/legal/Datenschutz.astro`, Ziffer 8).

## Offene Punkte

- Platzhalter für den äußeren Betreff: umgesetzt nach RFC 9788 (`hcp_baseline`, `[...]`); Thunderbird schreibt `...`. Gegenprobe mit einem echten Thunderbird steht aus (Betreff, angehängter Schlüssel, Gossip) – Thunderbird war hier nicht installiert, die Fixtures sind nach seinem Aufbau nachgebaut.
- Nicht M17, beim Abschluss von Teil A aufgefallen (23.12.2026): `cargo deny check` meldet RUSTSEC-2026-0716 für `ammonia` 4.2.6 (XSS über `<set href>` in MathML). Franko erlaubt weder `math` noch `set` und ist nicht betroffen; das Update auf 4.2.7 gehört als eigener Schritt auf `main`, damit die CI wieder grün ist. Inzwischen auf `main` (`db91c91`); dieser Zweig bekommt es mit dem nächsten Abgleich mit `main`.
- Teil A, Umsetzung: `parse_keys` bereinigt fremde Schlüssel jetzt **vor** der Prüfung der Bindungen. Vorher scheiterte der Import jedes Schlüssels mit Beglaubigungen Dritter (rPGP prüft alle Beglaubigungen gegen den Primärschlüssel) – ein Fehler seit M12, mit Teil A behoben.
- Treffer von keys.mailvelope.com zählen als adressprüfend (der Dienst bestätigt Adressen per Mail), sind aber standardmäßig aus.
- Teil B, Umsetzung (23.12.2026): Signaturen nennen den Unterschlüssel, der signiert hat. Die Suche nach Fingerabdruck (Siegel, HKP, keys.openpgp.org) nimmt deshalb einen Schlüssel, dessen Primär- **oder** Unterschlüssel genau diesen Fingerabdruck hat; gespeichert und angeboten wird der Primärschlüssel.
- Teil B: **Absender zu Kontakten hinzufügen** übernimmt einen angebotenen Schlüssel nicht im Menü selbst, sondern zeigt ihn im neuen Kontakt als **Angeboten** mit **Schlüssel übernehmen** (wie die Leiste im Mailkopf); ohne Angebot startet die Suche im Hintergrund.
- Teil B: Automatische Suchen fragen dieselbe Adresse höchstens alle sechs Stunden (auch erfolglose); **Schlüssel suchen** und **Suchen** fragen immer. Die Aktualisierung sieht alle zehn Minuten nach Fälligem; neue Schlüssel bekommen ihren ersten Termin 5–9 Tage nach dem ersten Blick.
- Teil B: DANE prüft DNSSEC selbst (`hickory-resolver` mit `validate`), fragt aber den DNS-Server des Systems. Liefert der keine DNSSEC-Daten mit (manche Router), gilt jede Antwort als ungeprüft und wird verworfen – dann findet DANE schlicht nichts.
- Teil B: Für Tests zeigt `Crypto::open_for_tests` Verzeichnisse und DNS auf einen toten Port, damit kein Test ins echte Netz geht; `Crypto::use_key_servers` lenkt auf einen Mock-Server.
- Teil C, Umsetzung (23.12.2026): Der Web Key Service läuft im normalen Testlauf gegen einen lokalen `gpg-wks-server` (Mails über Mock-SMTP/-IMAP, App-Test `web_key_service_publishes_after_confirming_in_franko`, dazu `lifecycle.rs`), nicht in der Docker-Testumgebung mit `--ignored`. Ohne das Werkzeug wird übersprungen; in der Linux-CI installiert `ci.yml` jetzt `gpg-wks-server` und `gpg-wks-client`, und `FRANKO_REQUIRE_INTEROP` macht ein Fehlen zum Fehler.
- Teil C: `gpg --locate-keys` fragt das WKD nur über HTTPS mit gültigem Zertifikat ab; ein lokaler Testserver geht damit nicht. Gegenprobe stattdessen: `gpg-wks-client --install-key` legt dieselbe Datei `hu/<hash>` an wie **WKD-Dateien exportieren**, `--print-wkd-hash` liefert denselben Hash, und Frankos WKD-Abruf findet die exportierten Dateien auf einem lokalen HTTP-Server (beide Methoden).
- Teil C: „veröffentlicht“ setzt Franko bei keys.openpgp.org und keys.mailvelope.com, sobald du **Adresse bestätigen** klickst (ob die Bestätigung im Browser klappt, sieht Franko nicht; beim nächsten Hochladen zählt der Stand, den keys.openpgp.org meldet), beim Web Key Service, sobald die Antwort im Postausgang liegt. Bei keys.mailvelope.com bleiben bestätigte Adressen beim erneuten Hochladen bestätigt; ein widerrufener Schlüssel braucht dort keine Bestätigung.
- Teil C: `OpenPGP: url=` zeigt auf `keys.openpgp.org/vks/v1/by-fingerprint/<FPR>`, sonst auf keys.mailvelope.com, wenn die Absenderadresse dort bestätigt ist. Das WKD nennt Franko nicht als `url=`, weil es nicht weiß, welche Methode der Anbieter nutzt.
- Teil C: Zwei Eigensignaturen aus derselben Sekunde (Erzeugen und sofort Verlängern) führt GnuPG beim Zusammenführen zugunsten der älteren zusammen. Franko ersetzt alte Eigensignaturen und gibt nur den neuen Stand weiter; der Test importiert deshalb nur diesen.
- Teil C: **Löschen** eines eigenen Schlüssels entfernt auch sein Widerrufszertifikat und den Stand der Veröffentlichung.
- Teil C: Die Bestätigungsanfrage des Web Key Service erkennt Franko erst, wenn der eigene Schlüssel entsperrt ist – Mail und innerer Teil sind an ihn verschlüsselt. Mit Schlüsselbund geschieht das von selbst.
- Teil C: Für Tests der Ablauf-Hinweise erzeugt `KeyStore::generate_openpgp_at` einen Schlüssel zu einem vorgegebenen Zeitpunkt; `tests/english.rs` setzt die Leisten der Leseansicht direkt, weil dort kein GnuPG läuft.
- Durchsicht im PR (Copilot, 23.12.2026), alle sechs Hinweise mit Test behoben: (1) Beim Öffnen einer vorausgefüllten Mail mit **Verschlüsseln, wenn möglich** lag der erste Entwurf unversiegelt im Cache, weil er vor der Vorgabe gesichert wurde. (2) **Adresse bestätigen** erschien auch für Bestätigungen, die jemand für einen fremden Schlüssel mit der eigenen Adresse angefordert hatte; jetzt nur, wenn die Mail den wartenden eigenen Schlüssel nennt (keys.openpgp.org: Fingerabdruck im Text, „OpenPGP key: …“; keys.mailvelope.com: `keyId=` im Link), und bestätigt wird nur dieser Schlüssel. (3) **Schlüssel suchen** im Siegel hörte nach einem Treffer nach Adresse auf, auch wenn der die Signatur nicht prüfen kann (Schlüsselwechsel); jetzt folgt die Suche nach dem Fingerabdruck. (4) Ein Ergebnis der Schlüsselsuche verdrängte im Verfassen-Fenster den Ablaufhinweis; jetzt stehen beide da. (5) Gossip ging verloren, wenn erst der verschlüsselt angehängte Schlüssel des Absenders die Signatur prüfbar machte. (6) Gossip aus `multipart/signed` innerhalb der Verschlüsselung (RFC 3156, 6.1) zählte nicht; jetzt aus der signierten Entität. Gossip-Kopfzeilen am `multipart/signed` selbst, also außerhalb der Signatur, bleiben bewusst unbeachtet.
