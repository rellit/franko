---
title: Encryption and signatures
description: Read and send signed and encrypted mail with S/MIME and OpenPGP.
sidebar:
  order: 2
---

Franko supports the two common methods for end-to-end email security: **S/MIME** (common in companies and public authorities, with certificates from certificate authorities) and **OpenPGP** (common among individuals and in open-source projects, with keys you create yourself).

- A **signature** proves that the email comes from the sender and was not changed on the way.
- **Encryption** makes sure only the recipients can read the email – not even your mail provider.

For both you need a key or certificate of your own, see [Managing keys](../schluessel-verwalten/).

## Reading signed email

Franko checks signatures automatically and shows the result as a seal in the email header:

| Seal | Meaning |
| --- | --- |
| Green – **Valid signature** | The email is unchanged and comes from the owner of a key you trust |
| Yellow – **Valid, key unknown or new** | The email is unchanged, but Franko does not know the key yet, the key has changed, the certificate is not from a trusted authority, or the sender address does not match it. Compare the fingerprint if it matters |
| Yellow – **Cannot verify – key missing** | Franko does not have the sender's public key |
| Yellow – **Cannot verify** | Franko does not support the signature method |
| Red – **Invalid or modified** | The email was changed after signing or the signature is broken. Franko still shows the content, with a red warning above it. Be careful |

Clicking the seal opens the details: who signed, the **Fingerprint** (OpenPGP) or the SHA-256 fingerprint of the certificate (S/MIME), when it was signed, for S/MIME the holder, issuer and validity, plus notes such as "seen for the first time" or "expires soon". The details also hold these buttons:

- **Mark as verified** (OpenPGP) – after you have compared the fingerprint with the sender; **Withdraw verification** undoes it,
- **Accept new key** – when a sender really has a new key,
- **Trust certificate** (S/MIME) – for certificates without a recognised certificate authority, for example from your own company; **Stop trusting** undoes it.

## Reading encrypted email

If an email is encrypted to you and your key is available, Franko decrypts it when you open it. A **lock** in the email header shows this; the details name the key used to decrypt it. Franko does not store the decrypted content – it stays in memory while the email is open. That's why search won't find words from encrypted emails, and the message list shows "Encrypted email" instead of a preview.

If your private key is locked (its passphrase is not in the keyring), Franko shows a passphrase field instead of the content. Enter it and choose **Unlock**. With **Remember passphrase in the keyring**, Franko won't ask next time. In the conversation view, open a locked email in its own window to unlock it.

If the email is not encrypted to any of your keys, Franko tells you – then only its actual recipients can read it.

Franko can also read emails with an OpenPGP block in the middle of the text (`-----BEGIN PGP MESSAGE-----`).

## Sending signed and encrypted email

The compose window has two toggles: **Sign** and **Encrypt**. Next to them is the method of the identity (OpenPGP or S/MIME).

- **Sign** works if your identity has a key of its own. Whether new emails are signed by default is set in the [identity](../../schreiben/identitaeten-und-signaturen/).
- **Encrypt** only works if Franko has a key for **every** recipient – and for you, so you can still read the email later. Recipients with a key show a lock in their chip; if one is missing, that chip is highlighted. A notice below offers **Find keys (WKD)**, which looks the key up with the recipient's mail provider (Web Key Directory), or **Sign only**.
- If keys are available for every recipient, Franko suggests encrypting by itself: **Encrypt** or **Not now**.
- When you reply to or forward an encrypted email, **Encrypt** is already on.

If **Encrypt** is on and a key is missing, Franko does not send – never unencrypted. If your signing key is locked, the compose window asks for its passphrase (**Unlock**) and sends afterwards.

The copy in **Sent** is encrypted too – with your own key, so you can still read it later.

Drafts of encrypted emails and replies to encrypted emails are only stored encrypted, to your own key – including in the **Drafts** folder on the server. Other mail programs see an encrypted email to you there.

:::note[What is not encrypted]
Subject, sender, recipients and date stay readable with both methods, because mail servers need them for delivery. So don't put anything confidential in the subject.

Bcc recipients get the same encrypted email as everybody else. Looking closely, anyone can see the key IDs of all recipients in it – including those of Bcc recipients. If Bcc recipients really must stay hidden, send them the email separately.
:::
