---
title: Managing keys
description: Set up your own OpenPGP keys and S/MIME certificates, and import and verify other people's keys.
sidebar:
  order: 3
---

You'll find all keys and certificates in one place: **Settings → Keys & Certificates**. At the top, **YOUR KEYS** lists your keys with a private part; below, **KEYS OF OTHERS** lists the keys of the people you write with, and **OFFERED KEYS** lists keys that came with emails and are still waiting for your yes. Each card shows name and address, the method, the fingerprint, the algorithm and how long the key is valid – **Expires soon** and **Expired** appear in a warning colour.

## Your own OpenPGP key

- **Create a new one:** choose an identity in the list, then **Create key**. Franko creates a modern key (Ed25519/Cv25519) for that identity's address.
- **Import:** **Import …** and choose a key file (for example exported from GnuPG with `gpg --export-secret-keys --armor`). If the file is protected by a passphrase, Franko asks for it.

Give your **public** key to people who want to write to you encrypted: **Export public key** saves it as an `.asc` file, **Attach to email** opens a new email with the key attached.

Usually you don't even need that: Franko sends your public key along with every email, invisibly in the email header (Autocrypt), and as an attachment too if you like. You set this in the [identity](../../schreiben/identitaeten-und-signaturen/).

## Your own S/MIME certificate

You get S/MIME certificates from a certificate authority or your IT department, usually as a PKCS#12 file (`.p12` or `.pfx`) with a password. Choose **Import …**, the file, and enter the password. A PEM file that contains both the certificate and an unprotected private key works too.

Your own S/MIME keys must be RSA keys. **Export certificate** saves your certificate without the private key, for example for colleagues.

## Where private keys are kept

Private keys are kept in Franko's data folder, always protected by a passphrase. Franko stores that passphrase in your system's keyring and unlocks the key with it by itself.

If there is no keyring, the page shows a **Passphrase** field: Franko protects new own keys with it and asks for it as soon as you read an encrypted email or send a signed one.

:::caution[Backup]
Without your private key you can never read emails encrypted to you again. Keep a backup in a safe place: **Export with private key**, choose a passphrase for the backup, **Export**. You need that passphrase to restore the key.
:::

## Other people's keys

Franko collects the keys of the people you write with in several ways:

- **From signed emails:** Franko keeps S/MIME certificates contained in a valid signature.
- **Sent along with emails:** Many mail programs send their OpenPGP key invisibly in the email header (Autocrypt) or attach it. Franko remembers it as an offer when you open the email – see [Keys sent along](#keys-sent-along).
- **Web Key Directory (WKD):** While composing, **Find keys (WKD)** looks the key up with the recipient's mail provider.
- **Manually:** **Import …** and choose a key file, for example a key someone sent you as an attachment.

## Keys sent along

Franko does not take a key that came with an email without asking – otherwise anyone sending an email under someone else's name could slip in a key of their own. Instead, a bar above the email says "‹Name› sent their OpenPGP key along." with the fingerprint and two buttons:

- **Accept key** – from now on Franko encrypts to this key and checks signatures with it; the seal turns green.
- **Don't accept** – the bar disappears, and the same key is not offered again. Right afterwards, **Undo** brings the offer back.

Until you accept it, the seal of an email signed with it shows yellow, and the details say "Key not accepted". All open offers are also listed on this page under **OFFERED KEYS**, with origin, date and the same buttons, and in the compose window as soon as you want to write to such a recipient encrypted.

Franko finds keys sent along

- in the email header (Autocrypt),
- as an attached key file (`.asc` or `application/pgp-keys`) if it matches the sender address,
- in encrypted emails to several recipients: these often contain the keys of the other recipients (Autocrypt gossip), so everybody can reply to everybody encrypted. Franko only reads them from emails with a valid signature.

How Franko handles them is set on this page under **Keys from emails**:

| Choice | Effect |
| --- | --- |
| *Ask* (default) | As above: an offer with a bar in the email header |
| *Accept automatically* | The first key for each address counts right away ("Trust on first use"). A **different** key for a known address is still only offered |
| *Never* | Franko neither accepts keys from emails nor remembers offers |

A new version of a key you already have – for example with an extended expiry date or a revocation – is merged without asking. If someone sends a **different** key than the known one, the bar says so explicitly ("… sent a different OpenPGP key than the one known so far"). Better compare the fingerprint before you accept it.

When accepting or importing other people's keys, Franko removes third-party certifications and photos. It rejects very large keys (over 256 KB, over 32 KB in the email header). Keys Franko already knew before this version still count as accepted.

## Trust

**OpenPGP:** Franko remembers the first key you accept, import or find via WKD for an address ("Trust on first use"). If it changes later, the seal shows yellow until you choose **Accept new key**. If you want to be completely sure, compare the **Fingerprint** with the other person, for example by phone, and click **Mark as verified** – here or in the seal details. **Withdraw verification** undoes it.

**S/MIME:** Franko checks certificates against your system's certificate authorities. You can accept certificates without a recognised authority, for example from your own company, with **Trust certificate**; **Stop trusting** undoes it. Franko does not query revocation lists (CRL) or OCSP.

## Deleting keys

**Delete** asks for confirmation on the card, because it cannot be undone; only **Delete permanently** removes the key. For your own key, Franko also deletes its passphrase from the keyring – back it up first if you still want to read emails encrypted to you.

:::note
Franko version 1 does not support smart cards and hardware tokens (e.g. YubiKey), nor a connection to GnuPG.
:::
