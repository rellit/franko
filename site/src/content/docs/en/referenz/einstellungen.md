---
title: Settings
description: An overview of all of Franko's settings.
sidebar:
  order: 2
---

You open **Einstellungen** (*Settings*) with **Ctrl+,** (macOS: **Cmd+,**). Changes take effect immediately. In the settings, **F1** opens the help for the current page.

## General

Page **Allgemein**:

- **Beim Schließen in den Infobereich minimieren** (*Minimize to the notification area on close*) – Franko keeps running and notifies you of new mail.
- **Nach Updates suchen** (*Check for updates*) – a notice at startup when a new version has been released.

## Appearance

Page **Darstellung**:

- **Farbschema** (*Color scheme*): same as the system, light, dark.
- **Language:** Same as system, Deutsch, English. "Same as system" means German if your system is set to German, and English otherwise. The language applies immediately, including dates and the attribution line in replies.
- **System title bar:** off (Franko draws its own title bar) or on.
- **Ordnerleiste** (*Folder pane*): left, right, hidden.
- **Liste und Vorschau** (*List and preview*): side by side, one above the other, list only.
- **Listenzeilen** (*List rows*): two lines, or one line with columns.
- **Dichte** (*Density*): comfortable, compact.

See [The interface](../../erste-schritte/oberflaeche/).

## Contacts

- List of your contacts with search; **Add contact**, edit, remove.
- **Import …** and **Export …** as vCard.
- **Include system address books.**

See [Contacts](../../schreiben/kontakte/).

## Accounts

Page **Konten**, for each account:

- **Anzeigename** (*Display name*) and **Kontofarbe** (*Account color*).
- **Server:** IMAP and SMTP with address, port, encryption, authentication method, user name and trusted certificates. Use **Verbindung testen** (*Test connection*) to check the details. See [Sign-in and certificates](../../sicherheit/anmeldung-und-zertifikate/).
- **Identitäten** (*Identities*): see [Identities and signatures](../../schreiben/identitaeten-und-signaturen/).
- **Synchronisation** (*Synchronization*):
  - **Inhalte vorab laden** (*Preload content*): the period for which Franko downloads email content in advance (default: 30 days). Headers are always loaded for all emails; emails over 1 MB only when you open them.
  - **Abfrageintervall** (*Polling interval*) for folders without push (default: 5 minutes).
  - **Verbindungen** (*Connections*): how many connections Franko may open to the server at the same time (default: 2 – one keeps push open for new mail, one syncs). With 1 there is no push; Franko then also checks the inbox at the polling interval.
- **Externe Inhalte** (*External content*): overrides the global setting for this account.
- **Kopie in Gesendet ablegen** (*Save copy in Sent*): turn this off if the server saves a copy itself.
- **Benachrichtigungen** (*Notifications*) for new mail in this account.
- **Konto entfernen** (*Remove account*).

## Special folders

Page **Sonderordner**, for each account under **KONTEN** (*Accounts*): assigning folders to roles, default destinations, showing assigned folders in the tree, also marking default destinations on the server (off); plus the roles of the unified view (for all accounts). See [Special folders](../../ordnen/sonderordner/).

## Action bar

Page **Aktionsleiste**: create, reorder and hide your own move buttons. See [Move buttons](../../ordnen/verschiebe-knoepfe/).

## Reading

Page **Lesen**:

- **Bevorzugte Fassung** (*Preferred version*): HTML or text.
- **Schrift für Textmails** (*Font for plain-text emails*): proportional or fixed-width.
- **Als gelesen markieren** (*Mark as read*): immediately, after a delay, or never automatically.
- **Externe Inhalte**: never automatically, trusted senders, always; list of approved senders and domains. See [Images and privacy](../../lesen/bilder-und-datenschutz/).
- **Konversationen** (*Conversations*): **Mails als Konversationen zeigen** (*Show emails as conversations*; default for all folders, individual folders via right-click → **Als Konversationen anzeigen**, *Show as conversations*); **Eigene Antworten in Konversationen zeigen** (*Show own replies in conversations*). See [Conversations](../../lesen/threads/).

## Writing

Page **Schreiben**:

- **Senden verzögern** (*Delay sending*): off, 5, 10, 20 or 30 seconds.
- **Benutzerwörterbuch** (*User dictionary*) for the spell checker.
- Turn the checks before sending (empty subject, forgotten attachment) on or off.

## Signatures

Page **Signaturen**: the list of your signatures and the separator line `-- `. See [Identities and signatures](../../schreiben/identitaeten-und-signaturen/).

## Keys & certificates

Page **Schlüssel & Zertifikate**: your own and other people's OpenPGP keys and S/MIME certificates. See [Managing keys](../../sicherheit/schluessel-verwalten/).

## Keyboard shortcuts

Page **Tastenkürzel**: change or reset any shortcut. See [Keyboard shortcuts](../tastenkuerzel/).

## Advanced

Page **Erweitert**:

- **Cache leeren** (*Clear cache*): deletes the local storage of one or all accounts. Franko rebuilds it from the server; nothing on the server is lost. Before that, Franko sends whatever is in the Outbox and stores locally saved drafts on the server.
- **Protokoll** (*Log*): set the level of detail and open the log folder. The log contains no passwords and no email content.
- **Speicherorte** (*Storage locations*) of settings, cache and log.
