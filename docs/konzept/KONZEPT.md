# Franko – Konzept & Designvorschlag V1

Stand: 15.12.2026 · Export des Konzept-Dokuments aus der Konzeptphase. Ab der Übergabe ist **diese Datei im Repo die Quelle der Wahrheit**; Änderungen hier pflegen und größere Entscheidungen als ADR unter `docs/adr/` festhalten.

## Zusammenfassung

Franko ist in V1 ein reiner IMAP-Mailclient für Windows, Linux und macOS, gebaut mit Rust und Iced: drei Bereiche, eine Aktionsleiste, kein Kalender, keine Plugins. „Feature complete“ heißt hier: alles für den Mail-Alltag mit mehreren Konten und mehreren parallel genutzten Clients ist da – und nichts darüber hinaus.

Das Kernstück sind **virtuelle Sonderordner**: Ein Eintrag wie „Gesendet“ zeigt die Mails aus beliebig vielen IMAP-Ordnern (z. B. `Sent` und `Gesendet`), Aktionen schreiben in einen festgelegten Default-Ordner. Darauf bauen Spam-Knopf, konfigurierbare Verschiebe-Knöpfe und der gemeinsame Posteingang auf.

**Leitprinzipien**

- **Eine Ansicht.** Lesen, Ordnen und Suchen passieren im Hauptfenster; eigene Fenster nur für Nachrichten (Doppelklick), Verfassen, Einstellungen und About.
- **Rückgängig statt Rückfrage.** Verschieben, Löschen und Spam laufen ohne Bestätigungsdialog und sind per Strg+Z oder Hinweisleiste umkehrbar.
- **Tastatur und Maus gleichwertig.** Jede Aktion hat ein Kürzel; Drag & Drop und Kontextmenü decken dieselben Aktionen ab.
- **Der Server bleibt die Wahrheit.** Lokaler Cache für Tempo und Offline-Lesen, aber keine Ablage, die andere Clients nicht sehen.
- **Sicher als Default.** Implizites TLS, externe Inhalte blockiert, Passwörter im Schlüsselbund des Betriebssystems.
- **Lizenzsauber.** Nur MIT-kompatible Abhängigkeiten, im Build geprüft und im About-Dialog vollständig gelistet.

## Name: Franko

Der Client heißt **Franko**. „franko“ ist ein alter Kaufmanns- und Postbegriff für „portofrei für den Empfänger“, aus dem Italienischen *porto franco* („Beförderung frei“), daher auch *frankieren*. Das passt zu einem freien MIT-Programm: Die Post kommt an, und der Empfänger zahlt nichts. Der Arbeitstitel Kea wurde verworfen, weil der Name durch den DHCP-Server ISC Kea im Netzwerk-Umfeld besetzt ist.

| Prüfung | Ergebnis |
| --- | --- |
| Mail-Programme namens Franko | Keine gefunden |
| Software namens Franko | Eine Shopify-App, die NPS-Umfragen per Mail verschickt (anderer Markt) |
| crates.io `franko` | Frei |
| Markenregister (DPMA, EUIPO) | Nicht abgefragt (Stand 23.12.2026, veröffentlicht ist 0.10.2); in TMview prüfen (Klassen 9 und 42) |

**Konventionen:** Produktname Franko, Repo, Crate und Programmdatei `franko`, Projektseite <https://franko-mail.org/> über GitHub Pages. Das ist eine Einschätzung, keine Rechtsberatung.

### Geprüfte Alternativen

Geprüft per Websuche nach Mail-Programmen und Software gleichen Namens sowie auf crates.io; Markenregister sind auch hier nicht abgefragt.

| Name | Bezug | Gefunden | Einschätzung |
| --- | --- | --- | --- |
| Franko | „franko“ = Porto bezahlt, frankiert | Eine Shopify-App, die NPS-Umfragen per Mail verschickt; Crate frei | Beste Wahl: kurz, klarer Post-Bezug, im Mail-Client-Umfeld frei |
| Depesche | Eilnachricht, Telegramm | Kein Mail-Programm gefunden; Crate frei | Gut, aber deutsch und dreisilbig |
| Rohrpost | Rohrpost-Systeme | Keine Software gefunden; Crate frei | Gut und eigenständig, aber lang und international schwer |
| Siegel | Briefsiegel, passt zu Signatur und Verschlüsselung | Crate belegt (Speicher für Geheimnisse); gleich gesprochene Büromarke Sigel | Möglich, Verwechslungsrisiko |
| Postel | Jon Postel, Robustheitsprinzip beim Mail-Parsen | Crate belegt; Namensraum „Post…“ dicht (Postbox, Postage, Postler, Postilion) | Möglich, wenig unterscheidbar |
| Porto | Briefporto | Crate belegt; Stadtname, schwach unterscheidbar | Eher nicht |
| Bote | Bote, Kurier | Python-Bibliothek `bote` für Mailversand | Eher nicht |

**Ausgeschieden**, weil schon ein Mail-Programm oder Mail-Werkzeug so heißt: Missive (Team-Mailclient), Kuvert (Debian-Werkzeug, das Mails signiert und verschlüsselt), Brev (zu nah an der Mail-Plattform Brevo), Taube (macOS-Mailclient „Brieftaube“ mit Rust-Kern), Tern (Android-Mailclient Sterna, „tern-mail“).

## Scope V1

V1 umfasst Empfangen per IMAP, Versenden per SMTP-Submission und alles zum Lesen, Ordnen und Schreiben. Alles andere ist vorerst Out of Scope, aber nicht ausgeschlossen.

**Annahme:** „Nur IMAP“ meint das Postfach-Protokoll. Zum Versenden braucht der Client zusätzlich SMTP (Submission nach RFC 8314) – sonst gäbe es nichts, woran Signaturen hängen.

| Bereich | In V1 | Nicht in V1 |
| --- | --- | --- |
| Protokolle | IMAP4rev1 und IMAP4rev2, SMTP-Submission | POP3, JMAP, Exchange/EWS, Microsoft Graph, Gmail-API |
| Anmeldung | Passwort, alle gängigen SASL-Verfahren, OAuth2 per SASL, Client-Zertifikate | Provider-eigene Login-Wege außerhalb von IMAP/SMTP, GSSAPI/Kerberos |
| Ordner | Ordnerbaum, virtuelle Sonderordner mit Mehrfachzuordnung, gemeinsamer Posteingang, Ordner anlegen/umbenennen/löschen/abonnieren | Serverseitige Filter (Sieve), ACL-Verwaltung geteilter Ordner |
| Lesen | Text, HTML, Anhänge, eingebettete Mails, alle gängigen Zeichensätze, Quelltext-Ansicht, Bilder-Freigabe | Kalendereinladungen auswerten (nur als .ics-Anhang) |
| Ordnen | Threads, Spam-Knopf, Verschiebe-Knöpfe, Drag & Drop, Mehrfachauswahl, Rückgängig, Suche | Lokale Filterregeln, Labels/Tags-Verwaltung |
| Schreiben | Text und formatiert (WYSIWYG mit Bildern, ADR 0021), Rechtschreibprüfung, Antworten, Weiterleiten, Entwürfe, Identitäten, Signaturen, Postausgang | Vorlagen, Serienbriefe, zeitversetztes Senden |
| Kontakte | Autovervollständigung aus gesehenen Adressen; kleines Adressbuch (Name, Adressen, Notiz) als vCard mit Import/Export; Adressbücher des Systems lesend, wo per API erreichbar (ADR 0015) | Kontaktverwaltung mit Gruppen, Fotos, Telefon; CardDAV |
| Kryptografie | S/MIME und OpenPGP: prüfen, entschlüsseln, signieren, verschlüsseln; OpenPGP-Schlüssel verteilen (Autocrypt), finden (WKD, DANE, Schlüsselverzeichnisse), veröffentlichen und pflegen (ADR 0023) | Smartcards und Hardware-Token, GnuPG-Anbindung, Web of Trust |
| Sonstiges | Hell/Dunkel, Benachrichtigungen, Tray-Zähler, About-Dialog | Kalender, Aufgaben, Notizen, Feeds, Plugins |

