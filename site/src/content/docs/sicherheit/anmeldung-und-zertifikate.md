---
title: Anmeldung und Zertifikate
description: Verbindungsverschlüsselung, Anmeldeverfahren, Passwörter im Schlüsselbund und Zertifikatswarnungen.
sidebar:
  order: 1
---

## Verbindungsverschlüsselung

Franko verbindet sich mit deinem Mailserver standardmäßig verschlüsselt. Es gibt drei Einstellungen pro Server:

| Einstellung | Übliche Ports | Verhalten |
| --- | --- | --- |
| **TLS** (empfohlen) | IMAP 993, SMTP 465 | Die Verbindung ist von der ersten Sekunde an verschlüsselt |
| **STARTTLS** | IMAP 143, SMTP 587 | Die Verbindung beginnt unverschlüsselt und wird sofort umgeschaltet. Bietet der Server das nicht an, **bricht Franko ab**, statt unverschlüsselt weiterzumachen |
| **Keine Verschlüsselung** | IMAP 143, SMTP 587 | Nur nach ausdrücklicher Warnung, z. B. für eine lokale Bridge. Im Assistenten bestätigst du sie mit **Ich habe die Warnung verstanden** |

## Anmeldeverfahren

Mit der Einstellung **Automatisch** (Feld **Anmeldung** im Assistenten) wählt Franko das sicherste Verfahren, das dein Server anbietet, in dieser Reihenfolge: SCRAM-SHA-256-PLUS, SCRAM-SHA-256, SCRAM-SHA-1-PLUS, SCRAM-SHA-1, PLAIN, LOGIN. Lehnt der Server die Bindung an die TLS-Verbindung ab, die „-PLUS“ ausmacht, meldet sich Franko einmal mit demselben SCRAM-Verfahren ohne „-PLUS“ an. Über **Server ändern …** auf der Kontoseite (**Einstellungen**, unter **KONTEN** beim Konto auf **Konto**) kannst du im Feld **Anmeldung** ein Verfahren fest einstellen, falls ein Server Probleme macht.

| Verfahren | Kurz erklärt |
| --- | --- |
| **SCRAM** (SHA-256, SHA-1, jeweils auch „-PLUS“) | Das Passwort wird nie übertragen, nur ein Nachweis, dass du es kennst. Bevorzugt |
| **Passwort** (PLAIN, LOGIN) | Das Passwort wird über die verschlüsselte Verbindung übertragen. Der übliche Fall |
| **CRAM-MD5** | Altes Verfahren für ältere Server; nur, wenn du es ausdrücklich auswählst |
| **OAuth2** (OAUTHBEARER, XOAUTH2) | Anmeldung im Browser, Franko erhält nur einen Zugangsschlüssel |
| **Client-Zertifikat** (EXTERNAL) | Anmeldung allein mit einem Zertifikat, z. B. in Firmen |

Kerberos (GSSAPI) unterstützt Franko in Version 1 nicht.

### OAuth2 mit eigener Registrierung

