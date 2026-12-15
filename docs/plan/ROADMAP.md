# Roadmap Franko V1

V1 entsteht in 16 Meilensteinen. Jeder endet mit etwas, das man starten, ausprobieren und automatisiert testen kann. Reihenfolge: erst Fundament und Risiken klären, dann Lesen, Ordnen, Schreiben, Sicherheit, Komfort, Release.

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
  M12 --> M15[M15 Release 1.0]
  M13 --> M15
  M14 --> M15
  M09 --> M15
  M06 --> M15
```

| Nr. | Meilenstein | Ergebnis, das man ausprobieren kann | Status |
| --- | --- | --- | --- |
| [M00](meilensteine/M00-fundament.md) | Fundament | Leeres Franko-Fenster mit Drei-Bereiche-Layout und Theme startet auf allen drei Plattformen; CI und Lizenzcheck grün; Pages online | in Arbeit (lokal fertig; CI auf drei Plattformen und Pages warten auf das GitHub-Repo) |
| [M01](meilensteine/M01-spikes.md) | Spikes | Entscheidungen zu HTML-Engine, IMAP-Bibliothek, Liste, Drag & Drop, Mehrfenster, Rechtschreib-APIs, Krypto als ADRs | fertig (HTML-Engine und MPL-Fragen warten auf Entscheidung des Maintainers) |
| [M02](meilensteine/M02-konten-verbindung.md) | Konten & Verbindung | Konto anlegen, Verbindung testen (TLS, STARTTLS, SASL), Passwort im Schlüsselbund, Zertifikatsdialog | in Arbeit (lokal fertig; Dovecot/Mailpit-Tests warten auf Docker bzw. CI) |
| [M03](meilensteine/M03-sync-cache.md) | Sync & Cache | Ordner und Mails landen im Cache, Push per IDLE, Offline-Start aus dem Cache | in Arbeit (lokal fertig; Dovecot-Test wartet auf Docker bzw. CI) |
| [M04](meilensteine/M04-lesen.md) | Lesen | Ordnerbaum, Liste, Vorschau für Text-Mails, Anhänge, Quelltext, Mail im eigenen Fenster | offen |
| [M05](meilensteine/M05-html.md) | HTML & externe Inhalte | HTML-Mails sicher dargestellt, Bilder nur nach Freigabe | offen |
| [M06](meilensteine/M06-threads.md) | Threads | Konversationen in der Liste und in der Vorschau | offen |
| [M07](meilensteine/M07-sonderordner.md) | Sonderordner-Rollen | Rollen mit mehreren Quellordnern und Default, gemeinsamer Posteingang, Einstellungsseite | offen |
| [M08](meilensteine/M08-aktionen.md) | Aktionen | Verschieben, Löschen, Spam, eigene Knöpfe, Drag & Drop, Mehrfachauswahl, Tastenkürzel, Rückgängig | offen |
| [M09](meilensteine/M09-suche.md) | Suche | Volltextsuche lokal und am Server, Filter-Chips | offen |
| [M10](meilensteine/M10-versand-verfassen.md) | Versand & Verfassen | Schreiben, Antworten, Weiterleiten, Markdown, Entwürfe, Postausgang | offen |
| [M11](meilensteine/M11-signaturen-rechtschreibung.md) | Signaturen & Rechtschreibung | Identitäten mit Signaturen, Rechtschreibprüfung auf allen Plattformen | offen |
| [M12](meilensteine/M12-smime-openpgp.md) | S/MIME & OpenPGP | Signaturen prüfen, entschlüsseln, signieren, verschlüsseln, Schlüssel verwalten | offen |
| [M13](meilensteine/M13-einrichten-komfort.md) | Einrichten-Komfort | Autodiscovery, OAuth2, Client-Zertifikate | offen |
| [M14](meilensteine/M14-desktop-einstellungen.md) | Desktop & Einstellungen | Layout-Varianten, Benachrichtigungen, Tray, vollständige Einstellungen, About mit Lizenzen, Hilfe-Menü | offen |
| [M15](meilensteine/M15-release.md) | Release 1.0 | Pakete für winget, AUR, AppImage, macOS; Zielwerte erreicht; Hilfe vollständig | offen |

Status-Werte: offen · in Arbeit · fertig. Die Status-Spalte pflegt Claude Code beim Start und bei der Abnahme eines Meilensteins.

## Definition of Done (für jeden Meilenstein)

1. Alle Abnahmekriterien der Meilenstein-Datei abgehakt und durch Tests belegt (oder als manuelle Prüfung dokumentiert, wo Automatisierung nicht sinnvoll ist).
2. CI grün auf Windows, Linux und macOS; `cargo deny check` grün.
3. Anwenderhilfe beschreibt den neuen Stand (Menü- und Knopfnamen exakt wie in der App).
4. Konzept und ADRs spiegeln getroffene Entscheidungen.
5. Keine bekannten Datenverlust-Fehler; neue Bugs als Issue erfasst.
