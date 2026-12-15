# 0001 – Entscheidungen aus der Konzeptphase

- **Status:** angenommen
- **Datum:** 2026-12-15

## Entscheidungen

| Thema | Entscheidung |
| --- | --- |
| Name | Franko („portofrei für den Empfänger“); Arbeitstitel war Kea |
| Sprache, UI | Rust, Iced 0.14 |
| Plattformen | Windows, Linux, macOS |
| Lizenz | MIT; nur permissive Abhängigkeiten, MPL-2.0 nur nach Freigabe |
| Protokolle V1 | IMAP (Empfang), SMTP-Submission (Versand); kein POP3/JMAP/EWS/Graph/Gmail-API |
| Sonderordner | Rollen mit beliebig vielen Quellordnern je Konto und genau einem Default-Ziel |
| Threads | In V1 |
| Formatiert schreiben | Markdown-basiert, versendet als multipart/alternative |
| Rechtschreibprüfung | In V1, mit Wörterbüchern bzw. APIs des Systems; keine gebündelten Wörterbücher |
| S/MIME und OpenPGP | In V1: prüfen, entschlüsseln, signieren, verschlüsseln (rPGP, RustCrypto `cms`) |
| GSSAPI/Kerberos | Nicht in V1 |
| Designsprache | Eigenständig, nicht an Strax gekoppelt |
| Projektfarbe | Petrol |
| macOS-Signatur | Vorerst keine |
| Auslieferung | winget, AUR, AppImage, unsigniertes macOS-`.dmg` |
| Projektseite | GitHub Pages (Astro Starlight in `site/`) |

## Folgen

Siehe `docs/konzept/KONZEPT.md` und den Meilensteinplan.