## Konten, Anmeldung und Sicherheit

Ein Konto besteht aus einem IMAP-Zugang, einem SMTP-Zugang und einer oder mehreren Identitäten. Der Client liest beim Verbinden die CAPABILITY-Liste, wählt automatisch das stärkste angebotene Verfahren und lässt sich pro Konto auf ein festes Verfahren zwingen.

**Kontodaten:** Anzeigename, Kontofarbe, IMAP- und SMTP-Server (Host, Port, Verbindungssicherheit, Anmeldeverfahren, Benutzername), Identitäten (Name, Adresse, Reply-To, Signaturen), Sonderordner-Zuordnung, Bilder-Regel, Sync-Umfang.

### Verbindungssicherheit

| Modus | Standard-Ports | Verhalten |
| --- | --- | --- |
| Implizites TLS | IMAP 993, SMTP 465 | Default, wie von RFC 8314 empfohlen |
| STARTTLS | IMAP 143, SMTP 587 | Pflicht-STARTTLS: Abbruch, wenn der Server es nicht anbietet, kein stilles Downgrade |
| Unverschlüsselt | IMAP 143, SMTP 587 | Nur nach expliziter Warnung, z. B. für localhost oder eine lokale Bridge |

Zertifikate prüft der Client gegen den Trust-Store des Betriebssystems, damit Firmen-CAs ohne Extra-Schritt funktionieren. Schlägt die Prüfung fehl, zeigt ein Dialog Aussteller, Gültigkeit und SHA-256-Fingerprint; „Diesem Zertifikat vertrauen“ pinnt es für genau dieses Konto. Client-Zertifikate lassen sich als PKCS#12 oder PEM hinterlegen.

### Anmeldeverfahren

| Verfahren | Einsatz | Hinweis |
| --- | --- | --- |
| SCRAM-SHA-256 / -SHA-1, jeweils mit -PLUS (Channel Binding) | Bevorzugt, wenn angeboten | Passwort verlässt den Client nie im Klartext |
| PLAIN, LOGIN (SASL und IMAP-LOGIN-Befehl) | Standardfall | Nur über TLS erlaubt |
| CRAM-MD5 | Altserver | Nur auf ausdrücklichen Wunsch |
| OAUTHBEARER (RFC 7628), XOAUTH2 | OAuth2-Provider | Login im System-Browser mit PKCE, Tokens werden automatisch erneuert |
| EXTERNAL | Client-Zertifikat | Anmeldung allein über das TLS-Zertifikat |
| GSSAPI (Kerberos) | Firmennetze | Nicht in V1 |

Passwörter und Tokens liegen im Schlüsselbund des Betriebssystems (Windows Credential Manager, macOS Keychain, Secret Service/KWallet). Gibt es keinen, fragt der Client beim Start nach; eine Klartext-Datei gibt es nicht.

### Autodiscovery (Kann, kein Muss)

Der Assistent fragt nur Name, Adresse und Passwort und probiert dann in dieser Reihenfolge:

1. Autoconfig-Datei des Providers: `https://autoconfig.<domain>/mail/config-v1.1.xml`, danach `https://<domain>/.well-known/autoconfig/mail/config-v1.1.xml` – das Format, das Thunderbird, Evolution, KMail und K-9 nutzen und das die IETF gerade als `draft-ietf-mailmaint-autoconfig` standardisiert.
2. Thunderbird-ISPDB (`autoconfig.thunderbird.net/v1.1/<domain>`).
3. MX-Eintrag der Domain auflösen und den Hoster in der ISPDB nachschlagen.
4. DNS-SRV-Einträge nach RFC 6186 (`_imaps._tcp`, `_submissions._tcp`, `_submission._tcp`).
5. Raten (`imap.`, `mail.`, `smtp.` + Domain) und mit einer Test-Verbindung prüfen.

Das Ergebnis wird immer angezeigt und ist editierbar. Konfigurationen, die nur per HTTP kommen, markiert der Assistent als unsicher. Die manuelle Eingabe ist jederzeit ein Klick entfernt.

## Ordnerbaum und Sonderordner

Sonderordner sind im Client **Rollen**: Jeder Rolle lassen sich pro Konto beliebig viele IMAP-Ordner zuordnen, genau einer davon ist das Default-Ziel. Die Liste zeigt die Mails aller zugeordneten Ordner, jede Aktion, die in die Rolle schreibt, landet im Default.

RFC 6154 lässt ausdrücklich zu, dass mehrere Ordner dasselbe Special-Use-Attribut tragen – die Mehrfachzuordnung ist also protokollkonform und nicht nur ein Workaround.

![Eine Rolle liest aus allen Quellordnern und schreibt nur ins Default-Ziel](../design/diagramme/rollen-und-default-ziel.png)

Gelesen wird aus allen angehakten Ordnern, geschrieben (akzentfarbige Pfeile) nur in das Default-Ziel; ein nicht angehakter Vorschlag bleibt wirkungslos.

### Rollen

| Rolle | IMAP-Attribut | Typische Quellordner | Default-Ziel (Beispiel) |
| --- | --- | --- | --- |
| Posteingang | INBOX | INBOX | INBOX (fest) |
| Entwürfe | `\Drafts` | Drafts, Entwürfe | Drafts |
| Gesendet | `\Sent` | Sent, Gesendet, Sent Items, Gesendete Objekte | Sent |
| Archiv | `\Archive` | Archive, Archiv | Archive |
| Spam | `\Junk` | Junk, Spam, Junk-E-Mail | Junk |
| Papierkorb | `\Trash` | Trash, Papierkorb, Deleted Items, Gelöschte Elemente | Trash |

`\All` und `\Flagged` werden als normale Ordner angezeigt, wenn der Server sie anbietet; der Client baut sie nicht selbst nach.

### Zuordnung

1. **Server-Attribute:** Ordner mit Special-Use-Attribut aus `LIST … RETURN (SPECIAL-USE)` werden zugeordnet; der erste wird Default.
2. **Namens-Heuristik:** Gleichnamige Ordner in gängigen Sprachen (Liste wie in der Tabelle, erweiterbar) werden als zusätzliche Quellen vorgeschlagen, aber nie automatisch Default.
3. **Bestätigen:** Beim Einrichten und jederzeit unter *Konto → Sonderordner* zeigt ein Dialog pro Rolle die Quellen mit Checkbox und einen Radio-Knopf für das Default-Ziel (Mockup im Designvorschlag).
4. **Optional auf den Server schreiben:** Bietet der Server `CREATE-SPECIAL-USE` oder `METADATA`, kann der Nutzer das Default als Attribut am Server setzen. Das ist bewusst Opt-in, weil es das Verhalten aller anderen Clients mitändert.

### Darstellung im Baum

