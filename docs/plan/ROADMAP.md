# Roadmap Franko V1

V1 entsteht in 18 Meilensteinen (M16 kam nach 0.9 dazu, Backlog F4; M17 nach 0.10, ADR 0023). Jeder endet mit etwas, das man starten, ausprobieren und automatisiert testen kann. Reihenfolge: erst Fundament und Risiken klären, dann Lesen, Ordnen, Schreiben, Sicherheit, Komfort, Release.

```mermaid
flowchart LR
  M00[M00 Fundament] --> M01[M01 Spikes]
  M01 --> M02[M02 Konten & Verbindung]
  M02 --> M03[M03 Sync & Cache]
  M03 --> M04[M04 Lesen]
  M04 --> M05[M05 HTML & externe Inhalte]
  M04 --> M06[M06 Threads]
  M03 --> M07[M07 Sonderordner-Rollen]
  M07 --> M08[M08 Aktionen]
  M04 --> M08
  M08 --> M09[M09 Suche]
  M03 --> M10[M10 Versand & Verfassen]
  M10 --> M11[M11 Signaturen & Rechtschreibung]
  M10 --> M12[M12 S/MIME & OpenPGP]
  M05 --> M12
  M02 --> M13[M13 Einrichten-Komfort]
  M08 --> M14[M14 Desktop & Einstellungen]
  M11 --> M14
  M10 --> M16[M16 WYSIWYG-Editor]
  M11 --> M16
  M16 --> M15
  M12 --> M17[M17 OpenPGP vollständig]
  M17 --> M15
  M12 --> M15[M15 Release 1.0]
  M13 --> M15
  M14 --> M15
  M09 --> M15
  M06 --> M15
```

| Nr. | Meilenstein | Ergebnis, das man ausprobieren kann | Status |
| --- | --- | --- | --- |
| [M00](meilensteine/M00-fundament.md) | Fundament | Leeres Franko-Fenster mit Drei-Bereiche-Layout und Theme startet auf allen drei Plattformen; CI und Lizenzcheck grün; Pages online | fertig |
| [M01](meilensteine/M01-spikes.md) | Spikes | Entscheidungen zu HTML-Engine, IMAP-Bibliothek, Liste, Drag & Drop, Mehrfenster, Rechtschreib-APIs, Krypto als ADRs | fertig (HTML-Engine und MPL-Fragen warten auf Entscheidung des Maintainers) |
| [M02](meilensteine/M02-konten-verbindung.md) | Konten & Verbindung | Konto anlegen, Verbindung testen (TLS, STARTTLS, SASL), Passwort im Schlüsselbund, Zertifikatsdialog | fertig (manuelle Prüfung mit echten Konten steht aus) |
| [M03](meilensteine/M03-sync-cache.md) | Sync & Cache | Ordner und Mails landen im Cache, Push per IDLE, Offline-Start aus dem Cache | fertig (manuelle Prüfung mit echtem Konto steht aus) |
| [M04](meilensteine/M04-lesen.md) | Lesen | Ordnerbaum, Liste, Vorschau für Text-Mails, Anhänge, Quelltext, Mail im eigenen Fenster | fertig |
| [M05](meilensteine/M05-html.md) | HTML & externe Inhalte | HTML-Mails sicher dargestellt, Bilder nur nach Freigabe | fertig |
| [M06](meilensteine/M06-threads.md) | Threads | Konversationen in der Liste und in der Vorschau | fertig |
| [M07](meilensteine/M07-sonderordner.md) | Sonderordner-Rollen | Rollen mit mehreren Quellordnern und Default, gemeinsamer Posteingang, Einstellungsseite | fertig |
| [M08](meilensteine/M08-aktionen.md) | Aktionen | Verschieben, Löschen, Spam, eigene Knöpfe, Drag & Drop, Mehrfachauswahl, Tastenkürzel, Rückgängig | fertig |
| [M09](meilensteine/M09-suche.md) | Suche | Volltextsuche lokal und am Server, Filter-Chips | fertig |
| [M10](meilensteine/M10-versand-verfassen.md) | Versand & Verfassen | Schreiben, Antworten, Weiterleiten, Markdown, Entwürfe, Postausgang | fertig |
| [M11](meilensteine/M11-signaturen-rechtschreibung.md) | Signaturen & Rechtschreibung | Identitäten mit Signaturen, Rechtschreibprüfung auf allen Plattformen | fertig |
| [M12](meilensteine/M12-smime-openpgp.md) | S/MIME & OpenPGP | Signaturen prüfen, entschlüsseln, signieren, verschlüsseln, Schlüssel verwalten | fertig (offen: Fixtures aus Thunderbird/Outlook, `rsa` 0.10) |
| [M13](meilensteine/M13-einrichten-komfort.md) | Einrichten-Komfort | Autodiscovery, OAuth2, Client-Zertifikate | fertig (offen: Dovecot-Zertifikatstest, Prüfung mit echten Anbietern, Client-IDs) |
| [M14](meilensteine/M14-desktop-einstellungen.md) | Desktop & Einstellungen | Layout-Varianten, Benachrichtigungen, Tray, vollständige Einstellungen, About mit Lizenzen, Hilfe-Menü | fertig (offen: Tastatur in Menüs, Prüfung Windows/macOS) |
| [M16](meilensteine/M16-wysiwyg-editor.md) | WYSIWYG-Editor | Im Modus *Formatiert* direkt formatiert schreiben, Bilder einfügen und am Bild vergrößern; Versand als HTML mit eingebetteten Bildern | fertig (offen: manuelle IME-Prüfung auf Windows, macOS, Linux) |
| [M17](meilensteine/M17-openpgp-vollstaendig.md) | OpenPGP vollständig | Eigener Schlüssel geht per Autocrypt mit jeder Mail hinaus, fremde Schlüssel nach Bestätigung übernehmen und am Kontakt sehen, Suche in WKD, DNS und keys.openpgp.org, Schlüssel veröffentlichen, verlängern und widerrufen | fertig (0.11.0; Web Key Service gegen lokalen `gpg-wks-server` statt Docker, siehe Offene Punkte) |
| [M15](meilensteine/M15-release.md) | Release 1.0 | Pakete für winget, AUR, AppImage, macOS; Zielwerte erreicht; Hilfe vollständig | in Arbeit: 0.9.0 (17.12.2026) bis 0.11.0 (23.12.2026) veröffentlicht, AUR `franko-bin`, winget-PR [microsoft/winget-pkgs#513474](https://github.com/microsoft/winget-pkgs/pull/513474) für 0.10.2 offen (`Validation-Executable-Error`); offen bis 1.0: Installation auf frischen Systemen, restliche Leistungsmessungen, Durchsicht der Hilfe, Markenrecherche, Entscheidung zum mailto-Handler, Tag `v1.0.0` |

Status-Werte: offen · in Arbeit · fertig. Die Status-Spalte pflegt Claude Code beim Start und bei der Abnahme eines Meilensteins.

## Definition of Done (für jeden Meilenstein)

1. Alle Abnahmekriterien der Meilenstein-Datei abgehakt und durch Tests belegt (oder als manuelle Prüfung dokumentiert, wo Automatisierung nicht sinnvoll ist).
2. CI grün auf Windows, Linux und macOS; `cargo deny check` grün.
3. Anwenderhilfe beschreibt den neuen Stand (Menü- und Knopfnamen exakt wie in der App).
4. Konzept und ADRs spiegeln getroffene Entscheidungen.
5. Keine bekannten Datenverlust-Fehler; neue Bugs als Issue erfasst.
