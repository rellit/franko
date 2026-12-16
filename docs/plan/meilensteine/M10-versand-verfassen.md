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

- [x] Gesendete Mail kommt in Mailpit an; Header (Message-ID, Date, In-Reply-To, References) und MIME-Struktur sind korrekt (Integration prüft per Mailpit-API). – Mailpit `franko-smtp/tests/mailpit_send.rs::mailpit_receives_reply_with_markdown_and_umlaut_attachment` (Absender und Empfänger mit Namen, Cc, Bcc nur im Umschlag, Kopfzeilen, `multipart/mixed` mit `multipart/alternative`) und `mailpit_receives_plain_flowed_text`; Aufbau `franko-mime/src/compose/tests.rs::plain_mail_is_flowed_text_with_all_headers`, `reply_headers_and_trimmed_references`, `forwarded_mail_is_an_embedded_message`; SMTP-Ablauf `franko-smtp/src/tests.rs::submit_delivers_with_size_and_dot_stuffing`, `dot_stuffing_and_line_endings`, `rejected_recipient_sends_nothing`, `too_large_and_utf8_are_refused_before_sending`; in der App `franko-app/tests/compose.rs::reply_goes_out_once_with_headers_sent_copy_and_answered_flag`.
- [x] Markdown wird als Text- und HTML-Teil verschickt; HTML enthält kein externes Material (Unit). – `franko-mime/src/compose/tests.rs::markdown_goes_out_as_text_and_html_without_external_material` (Bilder werden Links, nur http/https/mailto, rohes HTML wird Text, nur harmlose Tags und Attribute), `markdown_html_extras`; Hervorheben beim Schreiben `franko-app/src/ui/markdown.rs::tests::*`; Formatleiste `franko-app/src/compose/tests.rs::markdown_formatting_from_the_bar`.
- [x] Antwort auf eine Mail setzt `In-Reply-To`/`References` und `\Answered` am Original (Integration). – Dovecot `franko-imap/tests/dovecot_outbox.rs::dovecot_after_sending_copy_answered_and_draft_removed`; Mock-IMAP + Mock-SMTP `franko-app/tests/compose.rs::reply_goes_out_once_with_headers_sent_copy_and_answered_flag` (Antworten aus der Vorschau, Zitat mit Kopfzeile, Kopfzeilen der gesendeten Mail, `\Answered` am Server); Mailpit siehe oben; Unit `franko-app/src/compose/tests.rs::reply_quotes_and_points_to_the_original`, `franko-mime/src/compose/tests.rs::reply_recipients_skip_own_addresses`, `identity_follows_the_address_the_mail_went_to`.
- [x] Netz weg beim Senden: Mail bleibt im Postausgang und geht nach Wiederverbindung genau einmal raus (Integration). – `franko-app/tests/compose.rs::without_network_the_mail_waits_and_goes_out_exactly_once_after_reconnecting` (Mock-SMTP offline: Fehler, kein Versand vor der Frist, Wiederverbindung des Kontos sendet sofort und genau einmal, Postausgang im Ordnerbaum erscheint und verschwindet); Speicher `franko-store/src/tests.rs::outbox_sends_each_mail_once_and_queues_the_copy` (atomares Nehmen, nie doppelt, Wecken nach Wiederverbindung), `outbox_without_copy_undo_retry_and_crash_recovery` (abgebrochener Versand wird nicht automatisch wiederholt); Fehlerarten `franko-smtp/src/tests.rs::offline_is_transient_missing_confirmation_is_not`; Abstände `franko-app/src/app/outbox.rs::tests::retries_slow_down_to_ten_minutes`.
- [x] Bei aktivem *Senden verzögern* verhindert Rückgängig innerhalb der Frist den Versand. – `franko-app/tests/compose.rs::undo_during_the_send_delay_brings_the_mail_back` (Klick auf **Rückgängig** im Hinweis, Mail zurück im Verfassen-Fenster, auch nach Ablauf der Frist kein Versand).
- [x] Entwurf übersteht Absturz der App (Test: Prozess beenden, neu starten, Entwurf vorhanden). – `franko-store/tests/draft_crash.rs::draft_survives_a_crash` (Kindprozess sichert Entwurf und Datei, endet mit `abort()`; neu geöffnet ist beides da); in der App `franko-app/tests/compose.rs::draft_survives_a_crash_and_reopens_on_start` (Cache auf der Platte, Programm endet ohne Schließen, beim Start öffnet sich das Fenster mit Text, Empfänger und Anhang wieder); Server-Entwürfe `draft_is_kept_on_the_server_and_continued_by_double_click`, `franko-imap/tests/sync.rs::drafts_are_appended_and_replaced_by_message_id`.
- [x] Anhänge mit Umlauten im Dateinamen kommen korrekt an (RFC 2231, Integration). – Mailpit `franko-smtp/tests/mailpit_send.rs::mailpit_receives_reply_with_markdown_and_umlaut_attachment` („Übersicht März.pdf“); Unit `franko-mime/src/compose/tests.rs::attachments_with_umlauts_use_rfc2231`; Anhängen in der App `franko-app/tests/compose.rs::draft_survives_a_crash_and_reopens_on_start` („Übersicht März.txt“).
- [x] Kopie liegt im Gesendet-Default-Ordner. – Dovecot `franko-imap/tests/dovecot_outbox.rs::dovecot_after_sending_copy_answered_and_draft_removed` (`\Seen`); App `franko-app/tests/compose.rs::reply_goes_out_once_with_headers_sent_copy_and_answered_flag`; Inhalt übersteht das Leeren des Caches `franko-store/src/tests.rs::queued_append_survives_a_cleared_blob_cache`.

