# 0023 – OpenPGP vollständig: Schlüssel mitschicken, nach Bestätigung übernehmen, suchen und veröffentlichen

- **Status:** angenommen (Tim, 22.12.2026: „Wie vorgeschlagen“; umgesetzt in M17, in 0.11.0)
- **Datum:** 2026-12-22
- **Meilenstein:** M17

## Kontext

Tim möchte OpenPGP „so gut wie möglich“ unterstützen: den eigenen Schlüssel in signierten Mails mit den
üblichen Kopfzeilen mitschicken, Schlüssel von Kontakten und von Absendern speichern (nach Bestätigung),
Schlüssel bei den üblichen Verzeichnissen und bei der Domain der Adresse suchen und dorthin hochladen.

Stand nach M12:

- Signieren als Standard je Identität (**Neue Mails standardmäßig signieren**) gibt es.
- Autocrypt-Kopfzeilen werden gelesen, der Schlüssel wird **ohne Nachfrage** übernommen und gilt sofort
  zum Verschlüsseln.
- WKD-Suche nur per Knopf **Schlüssel suchen (WKD)** im Verfassen-Fenster, der Abruf liegt in
  `franko-app` (`Crypto::wkd_lookup`).
- Vertrauen: TOFU mit Fingerabdruck-Vergleich, **Als überprüft markieren**, **Neuen Schlüssel annehmen**.
- Geschützte Kopfzeilen (RFC 9788) werden gelesen, aber nicht erzeugt.
- Erzeugte Schlüssel laufen nie ab; Widerruf, Verlängern, weitere Adressen gibt es nicht.
- Ausgehend schickt Franko weder `Autocrypt:` noch `OpenPGP:` mit; M12 hatte Autocrypt-Schreiben
  ausdrücklich auf „nach V1“ gelegt.
- Kontakte (ADR 0015) kennen keine Schlüssel.

Randbedingungen: rPGP statt Sequoia (ADR 0009, Lizenz); die Oberfläche liest nur aus dem Cache, Netz
nur in klar abgegrenzten Diensten; externe Abrufe ohne Cookies und Referrer; jede neue Verbindung steht
in der Datenschutzerklärung (Ziffer 8); keine Bestätigungsdialoge für umkehrbare Aktionen.

### Standards

| Thema | Quelle |
| --- | --- |
| Schlüssel im Mailkopf, Gossip, Setup Message | Autocrypt Level 1 |
| `OpenPGP:`-Kopfzeile | draft-josefsson-openpgp-mailnews-header (abgelaufen, von einigen Clients gelesen) |
| Betreff verschlüsseln | RFC 9788 (Header Protection) |
| Web Key Directory und Web Key Service (Hochladen per Mail) | draft-koch-openpgp-webkey-service-22 |
| Schlüssel im DNS | RFC 7929 (DANE `OPENPGPKEY`) |
| keys.openpgp.org | VKS-API (`/vks/v1/by-email`, `by-fingerprint`, `upload`, `request-verify`) |
| keys.mailvelope.com | Mailvelope-Keyserver-API (`/api/v1/key`) |
| keyserver.ubuntu.com | HKP (`/pks/lookup`, `/pks/add`) |
| Schlüssel im Kontakt | vCard 4.0 (RFC 6350) `KEY`, URI `openpgp4fpr:` |

## Optionen

### Autocrypt mitschicken

| Option | Vorteile | Nachteile | Lizenz |
| --- | --- | --- | --- |
| **In jeder Mail einer Identität mit OpenPGP-Schlüssel** | so verlangt es Autocrypt; jeder Empfänger kann verschlüsselt antworten, auch auf unsignierte Mails | etwa 0,5 KB mehr je Mail (Ed25519) | – |
| Nur in signierten Mails | nur wer signiert, verteilt seinen Schlüssel | weniger verschlüsselte Antworten | – |

### Fremde Schlüssel übernehmen

| Option | Vorteile | Nachteile | Lizenz |
| --- | --- | --- | --- |
| Ohne Nachfrage (heute, Autocrypt-Spezifikation) | keine Klicks | Tim will bestätigen; ein untergeschobener Schlüssel gilt sofort | – |
| Immer nachfragen, auch bei Verzeichnis-Treffern | ein Weg für alles | viele Klicks bei Kontakten und beim Verfassen | – |
| **Schlüssel aus Mails nach Nachfrage, Treffer adressprüfender Verzeichnisse direkt** | die Quelle bestätigt die Adresse; keine Klickflut | zwei Regeln | – |

