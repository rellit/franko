---
title: Encryption and signatures
description: Read and send signed and encrypted mail with S/MIME and OpenPGP.
sidebar:
  order: 2
---

Franko supports the two common methods for end-to-end security in email: **S/MIME** (common in companies and public authorities, with certificates from certificate authorities) and **OpenPGP** (common among private users and in open-source projects, with keys you generate yourself).

- A **signature** proves that the mail comes from the sender and wasn't changed on the way.
- **Encryption** makes sure that only the recipients can read the mail – not even your mail provider can.

For both you need a key or certificate of your own; see [Managing keys](../schluessel-verwalten/).

## Reading signed mail

Franko checks signatures automatically and shows the result as a seal in the message header:

| Seal | Meaning |
| --- | --- |
| Green – **Signatur gültig** (*Signature valid*) | The mail is unchanged and comes from the owner of the key, whom you trust |
| Yellow – **Gültig, Schlüssel unbekannt oder neu** (*Valid, key unknown or new*) | The mail is unchanged, but Franko doesn't know the key yet, or the key has changed. Compare the fingerprint if it matters |
| Red – **Ungültig oder verändert** (*Invalid or modified*) | The mail was changed after it was signed, or the signature is broken. Be careful |

Clicking the seal shows the certificate or the key's fingerprint.

## Reading encrypted mail

If a mail is encrypted to you and your key is available, Franko decrypts it when you open it. A **lock** in the message header indicates this. Franko doesn't store the decrypted content – which is why search doesn't find words from encrypted mail.

Franko can also read mail with an OpenPGP block in the middle of the text (`-----BEGIN PGP MESSAGE-----`).

## Sending signed and encrypted mail

The compose window has two toggles: **Signieren** (*Sign*) and **Verschlüsseln** (*Encrypt*).

- **Signieren** always works if a key of your own is set up for your identity. Whether mail is signed by default is set in the [identity](../../schreiben/identitaeten-und-signaturen/).
- **Verschlüsseln** only works if Franko knows a key for **all** recipients. If one is missing, that recipient's chip is highlighted. Franko then offers to search the internet for the key (Web Key Directory) or to **only sign** the mail.
- If keys are available for all recipients, Franko suggests encryption on its own.

When **Verschlüsseln** is on, Franko never sends the mail unencrypted.

Franko also encrypts the copy in **Gesendet** (*Sent*) with your own key, so that you can still read it later.

:::note[What is not encrypted]
With both methods, the subject, sender, recipients and date stay readable, because mail servers need them for delivery. So don't put anything confidential in the subject.
:::
