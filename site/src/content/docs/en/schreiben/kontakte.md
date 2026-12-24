---
title: Contacts
description: Remember names and addresses, get them suggested while writing, import and export them – and the address books of your system.
sidebar:
  order: 6
---

Franko is not a contact manager, but it remembers names and addresses if you want it to. A contact has a **name**, one or more **addresses**, a **note** and its **OpenPGP keys** – nothing more.

![The Contacts settings page with search, three contacts and the system address books](../../../../assets/screens/en/franko-kontakte-light.png)

## Adding contacts

- **From an email:** In the email header, **…** opens a menu; **Add sender to contacts** takes the sender with their name. If the sender is already a contact, the entry isn't there. If the address already exists, nothing changes – unless that contact had no name yet.
- **By hand:** Under **Settings → Contacts**, **Add contact** creates a new one. That is also where you change names, addresses and notes or remove a contact (with **Undo**).

## OpenPGP keys

In a contact, the **OPENPGP KEYS** section shows the keys for its addresses: fingerprint, addresses, origin and state – **Verified**, **Accepted**, **Offered** or **Not in the key store** (the contact names a key Franko doesn't have yet).

- **Search** asks the chosen [key directories](../../sicherheit/schluessel-verwalten/#key-directories) for the contact's addresses and for missing keys.
- **Import …** reads a key file for this contact.
- **Remove** detaches the key from the contact and its addresses; right afterwards, **Undo** brings it back. The key itself stays under **Keys & Certificates**.
- **Mark as verified** and **Accept key** work as described in [Managing keys](../../sicherheit/schluessel-verwalten/#trust).

With **Search automatically**, Franko searches for new and imported contacts by itself. When you accept a key from an email, it shows up with the matching contact.

## While writing

When you type a name or part of an address into **To**, **Cc** or **Bcc**, Franko suggests matching contacts first, then addresses from your previous emails. A contact with several addresses appears once per address. The same applies when replying and forwarding.

## Import and export

Your contacts are stored as a **vCard file** `contacts.vcf` in Franko's data folder – a format almost every address book can read.

- **Import …** reads a `.vcf` file (vCard 2.1, 3.0 or 4.0, for example from Thunderbird, Outlook, Google Contacts or your phone). Franko takes the name, addresses, note and embedded OpenPGP keys (like a manual import); it leaves out phone numbers, photos and the like. Contacts with an address that already exists are completed rather than duplicated. Franko skips entries without an address and tells you how many there were.
- **Export …** writes all contacts to a `.vcf` file, keys only as a fingerprint (`KEY:openpgp4fpr:…`).
- **Export with keys …** embeds the public keys – this way you take contacts together with their keys to another device.

`contacts.vcf` itself only holds keys as fingerprints; the keys are in the key store.

## System address books

If **Include system address books** is on (the default), Franko also suggests addresses from your system's address book while you write. Franko only reads these address books, never changes them and does not copy them into its own contacts.

| System | What Franko reads |
| --- | --- |
| Linux with GNOME | the address books of GNOME Contacts or Evolution, including connected online accounts |
| Linux with KDE | the personal address book (vCard folder) |
| Linux, Franko as a Flatpak | nothing: the sandbox does not give access to the address books |
| macOS | not yet – comes with the signed app bundle |
| Windows | not possible: Windows only gives its address book to apps from the Store |

Below the setting, Franko shows which address books it found and how many addresses they contain.