Für OAuth2 braucht jedes Mailprogramm eine Registrierung beim Anbieter. Franko bringt noch keine eingebaute mit. Wählst du unter **Anmeldung** den Eintrag **OAuth2 (Anmeldung im Browser)**, trägst du im Abschnitt **Anmeldung im Browser (OAuth2)** die Adressen des Anbieters und eine eigene Client-ID ein und meldest dich mit **Im Browser anmelden** an; die Schritte stehen unter [Konto einrichten](../../erste-schritte/konto-einrichten/#anmeldung-im-browser-oauth2). Franko nutzt dabei den Authorization-Code-Ablauf mit PKCE: Der Browser schickt die Antwort an eine Adresse auf deinem eigenen Rechner (`http://127.0.0.1:…`). Anmeldeseite und Token-Adresse müssen mit `https://` beginnen. Einfacher ist oft ein [App-Passwort](../../erste-schritte/konto-einrichten/#app-passwörter).

## Wo Passwörter liegen

Passwörter und Zugangsschlüssel speichert Franko ausschließlich im Schlüsselbund deines Systems:

- **Windows:** Anmeldeinformationsverwaltung
- **macOS:** Schlüsselbund
- **Linux:** Secret Service (GNOME Keyring, KWallet)

Die Einträge heißen `franko: <Kontoname> (IMAP)` bzw. `franko: <Kontoname> (SMTP)`, für Client-Zertifikate `franko: <Kontoname> (IMAP, Zertifikat)` und für OAuth2 `franko: <Kontoname> (OAuth2)`, `(OAuth2, Zugang)` und gegebenenfalls `(OAuth2, Client-Secret)`.

Franko schreibt Passwörter nie in eine Datei und nie ins Protokoll. Gibt es keinen Schlüsselbund, öffnet Franko beim Start das Fenster **Kein Schlüsselbund verfügbar**. Dort gibst du die Passwörter deiner Konten ein und klickst auf **Übernehmen**. Franko behält sie dann nur im Arbeitsspeicher, bis du es beendest. Unten in der Ordnerleiste steht in dieser Zeit „Kein Schlüsselbund – Passwörter gelten nur bis zum Beenden.“

## Zertifikatswarnungen

Beim Verbinden prüft Franko das Zertifikat des Servers gegen die vertrauenswürdigen Zertifizierungsstellen deines Systems – Firmenzertifikate, die deine IT installiert hat, funktionieren also ohne Zusatzschritt.

Schlägt die Prüfung fehl, zeigt Franko den Dialog **Zertifikat nicht vertrauenswürdig**. Er nennt:

- den Server,
- das Problem, etwa „abgelaufen“, „ausgestellt für einen anderen Servernamen“, „selbstsigniert“ oder „unbekannter Aussteller“,
- für wen und von wem das Zertifikat ausgestellt ist,
- die Gültigkeit,
- den **SHA-256-Fingerabdruck**.

- **Abbrechen** ist die sichere Wahl, wenn du nicht weißt, warum das passiert.
- **Diesem Zertifikat vertrauen** merkt sich genau dieses Zertifikat für genau dieses Konto, für jeden seiner Server, der es vorlegt. Danach testet Franko die Verbindung erneut. Tu das nur, wenn du den Fingerabdruck mit einer vertrauenswürdigen Quelle verglichen hast, etwa mit den Angaben deines Administrators.

Ändert sich ein so gemerktes Zertifikat später, fragt Franko erneut. Gemerkte Zertifikate entfernst du über **Server ändern …** auf der Kontoseite: Unter jedem Server stehen sie bei **Vertrauenswürdige Zertifikate**, jeweils mit **Entfernen**.

## Client-Zertifikate

Verlangt dein Server ein Zertifikat zur Anmeldung, kreuzt du im Assistenten beim jeweiligen Server **Client-Zertifikat verwenden** an:

- **Zertifikat (PKCS#12 oder PEM):** Pfad zur Datei (`.p12`, `.pfx`, `.pem`, `.crt`), per **Datei wählen …** oder eingetippt.
- **Schlüsseldatei (nur PEM, falls getrennt):** nur, wenn der private Schlüssel in einer eigenen Datei liegt.
- **Passphrase:** das Passwort der Datei; leer, wenn sie nicht geschützt ist.

Ist die Datei geschützt, merkt sich Franko ihren Pfad und legt die Passphrase im Schlüsselbund ab. Liegt der Schlüssel **ungeschützt** vor, speichert Franko ihn nicht so: Es legt im Datenverzeichnis unter `client-certs` eine mit zufälliger Passphrase geschützte Kopie an (nur für dich lesbar) und legt diese Passphrase in den Schlüsselbund. Die Originaldatei kannst du danach löschen.

Bei der Anmeldung **Automatisch** oder einem Passwortverfahren legt Franko das Zertifikat beim Verbindungsaufbau vor und meldet sich zusätzlich mit Passwort an. Wählst du unter **Anmeldung** den Eintrag **Client-Zertifikat (EXTERNAL)**, genügt das Zertifikat allein; ein Passwort brauchst du dann nicht.
