---
title: Frequently asked questions
description: Answers to frequently asked questions about Franko.
sidebar:
  order: 2
---

### Does Franko cost anything?

No. Franko is free software under the MIT license. You may use, share and modify it free of charge.

### Does Franko work with Gmail, Outlook.com, GMX, Web.de …?

It works with any provider that offers **IMAP** and **SMTP** – which is almost all of them. With the big providers, depending on your account settings, you need an app password or you sign in with OAuth2 in your browser. Gmail needs an app password, and Franko takes you there: [Gmail and Google Workspace](../../erste-schritte/konto-einrichten/#gmail-and-google-workspace). Features that only work through a provider's own interfaces (e.g. Gmail labels as labels, Exchange calendars) are not supported.

### Is there POP3 or Exchange support?

No, Franko 1.0 supports IMAP only. POP3, Exchange (EWS) and JMAP are not planned, but not ruled out either.

### Does Franko have a calendar or an address book?

No calendar: Franko is deliberately an email program, and calendar invitations appear as an `.ics` attachment that you open with your calendar app. A small address book, yes: [contacts](../../schreiben/kontakte/) with name, addresses and a note, which you can import and export as vCard. On top of that, Franko suggests addresses from your previous emails and from your system's address book.

### Can I create filter rules?

Not in version 1. Many providers offer filters on the server (often called "rules" or "Sieve"); they work no matter which mail program you use. With the [move buttons](../../ordnen/verschiebe-knoepfe/) you can sort mail by hand very quickly.

### Does Franko read my mail or send data anywhere?

No. Franko only talks to your mail servers. The only exceptions are ones you trigger yourself: external images you allow; looking up server settings during account setup; looking up keys via WKD; checking for new versions (can be turned off).

### Where is my mail stored?

On your mail server. Franko keeps a copy in a local cache so that it's fast and works offline. You can delete this copy at any time; Franko downloads it again.

### Can I use Franko on several computers?

Yes. Because IMAP keeps everything on the server, you see the same state everywhere. Settings such as move buttons or special folder assignments apply per computer.

### Why doesn't Franko ask "Really delete?"

Because you can undo almost every action with **Undo** or **Ctrl+Z**. Franko only asks for confirmation when you delete permanently and when you move mail between accounts.

### Why does Windows show a warning on first launch?

Our Windows packages aren't signed, and Windows doesn't know the files yet. What this means and what you can do is explained under [Installation](../../erste-schritte/installation/#why-does-windows-warn-about-franko).

### Why does macOS show a warning on first launch?

Franko for macOS is not yet signed by Apple. How to open it anyway is explained under [Installation](../../erste-schritte/installation/#macos).

### Why is the program called Franko?

We explain that [here](../../ueber/name/).
