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

With the setting **Automatic** in the **Sign-in** field of the setup wizard, Franko picks the most secure method your server offers, in this order: SCRAM-SHA-256-PLUS, SCRAM-SHA-256, SCRAM-SHA-1-PLUS, SCRAM-SHA-1, PLAIN, LOGIN. If the server refuses the binding to the TLS connection that the "-PLUS" stands for, Franko signs in once more using the same SCRAM method without "-PLUS". With **Change servers …** on the account page (**Settings**, under **ACCOUNTS** click **Account** below the account) you can set a fixed method in the **Sign-in** field if a server causes trouble.

| Method | In brief |
| --- | --- |
| **SCRAM** (SHA-256, SHA-1, each also as "-PLUS") | Your password is never sent, only proof that you know it. Preferred |
| **Password** (PLAIN, LOGIN) | Your password is sent over the encrypted connection. The usual case |
| **CRAM-MD5** | Old method for older servers; only used if you explicitly select it |
| **OAuth2** (OAUTHBEARER, XOAUTH2) | You sign in in your browser; Franko only receives an access token |
| **Client certificate** (EXTERNAL) | Sign-in with a certificate alone, e.g. in companies |

Franko version 1 does not support Kerberos (GSSAPI).

### OAuth2 with your own registration

For OAuth2, every mail program has to be registered with the provider. Franko does not ship a built-in one yet. If you choose **OAuth2 (sign in with browser)** under **Sign-in**, you enter the provider's addresses and your own client ID in the **SIGN IN WITH BROWSER (OAUTH2)** section and sign in with **Sign in with browser**; the steps are under [Setting up an account](../../erste-schritte/konto-einrichten/#browser-sign-in-oauth2). Franko uses the authorization code flow with PKCE: the browser sends the answer to an address on your own computer (`http://127.0.0.1:…`). The authorization page and token address must start with `https://`. An [app password](../../erste-schritte/konto-einrichten/#app-passwords) is often the simpler option.

## Where passwords are stored

Franko stores passwords and access tokens only in your system's keyring:

- **Windows:** Credential Manager
- **macOS:** Keychain
- **Linux:** Secret Service (GNOME Keyring, KWallet)

The entries are named `franko: <account name> (IMAP)` and `franko: <account name> (SMTP)`, for client certificates `franko: <account name> (IMAP, Zertifikat)`, and for OAuth2 `franko: <account name> (OAuth2)`, `(OAuth2, Zugang)` and, if needed, `(OAuth2, Client-Secret)`. These names are the same in every language.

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

If a certificate you trusted this way changes later, Franko asks again. You remove trusted certificates with **Change servers …** on the account page: below each server they are listed under **Trusted certificates**, each with **Remove**.

## Client certificates

If your server requires a certificate to sign in, check **Use client certificate** for that server in the wizard:

- **Certificate (PKCS#12 or PEM):** path to the file (`.p12`, `.pfx`, `.pem`, `.crt`), via **Choose file …** or typed in.
- **Key file (PEM only, if separate):** only if the private key is in a file of its own.
- **Passphrase:** the file's password; empty if it is not protected.

If the file is protected, Franko remembers its path and stores the passphrase in the keyring. If the key is **unprotected**, Franko does not keep it that way: it creates a copy protected with a random passphrase in its data folder under `client-certs` (readable only by you) and stores that passphrase in the keyring. You can delete the original file afterwards.

With the sign-in **Automatic** or a password method, Franko presents the certificate when connecting and also signs in with your password. If you choose **Client certificate (EXTERNAL)** under **Sign-in**, the certificate alone is enough; you then don't need a password.
