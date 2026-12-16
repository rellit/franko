---
title: Sign-in and certificates
description: Connection encryption, sign-in methods, passwords in the keyring, and certificate warnings.
sidebar:
  order: 1
---

## Connection encryption

By default, Franko connects to your mail server over an encrypted connection. There are three settings per server:

| Setting | Usual ports | Behavior |
| --- | --- | --- |
| **TLS** (recommended) | IMAP 993, SMTP 465 | The connection is encrypted from the very first second |
| **STARTTLS** | IMAP 143, SMTP 587 | The connection starts unencrypted and is switched to encryption right away. If the server doesn't offer this, **Franko stops** instead of carrying on unencrypted |
| **No encryption** | IMAP 143, SMTP 587 | Only after an explicit warning, e.g. for a local bridge. In the setup wizard you confirm it with **I understand the warning** |

## Sign-in methods

With the setting **Automatic** in the **Sign-in** field of the setup wizard, Franko picks the most secure method your server offers, in this order: SCRAM-SHA-256-PLUS, SCRAM-SHA-256, SCRAM-SHA-1-PLUS, SCRAM-SHA-1, PLAIN, LOGIN. If the server refuses the binding to the TLS connection that the "-PLUS" stands for, Franko signs in once more using the same SCRAM method without "-PLUS". Under **Settings → Accounts → ** your account ** → Server → Sign-in** you can set a fixed method if a server causes trouble.

| Method | In brief |
| --- | --- |
| **SCRAM** (SHA-256, SHA-1, each also as "-PLUS") | Your password is never sent, only proof that you know it. Preferred |
| **Password** (PLAIN, LOGIN) | Your password is sent over the encrypted connection. The usual case |
| **CRAM-MD5** | Old method for older servers; only used if you explicitly select it |
| **OAuth2** (OAUTHBEARER, XOAUTH2) | You sign in in your browser; Franko only receives an access token |
| **Client certificate** (EXTERNAL) | Sign-in with a certificate alone, e.g. in companies |

Franko version 1 does not support Kerberos (GSSAPI).

### OAuth2 with providers that aren't preconfigured

For OAuth2, every mail program has to be registered with the provider. Where Franko has no built-in configuration, you can enter the provider's addresses and your own client ID under **Server → Sign-in → OAuth2 → Advanced**. An [app password](../../erste-schritte/konto-einrichten/#app-passwords) is often the simpler option.

## Where passwords are stored

Franko stores passwords and access tokens only in your system's keyring:

- **Windows:** Credential Manager
- **macOS:** Keychain
- **Linux:** Secret Service (GNOME Keyring, KWallet)

The entries are named `franko: <account name> (IMAP)` and `franko: <account name> (SMTP)`.

Franko never writes passwords to a file or to the log. If there is no keyring, Franko opens the **No keyring available** window at startup. There you enter the passwords for your accounts and click **Apply**. Franko then keeps them in memory only, until you quit it. During that time, the bottom of the folder pane reads **No keyring – passwords only last until you quit.**

## Certificate warnings

When connecting, Franko checks the server's certificate against your system's trusted certificate authorities – so company certificates that your IT department has installed work without any extra step.

If the check fails, Franko shows the **Certificate not trusted** dialog. It shows:

- the server,
- the problem, such as **expired**, **issued for a different server name**, **self-signed** or **unknown issuer**,
- whom the certificate was issued to and by whom,
- the validity period,
- the **SHA-256 fingerprint**.

- **Cancel** is the safe choice if you don't know why this is happening.
- **Trust this certificate** remembers exactly this certificate for exactly this account, for each of the account's servers that presents it. Franko then tests the connection again. Only do this if you have compared the fingerprint with a trustworthy source, such as the details from your administrator.

If a certificate you trusted this way changes later, Franko asks again. You can remove trusted certificates under **Settings → Accounts → ** your account ** → Server → Vertrauenswürdige Zertifikate**.

## Client certificates

If your server requires a certificate to sign in, you add it under **Server → Sign-in → Client certificate** as a PKCS#12 file (`.p12`, `.pfx`) or a PEM file. The file's password is stored in the keyring.
