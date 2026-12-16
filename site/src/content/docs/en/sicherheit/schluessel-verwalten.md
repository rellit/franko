---
title: Managing keys
description: Set up your own OpenPGP keys and S/MIME certificates, and import and verify other people's keys.
sidebar:
  order: 3
---

You'll find all keys and certificates in one place: **Einstellungen → Schlüssel & Zertifikate** (*Settings → Keys & certificates*).

## Your own OpenPGP key

- **Generate a new one:** **Schlüssel erzeugen** (*Generate key*), choose an identity, done. Franko generates a modern key for that identity's address.
- **Import one:** **Importieren** (*Import*) and choose a key file (e.g. exported from GnuPG with `gpg --export-secret-keys --armor`).

Give your **public** key to people who want to send you encrypted mail: **Öffentlichen Schlüssel exportieren** (*Export public key*) or **An Mail anhängen** (*Attach to email*).

## Your own S/MIME certificate

You get S/MIME certificates from a certificate authority or your IT department, usually as a PKCS#12 file (`.p12` or `.pfx`) with a password. Choose **Importieren**, select the file and enter the password.

## Where private keys are stored

Franko stores private keys in your system's keyring. Alternatively – for example if there is no keyring – they are stored in Franko's data folder, protected by a passphrase; Franko then asks for the passphrase when it needs it.

:::caution[Backup]
Without your private key, you can never read mail encrypted to you again. Keep a backup copy in a safe place: **Exportieren → Mit privatem Schlüssel** (*Export → With private key*).
:::

## Other people's keys

Franko collects the keys of the people you correspond with in several ways:

- **From signed mail:** Franko takes over S/MIME certificates and OpenPGP keys that come with a mail.
- **Autocrypt:** Many mail programs invisibly include their key in the mail header. Franko reads it from there.
- **Web Key Directory (WKD):** While you compose, Franko can look up the key at the recipient's mail provider.
- **Manually:** **Importieren** and choose a key file.

## Trust

**OpenPGP:** Franko remembers the first key it sees for an address ("trust on first use"). If that key changes later, the seal turns yellow. If you want to be completely sure, compare the **Fingerabdruck** (*Fingerprint*) with the other person, for example over the phone, and click **Als überprüft markieren** (*Mark as verified*).

**S/MIME:** Franko checks certificates against your system's certificate authorities. When a certificate is about to expire – your own or a recipient's – Franko lets you know.

:::note
Franko version 1 does not support smartcards and hardware tokens (e.g. YubiKey), nor integration with GnuPG.
:::