### Verknüpfung Kontakt – Schlüssel

| Option | Vorteile | Nachteile | Lizenz |
| --- | --- | --- | --- |
| Schlüssel im vCard | eine Datei | `contacts.vcf` wird groß, Schlüssel doppelt | – |
| Nur über die Adresse | nichts zu speichern | kein festgelegter Schlüssel je Kontakt | – |
| **Verweis `KEY:openpgp4fpr:<FPR>` im vCard, Schlüssel in der Ablage; Export auf Wunsch mit eingebettetem Schlüssel** | klein, portabel, Ablage bleibt einzige Quelle | Verweis kann ins Leere zeigen (dann nach Fingerabdruck suchen) | – |

### Verzeichnisse

| Option | Vorteile | Nachteile | Lizenz |
| --- | --- | --- | --- |
| Nur WKD | Anbieter der Adresse ist die Quelle | viele Anbieter haben kein WKD | – |
| **WKD, DANE, keys.openpgp.org an; keys.mailvelope.com und keyserver.ubuntu.com wählbar** | adressprüfende Quellen zuerst, HKP nur nach Fingerabdruck | mehr Verbindungen, die die Adresse erfahren | – |

### Netzschicht

| Option | Vorteile | Nachteile | Lizenz |
| --- | --- | --- | --- |
| Weiter in `franko-app` | kein Umbau | Netz mitten in der App, schlecht testbar | – |
| **Modul `keys` in `franko-discovery`** | dort liegen schon HTTP, DNS (`hickory-resolver`) und Mock-Tests | WKD zieht um | – |
| Eigene Crate | sauber getrennt | noch eine Crate für wenig Code | – |

DANE braucht geprüfte DNSSEC-Antworten: `hickory-resolver` mit Feature `dnssec-ring`; `ring` 0.17 ist über
rustls schon im Baum (Apache-2.0 AND ISC). `cargo deny check` muss mit dem Feature grün bleiben.

### Veröffentlichen

| Option | Vorteile | Nachteile | Lizenz |
| --- | --- | --- | --- |
| Automatisch nach dem Erzeugen | nichts zu tun | Veröffentlichung ist bei HKP unumkehrbar, Adresse wird öffentlich | – |
| **Nur auf Klick, danach Aktualisierungen automatisch an dieselben Ziele** | Nutzer entscheidet einmal je Ziel | – | – |

## Entscheidung

Franko schickt in jeder Mail einer Identität mit OpenPGP-Schlüssel eine `Autocrypt:`-Kopfzeile mit,
übernimmt Schlüssel aus Mails erst nach Bestätigung, Treffer adressprüfender Verzeichnisse direkt, sucht
in WKD, DANE und keys.openpgp.org (weitere wählbar), veröffentlicht nur auf Klick und pflegt den eigenen
Schlüssel über seine ganze Lebenszeit. Im Einzelnen:

### 1. Mitschicken

- **`Autocrypt:`** in jeder Mail, deren Absenderadresse eine User-ID eines eigenen, gültigen
  OpenPGP-Schlüssels ist – unabhängig davon, ob die Identität OpenPGP oder S/MIME zum Signieren nutzt.
  Inhalt: `addr`, optional `prefer-encrypt=mutual`, `keydata` mit verkleinertem Schlüssel (Primärschlüssel,
  aktueller Signier- und Verschlüsselungsunterschlüssel, nur die User-ID der Absenderadresse, jeweils mit
  neuester Eigensignatur). Je Identität abschaltbar.
- **`Autocrypt-Gossip:`** im verschlüsselten Teil für jeden Empfänger, wenn an zwei oder mehr Empfänger
  verschlüsselt wird.
- **`OpenPGP:`** in signierten Mails: `id=<Fingerabdruck>`, `url=` (nur wenn veröffentlicht:
  keys.openpgp.org-Adresse nach Fingerabdruck, sonst die WKD-Adresse), `preference=signencrypt` bei
  *Verschlüsselung bevorzugen*, sonst `sign`.
- **Öffentlichen Schlüssel anhängen** je Identität (Standard aus): Anhang `application/pgp-keys`,
  `OpenPGP_0x<Schlüssel-ID>.asc`.
