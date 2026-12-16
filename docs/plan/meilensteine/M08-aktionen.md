# M08 – Aktionen

**Ziel:** Mails lassen sich schnell ordnen – per Aktionsleiste, eigenen Verschiebe-Knöpfen, Drag & Drop, Tastatur und Kontextmenü –, und alles ist rückgängig zu machen.

**Voraussetzungen:** M07, ADR 0006 (Drag & Drop, eigener Code) · **Konzept:** Aktionen und Bedienung

## Umfang

- Aktionen in `franko-core` als Befehle mit Umkehrung (Undo-Stapel): verschieben, kopieren, löschen (in Papierkorb), endgültig löschen, gelesen, markieren, Spam/Kein Spam.
- IMAP: `MOVE`, sonst `COPY` + `\Deleted` + `UID EXPUNGE`; Offline-Warteschlange; Konflikte (Mail schon weg) still verwerfen.
- Spam-Knopf: in Spam-Rolle des jeweiligen Kontos, Keyword `$Junk` setzen, `$NotJunk` entfernen; in der Spam-Rolle wird er zu „Kein Spam“.
- Verschiebe-Knöpfe: Konfiguration (Bezeichnung, Icon aus Lucide-Auswahl, Ziel Rolle oder konkreter Ordner, Verschieben/Kopieren, optional als gelesen markieren, Kürzel Alt+1…9), Überlauf ins „…“-Menü, ausgegraut bei Fremdkonto-Ordner.
- Mehrfachauswahl (Strg/Cmd+Klick, Shift+Klick, Strg/Cmd+A, Shift+Pfeil); Vorschau zeigt „N Nachrichten ausgewählt“.
- Drag & Drop: Mails auf Ordner/Rollen (Strg bzw. Alt = kopieren), zwischen Konten mit Rückfrage, Ordner im Baum umhängen; Drag-Abbild mit Anzahl.
- Kontextmenü auf Mail und Ordner; Ordneraktionen (anlegen, umbenennen, löschen, abonnieren, alle gelesen, Spam/Papierkorb leeren).
- Rückgängig-Leiste unten (8 s) + Strg/Cmd+Z; Rückfrage nur bei endgültigem Löschen und Konto-übergreifendem Verschieben.
- Tastenkürzel laut Konzept, frei belegbar (Speicherung in den Einstellungen).

## Abnahmekriterien

- [x] Jede Aktion ist einzeln und als Mehrfachauswahl per Integrationstest abgedeckt, mit und ohne `MOVE`. – `franko-imap/tests/dovecot_actions.rs::dovecot_every_action_with_and_without_move` (Dovecot „full“ mit MOVE und „basic“ ohne MOVE, mit UIDPLUS: verschieben einzeln und zu dritt, kopieren, löschen, endgültig löschen, gelesen, markieren, Spam/Kein Spam, Ordner anlegen/umbenennen/abonnieren/löschen, alle gelesen, leeren); dieselben Fälle gegen den Mock-Server in `franko-imap/tests/sync.rs::actions_reach_the_server_with_and_without_move` und `folder_actions_reach_the_server`; Planung je Auswahl `franko-app/src/actions.rs::tests::toggles_follow_the_whole_selection`.
- [x] Spam im gemeinsamen Posteingang verschiebt jede Mail in den Spam ihres Kontos und setzt `$Junk` (Integration). – `dovecot_actions.rs::dovecot_spam_in_shared_inbox_goes_to_each_accounts_junk` (zwei Dovecot-Konten, eines mit zusätzlichem „Spam“-Ordner); Planung `actions.rs::tests::spam_goes_to_each_accounts_junk_with_keywords_and_undo`; in der App mit J und Shift+J `franko-app/tests/actions.rs::default_shortcuts_work_and_rebinding_survives_restart`.
- [x] Rückgängig stellt nach Verschieben, Löschen und Spam den vorherigen Zustand am Server wieder her (Integration). – `dovecot_every_action_with_and_without_move` (Undo nach jedem dieser Schritte, Server-Zustand samt Flags verglichen); mitten in der Ausführung `franko-store/src/tests.rs::undo_while_the_engine_moves_is_caught_up` und `actions_queued_while_the_engine_moves_follow_the_mail`; über die Hinweisleiste in der App `actions.rs::move_buttons_role_across_accounts_folder_only_in_its_own`.
- [x] Verschiebe-Knopf mit Ziel-Rolle funktioniert über Konten hinweg; mit konkretem Ordner ist er für Mails anderer Konten ausgegraut (UI-Test). – `franko-app/tests/actions.rs::move_buttons_role_across_accounts_folder_only_in_its_own` (zwei Mock-Server, Klick auf den ausgegrauten Knopf ohne Wirkung, Tooltip-Grund, Alt+1 legt jede Mail im Archiv ihres Kontos ab); Einstellungsseite `toolbar_settings_page_edits_buttons`; Regel `actions.rs::tests::role_button_works_across_accounts_folder_button_only_in_its_own`.
- [x] Offline ausgeführte Aktionen werden nach Wiederverbindung genau einmal ausgeführt (Integration). – `dovecot_actions.rs::dovecot_offline_actions_run_exactly_once`, Mock `sync.rs::offline_actions_run_exactly_once`.
- [x] Alle Standard-Tastenkürzel lösen die richtige Aktion aus; Umbelegung bleibt nach Neustart erhalten (UI-Test). – `actions.rs::default_shortcuts_work_and_rebinding_survives_restart` (jedes Standard-Kürzel ergibt seinen Befehl; M, S, Strg+Z, J, Shift+J, A, Entf, Alt+1, Shift+Entf mit Rückfrage wirken am Mock-Server; Archivieren auf E umgelegt, `settings.toml` neu geladen, neue App-Instanz); Strg+A, Shift+↓ in `selection_context_menus_and_folder_actions`; Kürzel-Tabelle `franko-core/src/keys.rs::tests::defaults_match_the_concept`.
- [x] Drag & Drop auf Rolle schreibt ins Default-Ziel (UI-Test + Integration). – UI `actions.rs::drag_and_drop_on_roles_folders_and_across_accounts` (Rolle Archiv mit zwei Quellen → Standardziel, gemeinsame Rolle mit Strg = kopieren, fremdes Konto mit Rückfrage, Ordner umhängen); Integration `dovecot_actions.rs::dovecot_drop_on_role_writes_to_default_target`.