## Tests

Unit (MIME-Aufbau, Zitat, Markdown), Integration (Mailpit + Dovecot), UI-Headless (Adress-Chips, Tastatur).

## Anwenderhilfe

`schreiben/verfassen.md`, `schreiben/markdown.md`, `schreiben/entwuerfe-und-postausgang.md`.

## Offene Punkte

- **Eingeklapptes Zitat** („Zitat anzeigen (2 Nachrichten)“ im Design) fehlt: Das Zitat steht als `>`-Zeilen im Editor, über oder unter dem eigenen Text. Iceds Editor kann Bereiche nicht einklappen; ein eigener Block unter dem Editor kommt mit der Signatur (M11) in Frage.
- **Anhänge per Einfügen** (Dateien aus der Zwischenablage) fehlen: Iced liest nur Text aus der Zwischenablage. Knopf und Ziehen (außer Wayland, ADR 0006) gehen.
- **Prüfungen vor dem Senden abschalten** (Hilfe, Referenz Einstellungen) folgt mit der Einstellungsseite in M14; die Prüfungen laufen immer, „Trotzdem senden“ geht immer.
- **Identitäten:** In M10 gibt es nur den Editor-Modus je Identität unter **Einstellungen → KONTEN → Konto**; Zitat-Position (`reply-below`) wirkt schon, ihre Einstellung kommt mit der Identitätsseite in M11. Signieren, Verschlüsseln, Sprache und Signatur im Verfassen-Fenster: M11/M12.
- **Genau einmal:** Reißt die Verbindung nach dem abschließenden Punkt ab (oder endet Franko während des Sendens), ist unklar, ob der Server die Mail hat. Franko sendet dann nicht automatisch neu, sondern lässt sie mit „Versand unterbrochen“ im Postausgang (Entscheidung zugunsten „nie doppelt“; Hilfe erklärt es).
- **SIZE-Limit:** Franko fragt es beim ersten Anhang per `EHLO` (ohne Anmeldung) ab; nennt der Server keins, gibt es keine Warnung. Der Base64-Aufschlag ist geschätzt (4/3).
- **Server-Entwürfe** werden per `APPEND` neu abgelegt und die vorige Fassung über `UID SEARCH HEADER Message-ID` gelöscht; ohne UIDPLUS bleibt sie mit `\Deleted` stehen, bis der Ordner bereinigt wird. Schließen kurz nach dem Tippen (< 0,8 s) kann den lokalen Entwurf wieder anlegen; er öffnet sich dann beim nächsten Start noch einmal (kein Datenverlust).
- **Mailpit** trägt Empfänger, die nur im Umschlag stehen, selbst als `Bcc`-Kopfzeile in die gespeicherte Mail ein; der Test prüft deshalb die verschickte Mail auf fehlende Bcc-Kopfzeile und Mailpits Empfängerliste auf den Bcc-Empfänger.