- **Betreff verschlüsseln** (Standard an): Beim Verschlüsseln trägt der innere Teil die Kopfzeilen nach
  RFC 9788 (`hp="cipher"`, für ältere Leser wie Thunderbird zusätzlich `protected-headers="v1"`, dazu
  `HP-Outer:` für die außen abweichenden Felder), außen steht als Betreff `[...]` nach der Richtlinie
  `hcp_baseline` (Comments und Keywords fallen außen weg). Kein „Legacy Display“-Teil. Gilt für OpenPGP
  und S/MIME. Liste, Postausgang und Gesendet zeigen außen `[...]`, weil Entschlüsseltes nicht in den
  Cache darf; den echten Betreff zeigt erst die geöffnete Mail. *(Korrigiert bei der Umsetzung von
  Teil A, 23.12.2026: zuerst stand hier nur `protected-headers="v1"`.)*
- **Verschlüsseln, wenn möglich** je Identität (Standard aus): schaltet *Verschlüsseln* von selbst ein,
  sobald für alle Empfänger ein angenommener Schlüssel vorliegt; ohne die Einstellung bleibt es beim
  heutigen Vorschlag. Haben Identität und alle Empfänger `prefer-encrypt=mutual`, schaltet Franko auch
  ohne die Einstellung ein (Autocrypt-Empfehlung).

### 2. Übernehmen

- Jede Zuordnung Adresse → Schlüssel hat einen Zustand: **angeboten**, **angenommen**, **überprüft**.
  Angebotene Schlüssel prüfen Signaturen (Siegel gelb, Hinweis „Schlüssel nicht übernommen“);
  verschlüsselt wird nur an angenommene.
- **Angebote** entstehen aus: `Autocrypt:`, `Autocrypt-Gossip:` (nur aus verschlüsselten Mails mit
  gültiger Signatur), angehängten Schlüsseln (`application/pgp-keys` oder `.asc` mit öffentlichem
  Schlüssel), der `OpenPGP:`-Kopfzeile (Abruf von `url` nur `https`, nur auf Klick) und der Suche nach dem
  Fingerabdruck eines unbekannten Signaturschlüssels.
- Im Mailkopf eine Leiste, kein Dialog: „<Name> hat einen OpenPGP-Schlüssel mitgeschickt.“ mit
  Fingerabdruck, **Schlüssel übernehmen** und **Nicht übernehmen** (danach Hinweisleiste mit
  **Rückgängig**). Angebote aus Gossip erscheinen nicht im Mailkopf, sondern am Empfänger-Chip und in der
  Liste **ANGEBOTENE SCHLÜSSEL** auf **Schlüssel & Zertifikate**.
- **Schlüssel aus Mails**: *Nachfragen* (Standard) · *Automatisch übernehmen* · *Nie*. Bei *Nie* merkt
  sich Franko keine Angebote.
- **Treffer adressprüfender Verzeichnisse** (WKD, DANE mit DNSSEC, keys.openpgp.org und
  keys.mailvelope.com nach Adresse) gelten direkt als angenommen – für Kontakte und für die Suche beim
  Verfassen, wie heute der WKD-Knopf. Treffer nach Fingerabdruck (auch HKP) sind Angebote.
- **Updates** eines angenommenen Schlüssels (gleicher Fingerabdruck: neue Eigensignaturen, Ablauf,
  Unterschlüssel, Widerruf) führt Franko ohne Nachfrage zusammen, gleich aus welcher Quelle. Ein anderer
  Schlüssel für eine Adresse mit angenommenem Schlüssel wird nur angeboten; die Leiste im Mailkopf nennt den
  Wechsel, in den Siegel-Details bleibt **Neuen Schlüssel annehmen**.
- **Import-Hygiene:** Beglaubigungen Dritter und User-Attribute (Fotos) werden verworfen; Schlüssel aus
  Verzeichnissen nach Adresse behalten nur die User-ID dieser Adresse; Größengrenze 256 KB je Abruf,
  32 KB je Kopfzeile. Die Bereinigung läuft vor der Prüfung der Bindungen, auch beim Import von Hand.
  **Nicht übernehmen** behält die Schlüsseldatei (für **Rückgängig**), zeigt sie aber nirgends an.
- Franko führt je Adresse den Autocrypt-Zustand (`last_seen`, Zeitstempel der Kopfzeile,
  `prefer-encrypt`).
- **Bestand:** Schlüssel, die vor M17 ohne Nachfrage übernommen wurden, bleiben angenommen.

### 3. Adressbuch

- Kontakt mit Abschnitt **OpenPGP-Schlüssel**: Fingerabdruck, Quelle, Zustand; **Suchen**,
  **Importieren …**, **Entfernen**, **Als überprüft markieren**.