- **Gemeinsam** (oben, einklappbar): Posteingang aller Konten; welche weiteren Rollen hier auftauchen (z. B. Gesendet, Entwürfe), ist wählbar. Schalter und Auswahl stehen unter **Allgemein**; je Konto lässt sich festlegen, ob es dazugehört (Backlog F5). Der Bereich erscheint, sobald zwei Konten dazugehören.
- **Pro Konto:** Kopfzeile mit Kontofarbe und Name, darunter die Rollen in fester Reihenfolge, danach die übrigen Ordner als Baum.
- Ordner, die einer Rolle zugeordnet sind, erscheinen nicht noch einmal im Baum (abschaltbar), damit nichts doppelt steht.
- Ungelesen-Zähler pro Eintrag; Rollen-Einträge summieren über alle Quellen.
- In Rollen mit mehreren Quellen zeigt die Liste den Quellordner als dezentes Label, im gemeinsamen Posteingang den Kontostreifen.

**Ordneraktionen** per Kontextmenü: Neuer Unterordner, Umbenennen, Verschieben (Drag & Drop im Baum), Löschen, Abonnieren, Alle als gelesen markieren, Spam/Papierkorb leeren.

**Semantik:** Eine Mail liegt immer in genau einem echten Ordner. Verschieben aus einer Rolle bewegt sie aus ihrem Quellordner, Verschieben in eine Rolle schreibt ins Default-Ziel, endgültiges Löschen im Papierkorb löscht im jeweiligen Quellordner.

## Nachrichtenliste und Lesen

Die Liste zeigt pro Mail Absender, Betreff, Datum und Status; die Vorschau rendert Text und HTML ohne Skripte, externe Inhalte erst nach Freigabe.

### Liste

- **Zeile:** Ungelesen-Punkt, Absender, Datum, Betreff, Icons für Anhang und Markierung; in gemeinsamen Ansichten ein 3-px-Kontostreifen links. Im Layout *nebeneinander* zweizeilig, im Layout *untereinander* einzeilig mit Spalten.
- **Sortierung:** Datum (Default), Absender, Betreff, Größe; Spalten im Layout *untereinander* ein-/ausblendbar und verschiebbar.
- **Schnellfilter** über der Liste: Ungelesen, Markiert, Mit Anhang.
- **Suche:** ein Feld, Bereich wählbar (Ordner, Konto, alle). Lokal per Volltextindex über den Cache, für nicht gecachte Inhalte ergänzt per IMAP `SEARCH`. Kurzsyntax: `from:`, `to:`, `subject:`, `has:attachment`, `is:unread`.
- **Mehrfachauswahl:** Die Vorschau zeigt dann „12 Nachrichten ausgewählt“ mit den passenden Aktionen statt einer Mail.
- **Große Ordner:** Die Liste ist virtualisiert und lädt nur sichtbare Zeilen aus dem Cache.

### Threads

- Die Liste fasst Mails zu Threads zusammen; das ist Default und pro Ordner abschaltbar. Grundlage sind die Header `References` und `In-Reply-To`, fehlen sie, hilft der Betreff (JWZ-Verfahren).
- **Thread-Zeile:** Teilnehmer, Betreff, Anzahl der Mails, letzte Aktivität, Ungelesen-Zahl. Klick oder Pfeil rechts klappt auf, Pfeil links zu.
- **Eigene Antworten** aus der Rolle Gesendet erscheinen im Thread mit (dezent markiert), damit der Verlauf vollständig ist; abschaltbar.
- **Aktionen** auf einer zugeklappten Thread-Zeile wirken auf alle Mails des Threads in der aktuellen Ansicht, nicht auf die eigenen Antworten in Gesendet.
- **Vorschau** einer Thread-Zeile: der Verlauf untereinander, gelesene Mails eingeklappt, die neueste offen.
- Threads berechnet Franko lokal im Cache, weil sie über mehrere Quellordner einer Rolle reichen; die IMAP-Erweiterung `THREAD` ist nicht nötig.

### Formate

| Inhalt | Darstellung |
| --- | --- |
| `text/plain` | Proportional oder Monospace (Einstellung), `format=flowed` (RFC 3676), Zitatebenen farbig abgesetzt, Links klickbar |
| `text/html` | Vorher bereinigt, ohne JavaScript, Formulare und Frames, gerendert mit eingebetteter HTML-Engine (siehe Architektur) |
| `multipart/alternative` | Wählbar: HTML bevorzugen (Default) oder Text bevorzugen; Umschalter in der Kopfzeile |
| `multipart/related` (`cid:`) | Eingebettete Bilder werden direkt angezeigt, sie zählen nicht als externe Inhalte |
| Anhänge | Leiste unter dem Kopf: Öffnen, Speichern, Alle speichern; Bild-Thumbnails |
| `message/rfc822` | Als eingebettete Mail aufklappbar oder im eigenen Fenster |
| `multipart/signed` (S/MIME, PGP) | Signatur wird geprüft, Ergebnis als Siegel im Mailkopf |
| Verschlüsselte Mails | Werden entschlüsselt, wenn der Schlüssel vorliegt; Schloss-Symbol im Mailkopf |
| `text/calendar` | Als .ics-Anhang, keine Kalenderfunktion |
| Zeichensätze, Header | Alle gängigen Zeichensätze inkl. UTF-7 und ISO-2022-JP; kodierte und internationalisierte Header (RFC 2047, RFC 6532) |

Der Kopfbereich zeigt Von, An, Cc, Datum und Betreff; „Details“ klappt alle Header auf, „Quelltext“ zeigt die Rohmail. `winmail.dat` (TNEF) bleibt in V1 ein normaler Anhang.

### Bilder und externe Inhalte

Externe Inhalte (Bilder, Stylesheets, Schriften) sind standardmäßig blockiert. Eine schmale Hinweisleiste über der Mail bietet: *Einmal laden · Immer für diesen Absender · Immer für diese Domain*.

| Einstellung (global, pro Konto überschreibbar) | Wirkung |
| --- | --- |
| Nie automatisch | Default, nur über die Hinweisleiste |
| Vertrauenswürdige Absender | Automatisch für Absender auf der Freigabeliste und Adressen, an die man selbst geschrieben hat |
| Immer | Automatisch für alle Mails außer Spam |

In der Spam-Rolle lädt der Client nie automatisch. Externe Inhalte werden ohne Cookies und ohne Referrer geladen; Linkziele stehen vor dem Öffnen in einer Statuszeile.

## Aktionen und Bedienung

Eine einzige, einzeilige Aktionsleiste über Liste und Vorschau trägt feste Aktionen und frei konfigurierbare Verschiebe-Knöpfe. Jede Aktion wirkt auf die ganze Auswahl, auch über Konten hinweg, und hat ein Tastenkürzel.

**Reihenfolge in der Leiste:** Neu · Antworten, Allen antworten, Weiterleiten · Archiv, Spam, Löschen · eigene Verschiebe-Knöpfe · Gelesen, Markieren · rechts die Suche. Passen nicht alle Knöpfe in die Breite, wandern die hinteren in ein „…“-Menü.

### Spam-Knopf

- Verschiebt die Auswahl in das Default-Ziel der Spam-Rolle des **jeweiligen** Kontos – im gemeinsamen Posteingang landet also jede Mail im Spam ihres eigenen Kontos.
- Setzt zusätzlich das IMAP-Keyword `$Junk` und entfernt `$NotJunk`, damit serverseitige Filter lernen können.
- In der Spam-Rolle wird daraus „Kein Spam“: zurück in den Posteingang, Keyword `$NotJunk`.

### Verschiebe-Knöpfe

Verschiebe-Knöpfe werden unter *Einstellungen → Aktionsleiste* angelegt, sortiert und ausgeblendet.

| Feld | Bedeutung |
| --- | --- |
| Bezeichnung | Tooltip, optional als Text neben dem Icon |
| Icon | Auswahl aus der mitgelieferten Icon-Bibliothek |
| Ziel | Eine **Rolle** (z. B. Archiv → Default-Ziel des jeweiligen Kontos) oder ein **konkreter Ordner** in einem Konto |
| Aktion | Verschieben (Default) oder Kopieren; optional zusätzlich als gelesen markieren |
| Tastenkürzel | Default Alt+1 bis Alt+9 in Leistenreihenfolge |

