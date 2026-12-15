# M10 – Versand & Verfassen

**Ziel:** Mails schreiben, beantworten und weiterleiten – mit Markdown, Anhängen, Entwürfen und zuverlässigem Postausgang.

**Voraussetzungen:** M03, M01 (Editor, Mehrfenster) · **Konzept:** Verfassen, Identitäten und Signaturen

## Umfang

- Verfassen-Fenster nach `docs/design/screens/franko-verfassen.png`: Von (Identität), An/Cc/Bcc mit Adress-Chips und Vervollständigung aus bekannten Adressen (lokal aus dem Cache), Betreff, Editor, Anhangsleiste.
- Zwei Modi: *Formatiert* (kleine Leiste für fett, kursiv, Listen, Links, Zitat; intern Markdown, Markdown-Syntax direkt tippbar; Versand als `multipart/alternative` mit Text- und HTML-Teil via `pulldown-cmark`) und *Nur Text* (`format=flowed`). Standardmodus pro Identität.
- Antworten, Allen antworten, Weiterleiten (inline und als Anhang); Zitat mit Kopfzeile; Antwort-Identität nach Empfängeradresse.
- Anhänge per Knopf, Drag & Drop von Dateien (nicht unter Wayland, ADR 0006) und Einfügen; Warnung bei Überschreitung des SMTP-`SIZE`-Limits.
- Prüfungen vor dem Senden: leerer Betreff; Wörter wie „Anhang“/„attached“ ohne Anhang.
- Entwürfe: automatische Sicherung lokal und in die Rolle Entwürfe (Default-Ziel); Entwurf wieder öffnen.
- Versand über `franko-smtp` (eigener Client aus M02, ADR 0010; `lettre` baut nur die Nachricht); Postausgang mit Wiederholung; Kopie in Gesendet-Default (abschaltbar für Server, die selbst ablegen).
- Optional *Senden verzögern* um wenige Sekunden mit Rückgängig-Knopf (Standard: aus).
- Flags `\Answered` / `$Forwarded` setzen.

## Abnahmekriterien

- [ ] Gesendete Mail kommt in Mailpit an; Header (Message-ID, Date, In-Reply-To, References) und MIME-Struktur sind korrekt (Integration prüft per Mailpit-API).
- [ ] Markdown wird als Text- und HTML-Teil verschickt; HTML enthält kein externes Material (Unit).
- [ ] Antwort auf eine Mail setzt `In-Reply-To`/`References` und `\Answered` am Original (Integration).
- [ ] Netz weg beim Senden: Mail bleibt im Postausgang und geht nach Wiederverbindung genau einmal raus (Integration).
- [ ] Bei aktivem *Senden verzögern* verhindert Rückgängig innerhalb der Frist den Versand.
- [ ] Entwurf übersteht Absturz der App (Test: Prozess beenden, neu starten, Entwurf vorhanden).
- [ ] Anhänge mit Umlauten im Dateinamen kommen korrekt an (RFC 2231, Integration).
- [ ] Kopie liegt im Gesendet-Default-Ordner.

## Tests

Unit (MIME-Aufbau, Zitat, Markdown), Integration (Mailpit + Dovecot), UI-Headless (Adress-Chips, Tastatur).

## Anwenderhilfe

`schreiben/verfassen.md`, `schreiben/markdown.md`, `schreiben/entwuerfe-und-postausgang.md`.

## Offene Punkte