- `contacts.vcf` bekommt je Schlüssel `KEY;PREF=1:openpgp4fpr:<FPR>`. **Mit Schlüsseln exportieren**
  bettet ihn als `KEY:data:application/pgp-keys;base64,…` ein. Beim Import übernimmt Franko eingebettete
  Schlüssel (4.0 `data:` und 3.0 `KEY;TYPE=PGP;ENCODING=b`) wie einen manuellen Import; ein Verweis ohne
  Schlüssel in der Ablage löst eine Suche nach dem Fingerabdruck aus.
- Neue oder importierte Kontakte: Suche im Hintergrund nach allen Adressen (gedrosselt).
- **Absender zu Kontakten hinzufügen** im Mailkopf übernimmt auf Wunsch einen angebotenen Schlüssel mit.

### 4. Suchen

- Reihenfolge je Adresse: WKD (erweitert, dann direkt) → DANE `OPENPGPKEY` (nur mit geprüftem DNSSEC,
  sonst übersprungen) → keys.openpgp.org (`by-email`) → keys.mailvelope.com (wenn gewählt). Der erste
  Treffer gewinnt. HKP (keyserver.ubuntu.com, wenn gewählt) nur nach Fingerabdruck; das Ergebnis muss
  genau diesen Fingerabdruck haben.
- **Automatisch suchen** (Standard an): beim Verfassen für Empfänger ohne Schlüssel, für neue Kontakte;
  im Siegel bei unbekanntem Signaturschlüssel **Schlüssel suchen** (nur auf Klick). Der Knopf im
  Verfassen-Fenster heißt **Schlüssel suchen** und fragt alle gewählten Verzeichnisse.
- **Schlüssel regelmäßig aktualisieren** (Standard an): jeder angenommene fremde Schlüssel etwa alle
  7 Tage, Zeitpunkt je Schlüssel zufällig gestreut, einzeln und nacheinander; bei WKD-Schlüsseln per WKD,
  sonst nach Fingerabdruck bei keys.openpgp.org (wenn gewählt).
- Abrufe im Modul `franko-discovery::keys` über `franko_net::http` (ohne Cookies und Referrer, Zeit- und
  Größengrenzen); DNS mit `hickory-resolver` (`dnssec-ring`). `franko-crypto` bleibt ohne Netz.

### 5. Veröffentlichen

- **Veröffentlichen …** auf der Karte des eigenen Schlüssels, nach dem Erzeugen angeboten. Ziele mit
  Haken: **keys.openpgp.org** (an), **Web Key Directory deines Anbieters** (an, wenn der Anbieter den
  Web Key Service anbietet, sonst gesperrt mit Hinweis), **keys.mailvelope.com** (aus),
  **keyserver.ubuntu.com** (aus, mit Warnung „Von diesem Server lässt sich der Schlüssel nie mehr
  löschen.“).
- **keys.openpgp.org:** `upload`, dann `request-verify` für die Adressen des Schlüssels (Sprache der
  Oberfläche). Die Bestätigungsmail erkennt Franko im Cache und zeigt **Adresse bestätigen** (öffnet den
  Link im Browser).
- **Web Key Service:** Submission-Adresse aus `/.well-known/openpgpkey/…/submission-address`, deren
  Schlüssel per WKD; Schlüssel als `application/pgp-keys`, verschlüsselt an die Submission-Adresse, über
  den SMTP-Server der Identität. Die Bestätigungsanfrage (`application/vnd.gnupg.wks`) erkennt Franko und
  zeigt **Veröffentlichung bestätigen**; die Antwort geht ebenfalls per SMTP.
- **WKD-Dateien exportieren** für eigene Domains: `hu/<hash>` und `policy` für die direkte und die
  erweiterte Methode.
- **keys.mailvelope.com** (`POST /api/v1/key`, Bestätigung per Mail wie oben) und **HKP** (`/pks/add`).
- Franko merkt sich je Schlüssel, wo er veröffentlicht ist, und zeigt den Stand auf der Karte. Nach
  Verlängern, neuer Adresse oder Widerruf lädt es automatisch an dieselben Ziele hoch (neue Adressen
  brauchen dort wieder eine Bestätigung).

### 6. Eigener Schlüssel

- Neue Schlüssel laufen nach **3 Jahren** ab. **Gültigkeit verlängern …** (1, 2 oder 3 Jahre) erneuert
  die Eigensignaturen von Primär- und Unterschlüsseln; Hinweis 30 Tage vor Ablauf auf der Schlüsselseite
  und im Verfassen-Fenster.
