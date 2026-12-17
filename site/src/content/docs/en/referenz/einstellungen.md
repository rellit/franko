---
title: Settings
description: An overview of all of Franko's settings.
sidebar:
  order: 2
---

You open **Settings** with **Ctrl+,** (macOS: **Cmd+,**). Changes take effect immediately. In the settings, **F1** opens the help for the current page.

## General

Page **Allgemein**:

- **Minimize to the notification area on close** – Franko keeps running and notifies you of new mail.
- **Check for updates** – a notice at startup when a new version has been released.

## Appearance

Page **Appearance**:

- **Color scheme**: same as the system, light, dark.
- **Language:** Same as system, Deutsch, English. "Same as system" means German if your system is set to German, and English otherwise. The language applies immediately, including dates and the attribution line in replies.
- **Use the system title bar:** off (Franko draws its own title bar) or on.
- **Folder pane**: Left, Right, Hidden (**F9** hides and shows it).
- **List and preview**: Side by side, Stacked, List only.
- **List rows**: Follow the layout, Two lines, One line with columns.
- **Density**: Comfortable, Compact.

See [The interface](../../erste-schritte/oberflaeche/).

## Contacts

- List of your contacts with search; **Add contact**, edit, remove.
- **Import …** and **Export …** as vCard.
- **Include system address books.**

See [Contacts](../../schreiben/kontakte/).

## Accounts

Page **Accounts**, for each account:

- **Display name** and **Account color**.
- **Server:** IMAP and SMTP with address, port, encryption, authentication method, user name and trusted certificates. Use **Test connection** to check the details. See [Sign-in and certificates](../../sicherheit/anmeldung-und-zertifikate/).
- **Identities**: see [Identities and signatures](../../schreiben/identitaeten-und-signaturen/).
- **Synchronization**:
  - **Preload content**: the period for which Franko downloads email content in advance (default: 30 days). Headers are always loaded for all emails; emails over 1 MB only when you open them.
  - **Polling interval** for folders without push (default: 5 minutes).
  - **Connections**: how many connections Franko may open to the server at the same time (default: 2 – one keeps push open for new mail, one syncs). With 1 there is no push; Franko then also checks the inbox at the polling interval.
- **External content**: overrides the global setting for this account.
- **Save copy in Sent**: turn this off if the server saves a copy itself.
- **Notifications** for new mail in this account.
- **Remove account**.

## Special folders

Page **Special folders**, for each account under **ACCOUNTS**: assigning folders to roles, default destinations, showing assigned folders in the tree, also marking default destinations on the server (off); plus the roles of the unified view (for all accounts). See [Special folders](../../ordnen/sonderordner/).

## Action bar

Page **Action bar**: create, reorder and hide your own move buttons. See [Move buttons](../../ordnen/verschiebe-knoepfe/).

## Reading

Page **Reading**:

- **Preferred version**: HTML or text.
- **Font for plain-text emails**: proportional or fixed-width.
- **Mark as read**: immediately, after a delay, or never automatically.
- **External content**: never automatically, trusted senders, always; list of approved senders and domains. See [Images and privacy](../../lesen/bilder-und-datenschutz/).
- **Conversations**: **Show emails as conversations** (*Show emails as conversations*; default for all folders, individual folders via right-click → **Show as conversations**, *Show as conversations*); **Show own replies in conversations**. See [Conversations](../../lesen/threads/).

## Writing

Page **Writing**:

- **Delay sending**: off, 5, 10, 20 or 30 seconds.
- **User dictionary** for the spell checker.
- Turn the checks before sending (empty subject, forgotten attachment) on or off.

## Signatures

Page **Signatures**: the list of your signatures and the separator line `-- `. See [Identities and signatures](../../schreiben/identitaeten-und-signaturen/).

## Keys & certificates

Page **Schlüssel & Zertifikate**: your own and other people's OpenPGP keys and S/MIME certificates. See [Managing keys](../../sicherheit/schluessel-verwalten/).

## Keyboard shortcuts

Page **Tastenkürzel**: change or reset any shortcut. See [Keyboard shortcuts](../tastenkuerzel/).

## Advanced

Page **Erweitert**:

- **Clear cache**: deletes the local storage of one or all accounts. Franko rebuilds it from the server; nothing on the server is lost. Before that, Franko sends whatever is in the Outbox and stores locally saved drafts on the server.
- **Log**: set the level of detail and open the log folder. The log contains no passwords and no email content.
- **Storage locations** of settings, cache and log.
