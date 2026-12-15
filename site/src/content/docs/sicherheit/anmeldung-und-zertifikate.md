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
| **Keine Verschlüsselung** | IMAP 143, SMTP 587 | Nur nach ausdrücklicher Warnung, z. B. für eine lokale Bridge |

## Anmeldeverfahren

Mit der Einstellung **Automatisch** wählt Franko das sicherste Verfahren, das dein Server anbietet. Unter **Einstellungen → Konten →** Konto **→ Server → Anmeldung** kannst du ein Verfahren fest einstellen, falls ein Server Probleme macht.

| Verfahren | Kurz erklärt |
| --- | --- |
| **SCRAM** (SHA-256, SHA-1, jeweils auch „-PLUS“) | Das Passwort wird nie übertragen, nur ein Nachweis, dass du es kennst. Bevorzugt |
| **Passwort** (PLAIN, LOGIN) | Das Passwort wird über die verschlüsselte Verbindung übertragen. Der übliche Fall |
| **CRAM-MD5** | Altes Verfahren für ältere Server; nur, wenn du es ausdrücklich auswählst |
| **OAuth2** (OAUTHBEARER, XOAUTH2) | Anmeldung im Browser, Franko erhält nur einen Zugangsschlüssel |
| **Client-Zertifikat** (EXTERNAL) | Anmeldung allein mit einem Zertifikat, z. B. in Firmen |

Kerberos (GSSAPI) unterstützt Franko in Version 1 nicht.

### OAuth2 bei Anbietern ohne Vorkonfiguration

Für OAuth2 braucht jedes Mailprogramm eine Registrierung beim Anbieter. Wo Franko keine eingebaute Konfiguration hat, kannst du unter **Server → Anmeldung → OAuth2 → Erweitert** die Adressen des Anbieters und eine eigene Client-ID eintragen. Einfacher ist oft ein [App-Passwort](../../erste-schritte/konto-einrichten/#app-passwörter).

## Wo Passwörter liegen

Passwörter und Zugangsschlüssel speichert Franko ausschließlich im Schlüsselbund deines Systems:

- **Windows:** Anmeldeinformationsverwaltung
- **macOS:** Schlüsselbund
- **Linux:** Secret Service (GNOME Keyring, KWallet)

Franko schreibt Passwörter nie in eine Datei und nie ins Protokoll. Gibt es keinen Schlüsselbund, fragt Franko beim Start nach dem Passwort und behält es nur im Arbeitsspeicher.

## Zertifikatswarnungen

Beim Verbinden prüft Franko das Zertifikat des Servers gegen die vertrauenswürdigen Zertifizierungsstellen deines Systems – Firmenzertifikate, die deine IT installiert hat, funktionieren also ohne Zusatzschritt.

Schlägt die Prüfung fehl, zeigt Franko einen Dialog mit dem Grund (z. B. abgelaufen, falscher Name, unbekannter Aussteller), dem Aussteller, der Gültigkeit und dem **SHA-256-Fingerabdruck**.

- **Abbrechen** ist die sichere Wahl, wenn du nicht weißt, warum das passiert.
- **Diesem Zertifikat vertrauen** merkt sich genau dieses Zertifikat für genau dieses Konto. Tu das nur, wenn du den Fingerabdruck mit einer vertrauenswürdigen Quelle verglichen hast, etwa mit den Angaben deines Administrators.

Ändert sich ein so gemerktes Zertifikat später, fragt Franko erneut. Gemerkte Zertifikate entfernst du unter **Einstellungen → Konten →** Konto **→ Server → Vertrauenswürdige Zertifikate**.

## Client-Zertifikate

Verlangt dein Server ein Zertifikat zur Anmeldung, hinterlegst du es unter **Server → Anmeldung → Client-Zertifikat** als PKCS#12-Datei (`.p12`, `.pfx`) oder PEM-Datei. Das Passwort der Datei landet im Schlüsselbund.
