---
title: Glossary
description: Email and Franko terms, briefly explained.
sidebar:
  order: 3
---

**App password** – A separate password that your provider generates for a single program. You need one if your account is protected with two-factor authentication.

**Autocrypt** – A method in which mail programs invisibly include their public OpenPGP key in every email.

**Autodiscovery** – Finding the server settings automatically from the email address.

**Cache** – Franko's local storage for folders, headers and email content. It makes Franko fast and usable offline, and it can be rebuilt from the server at any time.

**Certificate** – A digital confirmation that a key belongs to a server or a person.

**Conversation (thread)** – Emails that reply to each other, grouped together.

**Standardziel** (*Default destination*) – The one folder of a role that Franko writes to.

**Fingerabdruck** (*Fingerprint*) – A short, unique string of characters that identifies a certificate or key. Used for comparing over a second channel.

**HTML mail** – An email with formatting, similar to a web page.

**Identität** (*Identity*) – A sender address with a name, signature and defaults. An account can have several.

**IMAP** – The protocol Franko uses to access your mailbox. The emails stay on the server; all devices see the same state.

**Keyring** – Your operating system's secure password store.

**Markdown** – A simple syntax for formatting, e.g. `**bold**`.

**OAuth2** – Signing in through the provider's website; the mail program only receives an access token, never your password.

**OpenPGP** – A method for signing and encrypting with keys you create yourself.

**Postausgang** (*Outbox*) – A queue for emails that could not be sent yet.

**Role** – In Franko, a special-folder entry such as **Gesendet** (*Sent*), backed by one or more real folders.

**S/MIME** – A method for signing and encrypting with certificates issued by certificate authorities.

**SMTP** – The protocol for sending email.

**Sonderordner** (*Special folders*) – Folders with a special job: **Entwürfe** (*Drafts*), **Gesendet**, **Archiv** (*Archive*), **Spam**, **Papierkorb** (*Trash*).

**STARTTLS** – A method for switching a connection that starts out unencrypted over to encryption.

**TLS** – Encryption of the connection between Franko and the mail server.

**Unified inbox** – The inbox of all your accounts in a single list.

**WKD (Web Key Directory)** – A directory at your mail provider from which the OpenPGP keys for addresses can be retrieved.