Rollen-Ziele funktionieren in jeder Ansicht und über alle Konten. Ein Knopf mit konkretem Ordner wirkt nur auf Mails seines Kontos und ist sonst ausgegraut (Tooltip erklärt warum). Verschieben zwischen Konten gibt es nur per Drag & Drop, mit Rückfrage.

### Auswahl, Drag & Drop, Fenster

- **Mehrfachauswahl:** Strg/Cmd+Klick, Shift+Klick, Strg/Cmd+A, Shift+Pfeiltasten.
- **Drag & Drop:** Mails auf einen Ordner ziehen = verschieben, mit Strg (macOS: Alt) = kopieren. Auf eine Rolle ziehen = ins Default-Ziel. Auf einen Ordner eines anderen Kontos = kopieren und im Quellkonto löschen, nach Rückfrage. Das Drag-Abbild zeigt die Anzahl.
- **Ordner** lassen sich im Baum per Drag & Drop umhängen.
- **Dateien** aus dem Dateimanager lassen sich ins Verfassen-Fenster ziehen. Anhänge aus dem Client heraus auf den Desktop ziehen ist in V1 nicht vorgesehen (siehe Risiken), dafür gibt es *Speichern unter*.
- **Doppelklick oder Enter** öffnet die Mail in einem eigenen Fenster mit eigener Aktionsleiste und Vor/Zurück-Navigation. Mehrere Mail-Fenster gleichzeitig sind möglich.
- **Kontextmenü** auf Mail und Ordner mit denselben Aktionen wie Leiste und Tastatur.

### Rückgängig statt Rückfrage

Verschieben, Spam, Löschen und Markieren laufen sofort und zeigen unten eine Hinweisleiste „3 Nachrichten nach Archiv verschoben – Rückgängig“ (8 Sekunden). Strg/Cmd+Z macht den letzten Schritt rückgängig. Rückfragen gibt es nur bei endgültigem Löschen (im Papierkorb oder mit Shift+Entf) und beim Verschieben zwischen Konten.

### Tastenkürzel (Default, frei belegbar)

| Aktion | Kürzel |
| --- | --- |
| Neue Mail | Strg+N |
| Antworten / Allen antworten / Weiterleiten | Strg+R / Strg+Shift+R / Strg+L |
| Archivieren | A |
| Spam / Kein Spam | J / Shift+J |
| Löschen / endgültig löschen | Entf / Shift+Entf |
| Gelesen umschalten / Markieren | M / S |
| Verschiebe-Knopf 1–9 | Alt+1 … Alt+9 |
| Im Fenster öffnen | Enter |
| Suche | Strg+F |
| Nächste / vorherige Mail | ↓ / ↑ |
| Rückgängig | Strg+Z |

Auf macOS ersetzt Cmd die Strg-Taste.

### Benachrichtigungen

Neue Mails im Posteingang lösen eine System-Benachrichtigung aus (Absender, Betreff), pro Konto abschaltbar. Ein Tray-/Dock-Symbol zeigt die Zahl ungelesener Mails in den Posteingängen aller Konten (auch wenn ein Konto nicht zur gemeinsamen Ansicht gehört); Schließen des Fensters minimiert optional in den Tray.

## Verfassen, Identitäten und Signaturen

Verfasst wird in einem eigenen Fenster mit Absender-Auswahl, Empfängerfeldern, Betreff, Editor und Anhangleiste. Signaturen hängen an Identitäten; ein Konto mit einer Adresse hat genau eine Identität, wer mehrere Absenderadressen pro Konto nutzt, legt mehrere an.

### Verfassen-Fenster

- **Von:** Auswahl aller Identitäten mit Kontofarbe. Beim Antworten wird die Identität gewählt, an die die Mail ging (An, Cc, Delivered-To); sonst das Konto des aktuellen Ordners.
- **An, Cc, Bcc:** Adressen als Chips, Autovervollständigung aus einem lokalen Verzeichnis gesehener Adressen (kein Adressbuch). Cc und Bcc sind eingeklappt, bis man sie braucht.
- **Editor, zwei Modi:** *Nur Text* oder *Formatiert*. Formatiert heißt (ab M16, ADR 0021): Man schreibt direkt in der formatierten Ansicht – fett, kursiv, unterstrichen, Links, Überschrift, Listen, Zitat und Bilder, deren Größe man am Bild einstellt; Markdown-Kürzel wirken als Schnellformat. Versand als `multipart/alternative` mit Text- und HTML-Teil, Bilder als `multipart/related` mit `Content-ID`. Bis M16 ist *Formatiert* Markdown mit kleiner Leiste. (Ursprünglich war WYSIWYG für V1 ausgeschlossen; Tim hat es nach 0.9 vorgezogen, Backlog F4.)
- **Antworten und Weiterleiten:** Zitat unter oder über der eigenen Antwort (pro Identität). Weiterleiten inline oder als Anhang; *als Anhang* erhält das Original-HTML unverändert.
- **Anhänge:** Knopf oder Dateien ins Fenster ziehen. Warnung, wenn die Größe das vom SMTP-Server gemeldete Limit (`SIZE`) übersteigt.
- **Prüfungen vor dem Senden:** leerer Betreff; Wörter wie „Anhang“ oder „attached“ im Text, aber kein Anhang.

### Rechtschreibprüfung

Franko prüft beim Schreiben mit der Rechtschreibprüfung bzw. den Wörterbüchern des Betriebssystems und liefert selbst keine Wörterbücher aus. Ist für eine Sprache nichts installiert, bleibt die Prüfung für sie aus, und die Sprachauswahl sagt das.

