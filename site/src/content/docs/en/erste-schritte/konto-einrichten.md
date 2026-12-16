---
title: Setting up an account
description: Add an email account to Franko — automatically with your address and password, or with manual server settings.
sidebar:
  order: 2
---

The first time you start Franko, it opens the **Konto hinzufügen** (*Add account*) wizard. You can add more accounts later with the **+** at the bottom of the folder pane or via **Einstellungen → Konten → Konto hinzufügen** (*Settings → Accounts → Add account*).

## What you need

- your email address and password, or
- for providers with two-factor sign-in, usually an **app password** (see [below](#app-passwords)), or
- for providers with browser sign-in (OAuth2), just your browser.

In version 1, Franko supports only **IMAP** for receiving and **SMTP** for sending. Mailboxes that are only reachable via POP3, Exchange (EWS) or a proprietary API can't be added.

## Automatic setup

1. Enter your **Name** (as recipients will see it), your **E-Mail-Adresse** (*Email address*) and your **Passwort** (*Password*), then click **Weiter** (*Next*).
2. Franko looks for the right server settings. To do this, it checks, one after the other:
   - your provider's configuration file (the same method Thunderbird uses),
   - Thunderbird's public provider database,
   - your domain's DNS records,
   - and finally common server names such as `imap.example.com`.
3. Franko shows the result. Check the servers, ports and encryption, and click **Verbindung testen** (*Test connection*).
4. If the test succeeds, click **Fertig** (*Done*). Franko now loads the folder list and starts syncing.

The result of the search is always a **suggestion**: you can change any field before you save. If a suggestion was only available over an unencrypted connection, Franko marks it as insecure.

## Manual setup

Click **Manuell einrichten** (*Set up manually*) in the wizard at any time. You'll find the details in your provider's help pages. The wizard has three sections:

1. **Absender** (*Sender*): name, email address and password.
2. **Posteingang (IMAP)** (*Incoming mail (IMAP)*): server, port, encryption (**TLS**, **STARTTLS** or **Keine Verschlüsselung** (*No encryption*)), user name and authentication.
3. **Postausgang (SMTP)** (*Outgoing mail (SMTP)*): the same fields. If outgoing mail uses its own password, uncheck **Gleiches Passwort wie für den Posteingang** (*Same password as for incoming mail*) and enter it below.

If you change the encryption, Franko adjusts the port as long as it's still set to the default. Franko uses your email address as the user name until you change it yourself.

| Field | Typical values |
| --- | --- |
| IMAP server | `imap.example.com` |
| IMAP port and encryption | 993 with **TLS** (recommended) or 143 with **STARTTLS** |
| SMTP server | `smtp.example.com` |
| SMTP port and encryption | 465 with **TLS** (recommended) or 587 with **STARTTLS** |
| User name | usually the full email address |
| Authentication method | **Automatisch** (*Automatically*; Franko picks the most secure method the server offers) |

For more on encryption and authentication methods, see [Sign-in and certificates](../../sicherheit/anmeldung-und-zertifikate/).

### Testing the connection and saving

**Verbindung testen** checks incoming and outgoing mail at the same time. Afterwards, each section shows the result, for example "Verbunden · TLS 1.3 · Anmeldung mit SCRAM-SHA-256" (*Connected · TLS 1.3 · Signed in with SCRAM-SHA-256*), or the reason it didn't work: server not found, no connection, timeout, no STARTTLS, certificate not trusted, or sign-in rejected. What to do next is described under [Troubleshooting](../../hilfe/fehlerbehebung/#connection-and-sign-in).

If a server presents a certificate your system doesn't know, Franko opens the [certificate dialog](../../sicherheit/anmeldung-und-zertifikate/#certificate-warnings).

**Fertig** saves the account. If anything is still missing, Franko tells you below the form. Passwords are stored in your system's keyring, everything else in the settings file.

:::caution[Unencrypted]
The **Keine Verschlüsselung** option is only meant for special cases, such as a local bridge running on your own computer. Franko then shows a warning. Only after you check **Ich habe die Warnung verstanden** (*I understand the warning*) will Franko test or save such a connection.
:::

## App passwords

When two-factor sign-in is turned on, many providers don't allow signing in over IMAP with your normal password. In that case, create an **app password** in your provider's security settings (sometimes called an "application password" or "device password") and enter it in Franko instead of your normal password.

## Browser sign-in (OAuth2)

If your provider offers sign-in via OAuth2, Franko opens your browser. Sign in there as usual and allow access. Franko then takes over again automatically. Franko never sees your password; it only receives an access key (token), which it stores in the keyring and renews on its own.

## After setup

- **Account color and name:** Under **Einstellungen → Konten**, you give each account a display name and a color. The color appears as a stripe in the message list and as a dot in the folder tree.
- **Check the special folders:** Franko automatically assigns the inbox, sent, drafts, archive, spam and trash folders. If your server has several folders for the same purpose, take a look at [Special folders](../../ordnen/sonderordner/).
- **Sender and signature:** see [Identities and signatures](../../schreiben/identitaeten-und-signaturen/).
- **Synchronization:** You set how much Franko downloads in advance under [**Einstellungen → Konten → Synchronisation**](../../referenz/einstellungen/#accounts) (*Settings → Accounts → Synchronization*).

## Removing an account

**Einstellungen → Konten**, select the account, **Konto entfernen** (*Remove account*). Franko deletes the local cache and the saved credentials for this account. The messages on the server are not touched.