- Beim Erzeugen (und beim Import eines geheimen Schlüssels) legt Franko ein Widerrufszertifikat ab
  (`<FPR>.rev.asc`). **Widerrufen …** mit Grund (kompromittiert, ersetzt, nicht mehr genutzt) ist
  unumkehrbar und fragt deshalb in der Karte nach; der Widerruf geht an alle Veröffentlichungsziele, der
  Schlüssel signiert nicht mehr und wird nicht mehr per Autocrypt verteilt.
- **Adresse hinzufügen**, wenn eine Identität eine Adresse hat, die dem Schlüssel fehlt (neue User-ID).
- **Auf anderes Gerät übertragen …**: Autocrypt Setup Message (Mail an sich selbst, per IMAP in den
  Posteingang gelegt, Setup-Code wird einmal angezeigt). Eine eingehende Setup Message zeigt
  **Schlüssel einrichten** und fragt den Setup-Code ab.

### Einstellungen

```toml
[crypto]
key-offers = "ask"            # "ask" | "accept" | "never"
auto-lookup = true
refresh = true
directories = ["wkd", "dane", "keys.openpgp.org"]   # zusätzlich "keys.mailvelope.com", "keyserver.ubuntu.com"
encrypt-subject = true

[[account.identities]]
sign = true                   # gibt es seit M12
autocrypt = true              # Standard an, nur geschrieben, wenn aus
prefer-encrypt = false
encrypt-when-possible = false
attach-key = false
```

### Nicht dabei

- Web of Trust (Beglaubigungen anderer auswerten oder selbst beglaubigen): passt nicht zu TOFU,
  Beglaubigungen Dritter werden wegen Key-Flooding verworfen.
- Autocrypt v2, v6-Schlüssel, Post-Quanten-Verfahren: noch Draft, GnuPG liest v6 nicht – beobachten.
- Smartcards und GnuPG-Anbindung: nach V1 (Konzept).
- Schlüssel aus den Adressbüchern des Systems.

## Folgen

- **`franko-crypto`:** Autocrypt erzeugen (verkleinerter Schlüssel), Gossip erzeugen und lesen,
  `OpenPGP:` erzeugen und lesen, geschützte Kopfzeilen erzeugen, angehängte Schlüssel erkennen,
  Schlüssel zusammenführen, Import-Hygiene, Zustände (angeboten/angenommen/überprüft), Autocrypt-Zustand
  und Veröffentlichungen in `state.toml`, Ablauf und Verlängern, Widerruf, User-ID hinzufügen, Setup
  Message, WKS-Nachrichten. Weiter ohne Netz.
- **`franko-discovery`:** Modul `keys` (WKD aus `franko-app` hierher, DANE, VKS, Mailvelope, HKP,
  Submission-Adresse); Feature `dnssec-ring` für `hickory-resolver`.
- **`franko-core`:** `[crypto]` in `Settings`, neue Felder der Identität, vCard-Eigenschaft `KEY`.
- **`franko-app`:** Leisten im Mailkopf, Chips im Verfassen-Fenster, Seite **Schlüssel & Zertifikate**
  (neue Gruppen **ANGEBOTENE SCHLÜSSEL**, **SCHLÜSSELVERZEICHNISSE**, Knöpfe auf der eigenen Karte),
  Identitätsseite, Kontakte, Hintergrundaufgaben für Suche und Aktualisierung.
- **Tests:** Round-Trip gegen GnuPG (Autocrypt-`keydata`, Gossip, geschützte Kopfzeilen), Mock-Server für
  WKD/VKS/Mailvelope/HKP, nachgebaute DNS-Antworten für DANE, WKS gegen `gpg-wks-server` in der
  Docker-Testumgebung, Thunderbird-Fixtures für Angebote und geschützte Kopfzeilen.
- **Hilfe (de/en):** `sicherheit/schluessel-verwalten.md`, `sicherheit/verschluesselung.md`,
  `schreiben/kontakte.md`, `schreiben/identitaeten-und-signaturen.md`, `referenz/einstellungen.md`;
  `HILFE-ANNAHMEN.md`. **Datenschutzerklärung Ziffer 8** mit jeder neuen Verbindung (Verzeichnisse,
  DNS, Aktualisierung, Hochladen, WKS-Mails).
- **Konzept:** Abschnitt „S/MIME und OpenPGP“ (Schlüssel und Zertifikate) und Entscheidungstabelle;
  M12 verweist für Autocrypt-Schreiben auf M17.