| Plattform | Quelle | Anbindung | Lizenz der Anbindung |
| --- | --- | --- | --- |
| Windows | Windows-Rechtschreibprüfung (`ISpellChecker`) | `windows`-Crate | MIT oder Apache-2.0 |
| macOS | `NSSpellChecker` | `objc2-app-kit` | MIT |
| Linux | Installierte Hunspell-Wörterbücher (z. B. Paket `hunspell-de`) | [`spellbook`](https://docs.rs/crate/spellbook/0.4.2/source/Cargo.toml) (Empfehlung, ADR 0008) oder zur Laufzeit geladene System-`libhunspell` | MPL-2.0 (Einzelfreigabe) bzw. nichts gebündelt |

- Sprache pro Mail umschaltbar, Default je Identität.
- Rechtsklick auf ein markiertes Wort: Vorschläge, *Ignorieren*, *Zum Wörterbuch hinzufügen* (eigenes Benutzerwörterbuch von Franko).
- Markierung: Der Iced-Editor kann keine Wellenlinien zeichnen (ADR 0007); Fehler werden farbig hervorgehoben (Token `spellError`).

### Entwürfe und Versand

- Entwürfe werden laufend lokal gesichert und beim Schließen sowie in Intervallen per `APPEND` ins Default-Ziel der Rolle Entwürfe geschrieben.
- Senden geht per SMTP-Submission. Danach legt der Client eine Kopie im Default-Ziel von Gesendet ab; das ist pro Konto abschaltbar, weil manche Server das selbst tun.
- Ohne Verbindung landet die Mail im **Postausgang** und geht automatisch raus, sobald der Server erreichbar ist.
- Optional: *Senden verzögern* um wenige Sekunden mit Rückgängig-Knopf.

### Signaturen

- Signaturen werden zentral als benannte Liste gepflegt, jeweils als Text oder formatiert (gleicher Editor wie beim Verfassen).
- Jede Identität hat eine Default-Signatur für neue Mails und eine für Antworten und Weiterleitungen; beide dürfen „keine“ sein.
- Im Verfassen-Fenster lässt sich die Signatur per Auswahl wechseln. Wechselt man die Absender-Identität, tauscht der Client die Signatur automatisch, solange sie nicht von Hand geändert wurde.
- Position über oder unter dem Zitat einstellbar; Trennzeile ` --  ` nach RFC 3676 optional.
- Formatierte Signaturen können Bilder enthalten (z. B. ein Logo; M16, ADR 0021). Gespeichert wird die Signatur als HTML in den Einstellungen, die Bilder als Dateien im Ordner `signatures` neben `settings.toml`; beim Einsetzen werden sie Dateien des Entwurfs und gehen eingebettet mit. In Mails im Modus *Nur Text* steht die Textfassung ohne Bilder.

## S/MIME und OpenPGP

Franko prüft, entschlüsselt, signiert und verschlüsselt in V1 sowohl S/MIME als auch OpenPGP (PGP/MIME). Beides läuft über reine Rust-Bibliotheken mit permissiver Lizenz; GnuPG und Sequoia sind nicht eingebunden.

### Lesen

- **Siegel im Mailkopf:** grün „Signatur gültig“, gelb „gültig, Schlüssel aber unbekannt oder neu“, rot „ungültig oder verändert“. Ein Klick zeigt Zertifikat bzw. Fingerprint.
- **Verschlüsselte Mails** werden beim Öffnen entschlüsselt, ein Schloss im Kopf zeigt es an. Der Klartext landet nicht im Cache; die Volltextsuche findet ihn deshalb nicht.
- **Inline-PGP** (`-----BEGIN PGP MESSAGE-----`) wird gelesen, aber nie erzeugt.

### Schreiben

- Zwei Schalter im Verfassen-Fenster: *Signieren* und *Verschlüsseln*. Das Verfahren (S/MIME oder OpenPGP) und ob standardmäßig signiert wird, legt die Identität fest.
- Verschlüsseln geht nur, wenn für alle Empfänger ein Schlüssel oder Zertifikat vorliegt; fehlende sind am Empfänger-Chip markiert. Liegen alle vor, schlägt Franko Verschlüsseln von sich aus vor.
- Die Kopie in Gesendet wird zusätzlich für den Absender verschlüsselt, damit sie lesbar bleibt.
- Entwürfe mit *Verschlüsseln* und Antworten auf verschlüsselte Mails werden nur an den eigenen Schlüssel verschlüsselt abgelegt, lokal wie im Entwürfe-Ordner (ADR 0020).

### Schlüssel und Zertifikate

- **Eigene:** OpenPGP-Schlüssel erzeugen oder importieren, S/MIME-Zertifikat als PKCS#12 importieren. Private Schlüssel liegen passphrasegeschützt im Datenverzeichnis; die Passphrase liegt im Schlüsselbund des Betriebssystems oder wird – ohne Schlüsselbund – abgefragt (ADR 0020).
- **Eigene verteilen (ADR 0023):** `Autocrypt:` in jeder Mail einer Identität mit eigenem OpenPGP-Schlüssel, `Autocrypt-Gossip:` beim Verschlüsseln an mehrere, `OpenPGP:` in signierten Mails, auf Wunsch der Schlüssel als Anhang. Beim Verschlüsseln wird der Betreff mit verschlüsselt (RFC 9788).
- **Fremde:** aus signierten Mails, Autocrypt, Gossip und angehängten Schlüsseln als **Angebot**, das erst nach Bestätigung zum Verschlüsseln gilt (einstellbar: nachfragen, automatisch, nie); Treffer adressprüfender Verzeichnisse (WKD, DANE, keys.openpgp.org) gelten direkt. Gesucht wird automatisch beim Verfassen und für Kontakte, angenommene Schlüssel werden regelmäßig aktualisiert; HKP-Server nur nach Fingerabdruck. Kontakte verweisen per `KEY:openpgp4fpr:` auf ihren Schlüssel. Manueller Import wie bisher.
- **Veröffentlichen und pflegen (ADR 0023):** nur auf Klick bei keys.openpgp.org, beim Web Key Service des Anbieters, optional keys.mailvelope.com und keyserver.ubuntu.com; WKD-Dateien für eigene Domains. Neue Schlüssel laufen nach drei Jahren ab und lassen sich verlängern, widerrufen, um Adressen ergänzen und per Autocrypt Setup Message auf andere Geräte übertragen.
- **Vertrauen:** OpenPGP nach „Trust on first use“ mit Fingerprint-Vergleich; S/MIME-Ketten gegen den Trust-Store des Systems.
- Eine eigene Einstellungsseite *Schlüssel & Zertifikate* zeigt alles an einer Stelle.

### Bausteine

| Aufgabe | Crate | Lizenz | Bemerkung |
| --- | --- | --- | --- |
| OpenPGP | [`pgp` (rPGP)](https://github.com/rpgp/rpgp) | MIT oder Apache-2.0 | Reines Rust, deckt Autocrypt 1.1 ab |
| S/MIME | [`cms` (RustCrypto)](https://docs.rs/crate/cms/latest) | Apache-2.0 oder MIT | CMS nach RFC 5652; darüber `smime-tree` (MIT oder Apache-2.0) als Kandidat prüfen |
| Nicht nutzbar | [`sequoia-openpgp`](https://sequoia-pgp.org/blog/2021/10/18/202110-sequoia-pgp-is-now-lgpl-2.0/) | LGPL-2.0-or-later | Widerspricht der Lizenz-Policy |

## Designvorschlag

Ruhige Flächen, eine einzige Akzentfarbe (Petrol) für Auswahl, Primärknopf und Ungelesen-Status, Kontofarben nur als Streifen, Punkt und Chip – und genau eine Aktionsleiste. Alle Layoutvarianten bestehen aus denselben drei Bausteinen: Ordnerleiste, Liste, Vorschau.

Alle Screens liegen zusätzlich editierbar auf der Design-Canvas [Franko – Design](https://claude.ai/artifact/UAC8ffRTd5JkAvPu1rG8BZ), dort auch eine Gestaltungsübersicht mit Farben, Schrift und Bausteinen.

### Layout-Varianten

| Einstellung | Optionen | Default |
| --- | --- | --- |
| Ordnerleiste | Links, rechts, ausgeblendet | Links |
| Liste und Vorschau | Nebeneinander, untereinander, nur Liste | Nebeneinander |
| Listenzeilen | Zweizeilig, einzeilig mit Spalten | Folgt dem Layout |
| Dichte | Komfortabel, kompakt | Komfortabel |
| Farbschema | System, hell, dunkel | System |

Bereichsbreiten und -höhen lassen sich ziehen und werden gespeichert. Franko zeichnet seine Fensterleiste selbst: Minimieren, Maximieren und Schließen sitzen rechts in der Aktionsleiste, die leere Fläche zieht das Fenster (ADR 0014; unter macOS die Ampelknöpfe des Systems). Wer die Leiste des Systems möchte, etwa mit einem Tiling-Fenstermanager, schaltet sie unter **Darstellung** ein.

### Sprache

Die Oberfläche spricht Deutsch und Englisch (ADR 0013). Vorgabe ist die Sprache des Systems: Deutsch bei deutschem System, sonst Englisch; unter **Darstellung → Sprache** lässt sie sich festlegen. Zahlen, Datumsangaben und die Texte, die Franko in Antworten und Weiterleitungen schreibt, folgen der gewählten Sprache.

### Hauptfenster: hell, nebeneinander, Ordner links

![Franko Hauptfenster hell](../design/screens/franko-hauptfenster-hell.png)

Gemeinsamer Posteingang mit Threads: Die aufgeklappte Konversation enthält die eigene Antwort aus Gesendet, die Vorschau zeigt den Verlauf mit S/MIME-Siegel. Kontostreifen ordnen jede Zeile einem Konto zu, Ebenen-Symbole im Baum markieren Rollen mit mehreren Quellordnern; oben die Aktionsleiste mit zwei eigenen Verschiebe-Knöpfen („Rechnungen“, „Später“).

### Hauptfenster: dunkel, untereinander, Ordner rechts

![Franko Hauptfenster dunkel](../design/screens/franko-hauptfenster-dunkel.png)

Die Rolle Gesendet des Kontos Privat mit zwei Quellordnern: Die Spalte *Ordner* zeigt, woher jede Mail stammt, das Default-Ziel ist hervorgehoben. Die Vorschau zeigt eine mit OpenPGP verschlüsselte und signierte Text-Mail mit farbigen Zitatebenen, unten die Rückgängig-Leiste nach einer Aktion.

### Verfassen

![Franko Verfassen-Fenster](../design/screens/franko-verfassen.png)

Markdown-Modus mit kleiner Formatleiste, Rechtschreibprüfung mit Vorschlagsmenü, Signieren und Verschlüsseln per OpenPGP. Für eine Empfängerin fehlt der Schlüssel: Franko markiert ihren Chip und bietet die Suche per WKD oder „Nur signieren“ an.

### Einstellungen: Sonderordner

![Franko Einstellungen Sonderordner](../design/screens/franko-sonderordner.png)

Pro Rolle die Quellordner mit Herkunft (Server-Attribut oder Namensvorschlag), Checkbox für „gehört dazu“ und Radio-Knopf für das Default-Ziel. Nicht angehakte Vorschläge bleiben sichtbar, aber ohne Wirkung. Unten das Opt-in, das Default auch am Server zu setzen.

### About-Dialog

![Franko About-Dialog](../design/screens/franko-about.png)

Kopf mit Version, Commit, Plattform und „Diagnose kopieren“; im Reiter *Lizenzen* die durchsuchbare Komponentenliste mit Lizenz-Filter und rechts der vollständige Lizenztext.

Alle Namen, Adressen und Inhalte in den Mockups sind erfunden.

### Gestaltungsregeln

| Element | Hell | Dunkel | Verwendung |
| --- | --- | --- | --- |
| Inhaltsfläche | `#FFFFFF` | `#1B1B1E` | Liste, Vorschau, Dialoge |
| Ordnerleiste | `#F6F6F3` | `#161618` | Navigation, Einstellungs-Navigation |
| Text primär / sekundär | `#1D1D20` / `#62626A` | `#ECECEF` / `#A3A3AB` |  |
| Linien | `#E5E4DF` | `#2D2D32` | 1 px, keine Schatten innerhalb des Fensters |
| Akzent Petrol | `#0B6B74` | `#177C85`, Text `#7CCFD4` | Primärknopf, Auswahl, Ungelesen-Punkt, Links |
| Auswahl-Hintergrund | `#D5EAEB` | `#163638` | Markierte Zeile, aktiver Ordner |

- **Kontofarben:** acht Vorgaben (z. B. Koralle `#E0644F`, Violett `#7C5CD6`, Bernstein `#D49A1F`), frei wählbar. Sie erscheinen nur als 3-px-Streifen, Punkt und Chip, nie als Fläche – so konkurrieren sie nicht mit dem Akzent. Petrol ist dem Akzent vorbehalten und keine Kontofarbe.
- **Schrift:** Inter, mitgeliefert. Basisgröße 14 px, bewusst größer als in IDEs; Betreff in der Vorschau 21 px halbfett; Metadaten 12–12,5 px; Ziffern tabellarisch nur in Zeit- und Datumsspalten.
- **Icons:** Lucide, 1,75 px Strichstärke, 16–18 px.
- **Maße:** 4-px-Raster; Listenzeile zweizeilig 62 px, einzeilig 36 px; Ordnerzeile 30 px; Eckenradien 6–10 px.

## Technische Architektur

Die Iced-Oberfläche liest ausschließlich aus einem lokalen Cache; eine Sync-Engine pro Konto gleicht Cache und Server im Hintergrund ab. So bleibt die UI auch bei langsamen Servern flüssig, und Aktionen wirken sofort.

![Architektur: Oberfläche, Speicher, Sync-Engine, Server](../design/diagramme/architektur.png)

Aktionen gehen von der Oberfläche an die Sync-Engine, die Server und Cache abgleicht; die Oberfläche selbst wartet nie auf das Netz.

### Sync-Engine

- **Verbindungen pro Konto:** eine dauerhafte für Push (IDLE auf dem Posteingang) und eine Arbeitsverbindung für Aktionen und Abrufe. Die Zahl der Verbindungen ist gedeckelt, weil viele Server sie pro Nutzer begrenzen.
- **Rollen mit mehreren Quellen:** IDLE überwacht nur einen Ordner pro Verbindung. Unterstützt der Server `NOTIFY` (RFC 5465), kommen Änderungen aller Ordner über eine Verbindung; sonst werden die übrigen Quellen im Intervall abgefragt.
- **Erweiterungen, wenn vorhanden:** CONDSTORE/QRESYNC (schneller Abgleich), UIDPLUS, MOVE, SPECIAL-USE, LIST-STATUS, ESEARCH, COMPRESS=DEFLATE, ENABLE, UTF8=ACCEPT, ID. Ohne `MOVE` verschiebt der Client per COPY, `\Deleted` und `UID EXPUNGE`.
- **Cache-Umfang:** Header und MIME-Struktur aller Mails; Inhalte der letzten 30 Tage vorab (einstellbar), ältere bei Bedarf; Anhänge nur auf Abruf.
- **Offline und Optimistik:** Jede Aktion ändert sofort den Cache und landet in einer Warteschlange, die beim Verbinden abgearbeitet wird. Ist eine Mail am Server schon weg, wird die Aktion verworfen.

### Datenhaltung

- Einstellungen als TOML, Cache als SQLite mit FTS5-Volltextindex, Mail-Inhalte und Anhänge als Dateien daneben – alles im plattformüblichen Daten-Verzeichnis.
- Geheimnisse ausschließlich im Schlüsselbund des Betriebssystems.
- Cache jederzeit löschbar; er wird vom Server neu aufgebaut.

### Bausteine (Kandidaten)

| Aufgabe | Crate / Komponente | Lizenz | Bemerkung |
| --- | --- | --- | --- |
| Oberfläche | `iced` 0.14 | MIT | Mehrfenster über `iced::daemon`; IME-Unterstützung seit 0.14 |
| Drag & Drop in der App | eigener Code aus `mouse_area`, `stack`, `pin` | – | ADR 0006; Datei-Drop von außen über winit (nicht unter Wayland) |
| HTML-Darstellung | Blitz hinter eigenem Trait in `franko-html` | MIT/Apache-2.0 + MPL-2.0 (14 Stylo-Crates, Einzelfreigabe) | Entschieden in ADR 0002 (Blitz, MPL-Freigabe für die Stylo-Familie) |
| HTML bereinigen / zu Text | `ammonia`, `html2text` | MIT/Apache-2.0, MIT | Vor jeder Darstellung bzw. für Zitate |
| IMAP | eigene Sitzungsschicht in `franko-imap`, Parser `imap-proto` | MIT oder Apache-2.0 | Eigene Rahmung überspringt unbekannte Antworten; NOTIFY, QRESYNC und SASL als eigener Code (ADR 0003) |
| Mail parsen | `mail-parser` | Apache-2.0 oder MIT | Inkl. UTF-7, ISO-2022-JP, RFC 6532 |
| Mail bauen | `lettre` | MIT | Nur das Bauen der Nachricht |
| SMTP-Submission | eigener Client in `franko-smtp` auf `franko-net` | – | TLS/STARTTLS, SASL inkl. SCRAM, Zertifikats-Pinning wie bei IMAP (ADR 0010) |
| TLS | `rustls` (ring) + `rustls-platform-verifier` | Apache-2.0/ISC/MIT | Prüfung gegen den OS-Trust-Store, gepinnte Zertifikate je Konto (ADR 0010) |
| HTTP (Autoconfig, Bilder, OAuth) | `reqwest` (rustls) | MIT/Apache-2.0 | Ohne Cookies für externe Inhalte |
| DNS (MX, SRV) | `hickory-resolver` | MIT/Apache-2.0 | Für Autodiscovery |
| OAuth2 | `oauth2` | MIT/Apache-2.0 | PKCE, Loopback-Redirect |
| Schlüsselbund | `keyring` | MIT/Apache-2.0 | Windows, macOS, Secret Service |
| Cache und Suche | `rusqlite` (gebündeltes SQLite, FTS5) | MIT, SQLite Public Domain |  |
| Formatiert schreiben | `pulldown-cmark` | MIT | Markdown → HTML-Teil |
| Async | `tokio` | MIT |  |
| Benachrichtigung, Tray | Windows/macOS: `notify-rust`, `tray-icon`; Linux: eigenes StatusNotifierItem und Benachrichtigungen über `zbus` (ADR 0018) | MIT/Apache-2.0 |  |
| Dateidialoge | `rfd` | MIT |  |
| Plattformpfade | `etcetera` | MIT/Apache-2.0 | Statt `directories`, das über `dirs-sys` MPL-2.0 mitbringt (ADR 0004) |

Die Lizenzangaben sind Stand der Recherche; maßgeblich ist der automatische Check im Build (siehe Lizenzen).

### Plattformen und Auslieferung

Windows, Linux und macOS aus einem Code-Stand, gebaut in GitHub Actions. Auslieferung wie bei Strax: winget, AUR, AppImage, deb und rpm mit eigenem Paket-Repository ([ADR 0025](../adr/0025-linux-pakete-und-repository.md)); für macOS vorerst ein unsigniertes `.dmg`. macOS warnt beim ersten Start; Signatur und Notarisierung folgen später mit einem Apple-Developer-Account. Werkzeuge, Dateinamen und Kennungen: [ADR 0019](../adr/0019-pakete-und-release.md); Ablauf eines Releases: [`docs/plan/RELEASE.md`](../plan/RELEASE.md); gemessene Zielwerte: [`docs/plan/LEISTUNG.md`](../plan/LEISTUNG.md).

### Zielwerte (Vorschlag)

| Messgröße | Zielwert |
| --- | --- |
| Start bis bedienbar (mit Cache) | < 500 ms |
| Ordnerwechsel aus dem Cache | < 100 ms |
| Mail aus dem Cache anzeigen | < 50 ms |
| Flüssig scrollbare Ordnergröße | 100.000 Mails |

## Lizenzen und About-Dialog

Das Projekt steht unter MIT. Erlaubt sind nur Abhängigkeiten mit permissiven Lizenzen; der Build bricht ab, sobald eine andere auftaucht, und erzeugt dabei die Lizenzliste für den About-Dialog.

### Lizenz-Policy

| Lizenz | Status | Begründung |
| --- | --- | --- |
| MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, 0BSD, Unicode-3.0, CDLA-Permissive-2.0 | Erlaubt | Permissiv, mit MIT-Distribution vereinbar |
| OFL-1.1 | Erlaubt, nur für Schriften | Schrift darf gebündelt werden, bleibt selbst OFL |
| CC0-1.0 | Einzelfreigabe | Gemeinfreiheits-Widmung ohne Pflichten; zugelassen nur für `hexf-parse` (über Iced → wgpu → naga), ADR 0004 |
| bzip2-1.0.6 | Einzelfreigabe | Permissiv, BSD-artig; zugelassen nur für `libbz2-rs-sys` (über rPGP), ADR 0009 |
| MPL-2.0 | Einzelfreigabe | Datei-Copyleft: Quellen geänderter MPL-Dateien müssen offen bleiben; freigegeben für die Stylo-Familie in Blitz (ADR 0002), nicht nötig für `spellbook`, weil Franko unter Linux die `libhunspell` des Systems nutzt (ADR 0008) |
| LGPL, GPL, AGPL, SSPL, proprietär | Verboten | Nicht MIT-kompatibel bzw. Pflichten beim Verlinken; betrifft z. B. Sequoia (OpenPGP). Rechtschreib-Wörterbücher liefert Franko deshalb nicht mit, sondern nutzt die des Systems. Einzige Ausnahme: die AppImage-Laufzeit (eigenes Programm im Kopf der AppImage, darin libfuse unter LGPL-2.1), freigegeben am 17.12.2026 ([ADR 0019](../adr/0019-pakete-und-release.md)) |

### Durchsetzung im Build

1. `cargo-deny` prüft in jeder CI-Pipeline Lizenzen, verbotene Crates und Sicherheitsmeldungen gegen die Policy.
2. `cargo-about` erzeugt beim Release-Build die vollständige Liste aller Crates mit Version, Lizenz und Lizenztext; sie wird in die Binary eingebettet.
3. Assets außerhalb von Cargo (Schrift, Icon-Set) stehen in einer kleinen, gepflegten Zusatzliste, weil `cargo-about` nur Crates sieht.

### About-Dialog

- **Kopf:** App-Name, Version, Commit, Build-Datum, Plattform und Grafik-Backend (z. B. Vulkan, DirectX 12, Metal).
- **Knopf „Diagnose kopieren“:** schreibt diese Angaben in die Zwischenablage, für Fehlermeldungen.
- **Lizenz:** Projektlizenz MIT mit Copyright-Zeile.
- **Drittanbieter:** durchsuchbare Liste aller Komponenten (Name, Version, Lizenz); Klick zeigt den vollständigen Lizenztext. Dazu oben eine Zusammenfassung mit der Anzahl Komponenten je Lizenz.
- **Links:** Website, Quellcode, Fehler melden.

Ein Mockup des Dialogs steht im Designvorschlag.

## Risiken, offene Fragen und Phasen

Das größte Risiko ist die HTML-Darstellung: Iced hat keine eigene HTML-Engine, und beide lizenzverträglichen Kandidaten haben Lücken. Deshalb beginnt das Projekt mit kurzen Spikes, bevor Funktionen gebaut werden.

### Risiken

| Risiko | Auswirkung | Gegenmaßnahme |
| --- | --- | --- |
| HTML-Engine: litehtml kann kein CSS-Grid und beachtet alte Tabellen-Attribute nur teilweise, braucht C++-Tooling; Blitz ist Beta und bringt 14 Crates unter MPL-2.0 mit (Spike, ADR 0002) | Newsletter und Firmen-Mails sehen falsch aus | Spike mit synthetischem Korpus erledigt; Test mit ca. 200 echten Mails beim Maintainer; Engine hinter eigenem Trait kapseln |
| Kryptografie ist sicherheitskritisch; rPGP und die RustCrypto-CMS-Crates sind jünger als GnuPG oder OpenSSL; `rsa` 0.9 hat ein offenes Seitenkanal-Advisory (RUSTSEC-2023-0071) | Falsch angezeigte Signaturen oder Klartext-Lecks | Interop mit GnuPG und OpenSSL im Spike grün (ADR 0009); Tests mit Mails aus Thunderbird und Outlook; Klartext nie cachen; `rsa` 0.9 bleibt für 1.0, die Meldung ist in `deny.toml` mit Begründung ausgenommen (ADR 0009) |
| Kein formatierter Rich-Text-Editor in Iced | WYSIWYG muss selbst gebaut werden; Pflege bei Iced-Upgrades | Eigenes Widget auf cosmic-text, Spike `spikes/wysiwyg` grün (ADR 0021); Iced-Interna in einem Modul gekapselt; eigener Meilenstein M16 |
| Rechtschreib-Markierung: Der Iced-Editor kann keine Wellenlinien zeichnen (ADR 0007) | Weniger gewohnte Darstellung | Farbige Hervorhebung in *Nur Text*; im eigenen Editor (*Formatiert*, M16) Wellenlinien |
| Drag-out aus der App ins Betriebssystem fehlt in Iced/winit | Anhänge nicht auf den Desktop ziehbar | *Speichern unter*, *Alle speichern* |
| Datei-Drop von außen fehlt im Wayland-Backend von winit 0.30 (ADR 0006) | Unter Wayland keine Dateien ins Verfassen-Fenster ziehbar | Knopf *Anhängen*; XWayland als Ausweg; bei winit-Upgrade prüfen |
| OAuth2 bei Google und Microsoft verlangt registrierte Client-IDs; Google prüft Apps mit vollem Mail-Zugriff zusätzlich | Login bei großen Providern kostet Registrierung und ggf. Audit | Generisches OAuth2 mit konfigurierbaren Endpunkten und Client-ID; App-Passwörter als Weg ohne OAuth; Entscheidung vor Phase 6 |
| Unsignierte macOS-Builds | Gatekeeper-Warnung, Nutzer muss das Öffnen bestätigen | Anleitung auf der Projektseite; Signatur später |
| Iced ist noch „experimental“, APIs ändern sich zwischen Versionen | Umbauaufwand bei Upgrades | Version pinnen, Upgrades bewusst einplanen, eigene Widgets klein halten |
| Iced 0.14 hat keine AccessKit-Anbindung; Screenreader sehen ein leeres Fenster (Notiz in `docs/plan/SPIKES.md`) | Barrierefreiheit unvollständig | Volle Tastaturbedienung von Anfang an; bei jedem Iced-Upgrade prüfen |
| Verbindungslimits der Server bei vielen Ordnern und Rollen | Abbrüche, Sperren | Verbindungen pro Konto deckeln, NOTIFY nutzen, sonst Polling |

### Entscheidungen

| Thema | Entscheidung |
| --- | --- |
| Name | Franko (Arbeitstitel war Kea) |
| Threads | In V1 |
| Formatiert schreiben | WYSIWYG mit Bildern, eigenes Widget (ADR 0021, M16); bis dahin Markdown-basiert |
| Rechtschreibprüfung | In V1, mit den Wörterbüchern des Systems |
| S/MIME und OpenPGP | In V1: prüfen, entschlüsseln, signieren, verschlüsseln |
| OpenPGP-Schlüssel verteilen und finden | In V1 (M17, ADR 0023): Autocrypt in jeder Mail, Übernahme nach Bestätigung, WKD/DANE/keys.openpgp.org, Veröffentlichen auf Klick |
| GSSAPI/Kerberos | Nicht in V1 |
| `mailto:`-Links | Franko meldet sich unter Linux und Windows dafür an, Standard wird es nur durch den Nutzer; macOS später (ADR 0024) |
| Designsprache | Eigenständig, nicht an Strax gekoppelt |
| macOS-Signatur | Vorerst keine |
| Projektfarbe | Petrol |

### Offene Fragen

- [x] HTML-Engine: Blitz (ADR 0002, entschieden 2026-12-16); Test mit echten Mails bleibt empfohlen.
- [x] MPL-2.0 als Einzelfreigabe: für Blitz/Stylo (14 Crates) freigegeben (ADR 0002). Für `spellbook` (ADR 0008) nicht nötig: Franko nutzt unter Linux die `libhunspell` des Systems (M11).
- [x] Lizenz `bzip2-1.0.6` für `libbz2-rs-sys`: als Einzelausnahme freigegeben, Franko liest bzip2-komprimierte OpenPGP-Nachrichten (ADR 0009, 23.12.2026).
- [x] Markenrecherche für „Franko“: von Tim erledigt, nichts gefunden, der Name steht (23.12.2026).
- [x] Eigene Domain: <https://franko-mail.org/>, ausgeliefert über GitHub Pages.
- [x] Lokale Filterregeln oder Sieve-Verwaltung: nach V1 (23.12.2026).
- [x] OpenPGP-Smartcards bzw. GnuPG-Anbindung: nach V1 (23.12.2026).

### Phasen

1. **Spikes:** HTML-Engine mit echten Mails, virtualisierte Liste mit 100.000 Einträgen, Drag & Drop, Mehrfenster, IMAP-Bibliothek mit IDLE und QRESYNC, Rechtschreib-APIs der drei Plattformen, rPGP und `cms` mit echten signierten und verschlüsselten Mails.
2. **Lesen:** Konto mit Passwort und TLS, Sync-Engine, Cache, Ordnerbaum, Liste mit Threads, Vorschau für Text und HTML, Bilder-Freigabe, Layout-Varianten.
3. **Ordnen:** Rollen mit Mehrfachzuordnung und Default, gemeinsamer Posteingang, Spam-Knopf, Verschiebe-Knöpfe, Drag & Drop, Mehrfachauswahl, Rückgängig, Suche.
4. **Schreiben:** SMTP, Verfassen-Fenster, Markdown-Modus, Rechtschreibprüfung, Identitäten, Signaturen, Entwürfe, Postausgang.
5. **Signieren und Verschlüsseln:** S/MIME und OpenPGP lesen und schreiben, Schlüsselverwaltung, Autocrypt, WKD; danach OpenPGP vollständig (M17: Schlüssel verteilen, suchen, veröffentlichen, pflegen).
6. **Vervollständigen:** OAuth2, Client-Zertifikate, Autodiscovery, Benachrichtigungen und Tray, Einstellungen, About-Dialog, Pakete für winget, AUR, AppImage und ein unsigniertes macOS-`.dmg`.

## Quellen

- [iced 0.14.0 (docs.rs)](https://docs.rs/crate/iced/latest)
- [iced\_webview\_v2 – Engine-Vergleich litehtml, Blitz, Servo, CEF](https://docs.rs/crate/iced_webview_v2/0.1.8/source/README.md)
- [Blitz HTML/CSS-Engine (GitHub)](https://github.com/DioxusLabs/blitz)
- [iced\_drop (docs.rs)](https://docs.rs/iced_drop)
- [imap-next (docs.rs)](https://docs.rs/crate/imap-next/latest)
- [mail-parser 0.11.3, Cargo.toml mit Lizenz](https://docs.rs/crate/mail-parser/0.11.3/source/Cargo.toml)
- [RFC 6154 – IMAP LIST Extension for Special-Use Mailboxes](https://datatracker.ietf.org/doc/html/rfc6154)
- [draft-ietf-mailmaint-autoconfig](https://www.ietf.org/archive/id/draft-ietf-mailmaint-autoconfig-04.html)
- [Thunderbird Autoconfiguration – Config-Dateiformat](https://wiki.mozilla.org/Thunderbird:Autoconfiguration:ConfigFileFormat)
- [cargo-about](https://embarkstudios.github.io/cargo-about/print.html)