## Tests

Unit (Undo-Stapel, Befehle), Integration (Dovecot mit/ohne MOVE), UI-Headless (Tastatur, Auswahl, Knöpfe).

## Anwenderhilfe

`ordnen/aktionen.md`, `ordnen/verschiebe-knoepfe.md`, `referenz/tastenkuerzel.md`.

## Offene Punkte

- **Kürzel umbelegen** geht bis M14 nur in `settings.toml` (`[keys]`, z. B. `archive = "E"`); die Seite **Einstellungen → Tastenkürzel** mit Doppelbelegungs-Hinweis kommt mit M14. Die Belegung wirkt sofort und nach dem Neustart.
- **Neu, Antworten, Allen antworten, Weiterleiten** (Strg+N/R/Shift+R/L) sind belegt und in der Leiste, tun aber erst mit M10 etwas; **Suchen** (Strg+F) mit M09.
- **Kopieren** und **Übertragen in ein anderes Konto** haben kein Rückgängig (Hilfe sagt es). Übertragen hängt die Mail aus dem Cache an (`APPEND`); ist ihr Inhalt noch nicht geladen, lädt Franko ihn zuerst.
- **Ohne UIDPLUS** kann Franko ein Verschieben, das der Nutzer während der Ausführung zurücknimmt, nicht nachholen (keine neue UID): Die Mail bleibt im Ziel, der Abgleich zeigt sie dort (Warnung im Log). Dovecot und alle gängigen Server haben UIDPLUS.
- **Nachgefragt** wird auch beim Löschen und Leeren eines Ordners – beides lässt sich nicht umkehren (Hilfe angepasst; der Umfang nannte nur endgültiges Löschen und Konto-übergreifendes Verschieben).
- **Kein „Neuer Ordner“ auf oberster Ebene:** Ordner entstehen als Unterordner per Kontextmenü; ein Eintrag im Konto-Kontextmenü folgt bei Bedarf.
- **Kontextmenü einer Mail** öffnet sich unter der angeklickten Zeile (am unteren Rand darüber), nicht an der Zeigerposition; Einträge mit Kürzel in Klammern.
- **Icon-Auswahl** umfasst die gebündelten Lucide-Icons der App (48), die Suche filtert nach dem englischen Namen.
- **Warteschlange:** Nummern werden nicht mehr wiederverwendet (Migration 4, `AUTOINCREMENT`); die Engine liest jeden Eintrag unmittelbar vor der Ausführung neu und holt während einer Runde eingereihte Aktionen in derselben Runde nach. Gefunden über einen UI-Test (Spam, sofort Kein Spam).
- **Mac:** Rückschritt wirkt als Entf (Shift+Rückschritt = endgültig löschen); Kopieren beim Ziehen mit Alt. Auf dem Mac nicht von Hand geprüft.

