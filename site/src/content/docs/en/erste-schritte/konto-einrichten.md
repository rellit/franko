---
title: Setting up an account
description: Add an email account to Franko — automatically with your address and password, or with manual server settings.
sidebar:
  order: 2
---

The first time you start Franko, it opens the **Add account** wizard. You can add more accounts later with the **+** at the bottom of the folder pane or via **Settings → Accounts → Add account**.

## What you need

- your email address and password, or
- for providers with two-factor sign-in, usually an **app password** (see [below](#app-passwords)), or
- for providers with browser sign-in (OAuth2), just your browser.

In version 1, Franko supports only **IMAP** for receiving and **SMTP** for sending. Mailboxes that are only reachable via POP3, Exchange (EWS) or a proprietary API can't be added.

## Automatic setup

1. Enter your **Name** (as recipients will see it), your **Email address** and your **Password**, then click **Next**.
2. Franko looks for the right server settings ("Looking up your provider's settings …"). To do this, it checks, one after the other and each with a time limit:
   - your provider's configuration file (the same method Thunderbird uses),
   - Thunderbird's public provider database, also for the mail host behind your domain,
   - your domain's DNS records,
   - and finally common server names such as `imap.example.com`, which it confirms with a test connection.
3. Franko fills in the form with the result and names the source above it, for example "Found: Provider settings" or "Found: Thunderbird database". Check the servers, ports and encryption, and click **Test connection**.
4. If the test succeeds, click **Done**. Franko now loads the folder list and starts syncing.

The result of the search is always a **suggestion**: you can change any field before you save. If Franko finds nothing, it says "Franko found no settings" and you enter the details yourself.

:::caution[Insecure suggestions]
If the configuration file only came unencrypted (HTTP), Franko points this out: it could have been altered on the way. Check the servers and ports especially carefully then. If the search suggests a connection with **No encryption**, Franko only takes it over once you check **I understand the warning**.
:::

## Manual setup

Click **Set up manually** in the wizard instead of **Next** – even while the search is still running. You'll find the details in your provider's help pages. The wizard has three sections:

1. **SENDER**: name, email address and password.
2. **INCOMING MAIL (IMAP)**: server, port, encryption (**TLS**, **STARTTLS** or **No encryption**), username, sign-in and **Use client certificate**.
3. **OUTGOING MAIL (SMTP)**: the same fields. If outgoing mail uses its own password, uncheck **Same password as for incoming mail** and enter it below.

If you change the encryption, Franko adjusts the port as long as it's still set to the default. Franko uses your email address as the user name until you change it yourself.

| Field | Typical values |
| --- | --- |
| IMAP server | `imap.example.com` |
| IMAP port and encryption | 993 with **TLS** (recommended) or 143 with **STARTTLS** |
| SMTP server | `smtp.example.com` |
| SMTP port and encryption | 465 with **TLS** (recommended) or 587 with **STARTTLS** |
| User name | usually the full email address |
| Authentication method | **Automatic** (*Automatically*; Franko picks the most secure method the server offers) |

For more on encryption and authentication methods, see [Sign-in and certificates](../../sicherheit/anmeldung-und-zertifikate/).

### Testing the connection and saving

**Test connection** checks incoming and outgoing mail at the same time. Afterwards, each section shows the result, for example "Verbunden · TLS 1.3 · Anmeldung mit SCRAM-SHA-256" (*Connected · TLS 1.3 · Signed in with SCRAM-SHA-256*), or the reason it didn't work: server not found, no connection, timeout, no STARTTLS, certificate not trusted, or sign-in rejected. What to do next is described under [Troubleshooting](../../hilfe/fehlerbehebung/#connection-and-sign-in).

If a server presents a certificate your system doesn't know, Franko opens the [certificate dialog](../../sicherheit/anmeldung-und-zertifikate/#certificate-warnings).

**Done** saves the account. If anything is still missing, Franko tells you below the form. Passwords, access tokens and passphrases are stored in your system's keyring, everything else in the settings file.

:::caution[Unencrypted]
The **No encryption** option is only meant for special cases, such as a local bridge running on your own computer. Franko then shows a warning. Only after you check **I understand the warning** will Franko test or save such a connection.
:::

## App passwords

When two-factor sign-in is turned on, many providers don't allow signing in over IMAP with your normal password. In that case, create an **app password** in your provider's security settings (sometimes called an "application password" or "device password") and enter it in Franko instead of your normal password.

### Gmail and Google Workspace

Google doesn't accept your normal password in email programs. Franko recognizes Google accounts and shows the button **Create app password at Google** below the password field, and again if Google rejects the sign-in. Here's how:

1. Turn on **2-Step Verification** in your Google account if it's still off.
2. Click **Create app password at Google** in Franko. Your browser opens [myaccount.google.com/apppasswords](https://myaccount.google.com/apppasswords).
3. Enter a name, for example "Franko", and copy the password shown. Google shows it only once.
4. Enter it in Franko as the **Password** and click **Test connection**.

If Google doesn't offer the page, you usually have a work or school account, use the Advanced Protection Program, or have 2-Step Verification set up only for security keys. If you change your Google password, app passwords stop working; create a new one then.

Labels appear as folders in Franko. If one is missing, open Gmail in your browser and tick **Show in IMAP** for it under **Settings → Labels**. **All Mail**, **Starred** and **Important** show messages that are already in other folders, so Franko only loads them when you open them.

## Browser sign-in (OAuth2)

With OAuth2 you sign in to your provider in your browser. Franko never sees your password; it only receives an access key (token), which it stores in the keyring and renews on its own.

For OAuth2, every mail program has to be registered with the provider. Franko does not ship its own registration yet. If your provider lists OAuth2 in its settings, the wizard points this out and still suggests signing in with a password – with large providers usually an [app password](#app-passwords). If you have a registration of your own (for example as your company's administrator), it works like this:

1. For incoming and outgoing mail, choose **OAuth2 (sign in with browser)** under **Sign-in**. You then don't need a password.
2. In the **SIGN IN WITH BROWSER (OAUTH2)** section, enter the **Authorization page** and **Token address** (both starting with `https://`), the **Client-ID**, the **Client secret (if required)** if needed, and the **Scopes (separated by spaces)**.
3. Click **Sign in with browser**. Franko opens the sign-in page and waits up to five minutes ("Waiting for the sign-in in your browser …"). Sign in and allow access; the wizard then shows "Signed in."
4. **Done** saves the account and the tokens.

If the authorization expires or you revoke it with your provider, the folder pane shows "Sign-in with browser needed" below the account. **Sign in again …** opens the wizard, where you sign in again with **Sign in with browser**.

## After setup

- **Account color and name:** In **Settings**, under **ACCOUNTS** on the left, click **Account** below the account: under **Account color** you pick one of eight colors. You change the account's name with the pencil next to the heading; **Enter** applies it, **Esc** discards it. The color appears as a stripe in the message list and as a dot in the folder tree.
- **Check the special folders:** Franko automatically assigns the inbox, sent, drafts, archive, spam and trash folders. If your server has several folders for the same purpose, take a look at [Special folders](../../ordnen/sonderordner/).
- **Sender and signature:** see [Identities and signatures](../../schreiben/identitaeten-und-signaturen/).
- **Synchronization:** You set how much Franko downloads in advance under [**Settings → Accounts → Synchronization**](../../referenz/einstellungen/#accounts) (*Settings → Accounts → Synchronization*).

## Changing servers

In **Settings**, under **ACCOUNTS** on the left, click **Account** below the account: the **SERVERS** section shows incoming and outgoing mail with their sign-in method. **Change servers …** opens the wizard with the account's details. If you leave a password field empty, the saved password stays. After **Done**, Franko reconnects; messages, folders and identities stay.

## Removing an account

On the same page, click **Remove account** under **SERVERS**. Franko explains what will go and only removes the account with **Remove permanently**; **Cancel** leaves everything as it is. Franko deletes the local cache, this account's outbox, the saved passwords, tokens and certificate passphrases, and a protected copy of the client certificate. The messages on the server are not touched.
