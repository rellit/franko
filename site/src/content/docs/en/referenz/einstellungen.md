---
title: Settings
description: An overview of all of Franko's settings.
sidebar:
  order: 2
---

You open **Settings** with **Ctrl+,** (macOS: **Cmd+,**). Changes take effect immediately. In the settings, **F1** opens the help for the current page. At the bottom of the navigation, below the accounts, there are also **Help** (the same page as **F1**) and **About Franko**.

## General

Page **General**:

- **Unified view:** **Combine accounts under “Unified” at the top** (on) and, below it, the folders that appear there: **Inbox**, **Drafts**, **Sent**, **Archive**, **Spam**, **Trash** (Inbox, Sent and Drafts at first). When turned off, the choice is kept but locked. **Unified** appears with two or more accounts; whether an account takes part is set in its special folders. See [The unified inbox](../../ordnen/sonderordner/#the-unified-inbox).
- **Minimize to the notification area on close** – Franko keeps running, notifies you of new mail and shows the number of unread messages in the inboxes of all accounts on its icon. Clicking the icon brings the window back; the icon's menu has **Open Franko** and **Quit**. If your system has no notification area (some Linux desktops), a note says so below the setting, and closing quits Franko as usual.
- **Check for updates** (section **UPDATES**) – at startup, Franko asks GitHub for the latest version. If a newer one has been released, the right end of the status bar shows "Franko … is available"; clicking it opens the release page in your browser, the ✕ hides the notice. Franko does not download or install anything by itself. As a Flatpak, Franko does not have this switch; updates then come through Flatpak.

## Appearance

Page **Appearance**:

- **Color scheme**: same as the system, light, dark.
- **Language:** Same as system, Deutsch, English. "Same as system" means German if your system is set to German, and English otherwise. The language applies immediately, including dates and the attribution line in replies.
- **Use the system title bar:** off (Franko draws its own title bar) or on.
- **Folder pane**: Left, Right, Hidden (**F9** hides and shows it).
- **Space between accounts**: None, Medium, Large.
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

- **Name** and **Account color**. You change the name with the pencil next to it: **Enter** or ✓ applies it, **Esc** or ✕ discards it. An empty name can't be applied. With two or more accounts, the arrows **Move up** and **Move down** next to it change the order of the accounts.
- **Folders** (only if some are not subscribed): **Subscribe to all** or **Show all folders**.
- **SERVERS:** IMAP and SMTP with address, port and sign-in method. **Change servers …** opens the wizard with encryption, username, sign-in, client certificate, OAuth2 and trusted certificates; use **Test connection** to check the details. See [Setting up an account](../../erste-schritte/konto-einrichten/#changing-servers) and [Sign-in and certificates](../../sicherheit/anmeldung-und-zertifikate/).
- **Identities**: see [Identities and signatures](../../schreiben/identitaeten-und-signaturen/).
- **Synchronization**:
  - **Preload content**: the period for which Franko downloads email content in advance (default: 30 days). Headers are always loaded for all emails; emails over 1 MB only when you open them.
  - **Polling interval** for folders without push (default: 5 minutes).
  - **Connections**: how many connections Franko may open to the server at the same time (default: 2 – one keeps push open for new mail, one syncs). With 1 there is no push; Franko then also checks the inbox at the polling interval.
- **External content**: overrides the global setting for this account.
- **Save copy in Sent**: turn this off if the server saves a copy itself.
- **Notifications:** **Notify me of new mail in the Inbox** (on). Franko reports new unread messages with sender and subject; clicking the notification opens the message. If more than three arrive at once, you get one summary. At startup, Franko does not report anything that was already there.
- **Remove account** (under **SERVERS**, confirm with **Remove permanently**): deletes the account's cache, outbox and saved credentials; the messages on the server stay. See [Removing an account](../../erste-schritte/konto-einrichten/#removing-an-account).

## Special folders

Page **Special folders**, for each account under **ACCOUNTS**: assigning folders to roles, default destinations, showing assigned folders in the tree, also marking default destinations on the server (off); plus **Also show this account's mail under “Unified”** (on). Which folders appear under **Unified** applies to all accounts and is set under **General**. See [Special folders](../../ordnen/sonderordner/).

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
- **Spell checking:** the dictionaries found; if they are missing on Linux, the command to install them with **Copy command** and **Search again**.
- **User dictionary** for the spell checker.
- **Checks before sending:** turn **Warn if the subject is empty** and **Warn about a missing attachment** on or off. Franko always warns about mail that is too large if the server states a limit.

## Signatures

Page **Signatures**: the list of your signatures and the separator line `-- `. See [Identities and signatures](../../schreiben/identitaeten-und-signaturen/).

## Keys & Certificates

Page **Keys & Certificates**: your own and other people's OpenPGP keys and S/MIME certificates – **Create key**, **Import …**, export, **Mark as verified**, **Trust certificate** and **Delete**. Without a keyring, a **Passphrase** field protects new own keys. Below are the **OFFERED KEYS** with **Accept key** and **Don't accept**, the choice **Keys from emails** (*Ask*, *Accept automatically*, *Never*), the **KEY DIRECTORIES** (a checkbox per directory, plus **Search automatically** and **Refresh keys regularly**) and **Encrypt subject**. See [Managing keys](../../sicherheit/schluessel-verwalten/), [Key directories](../../sicherheit/schluessel-verwalten/#key-directories) and [Encryption and signatures](../../sicherheit/verschluesselung/#encrypting-the-subject).

## Keyboard shortcuts

Page **Keyboard shortcuts**: the list of all commands with their shortcut. Click **Change** and press the new keys (**Esc** cancels); **No shortcut** removes the shortcut, **Reset** restores the default, **Reset all** restores all of them. If a shortcut is assigned twice, **Also assigned to: …** appears below it; the changed one wins. See [Keyboard shortcuts](../tastenkuerzel/).

## Advanced

Page **Advanced**:

- **Clear cache**: for one account or for all of them. Deletes the local copy of your mail; Franko downloads it again from the server, and nothing on the server is lost. The Outbox, locally saved drafts and changes not yet sent to the server are kept.
- **Log**: **Normal** or **Detailed** (for troubleshooting). The log contains no passwords and no email content, and addresses only shortened.
- **Storage locations** of settings, cache and log, each with **Open**.
