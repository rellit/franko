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
| Yellow – **Valid, key unknown or new** | The email is unchanged, but Franko does not know the key yet, the key came with an email and is not accepted yet, the key has changed, the certificate is not from a trusted authority, or the sender address does not match it. Compare the fingerprint if it matters |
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

Franko does not open OpenPGP messages that unpack to more than 256 MB. This protects you from crafted emails meant to fill up the memory.

## Sending signed and encrypted email

The compose window has two toggles: **Sign** and **Encrypt**. Next to them is the method of the identity (OpenPGP or S/MIME).

- **Sign** works if your identity has a key of its own. Whether new emails are signed by default is set in the [identity](../../schreiben/identitaeten-und-signaturen/).
- **Encrypt** only works if Franko has a key for **every** recipient – and for you, so you can still read the email later. Recipients with a key show a lock in their chip; if one is missing, that chip is highlighted. With **Search automatically**, Franko asks the [key directories](../schluessel-verwalten/#key-directories) for such recipients as soon as you type them; a key found counts right away, and the lock appears. A notice below offers **Find keys**, which asks every chosen directory again, or **Sign only**. If such a recipient has sent their key along before, it says "‹Name› sent a key: ‹fingerprint›" with **Accept key** (see [Keys sent along](../schluessel-verwalten/#keys-sent-along)).
- If keys are available for every recipient, Franko suggests encrypting by itself: **Encrypt** or **Not now**.
- With **Encrypt when possible** in the identity, Franko turns **Encrypt** on by itself as soon as keys are available for every recipient. The same happens if you chose **Prefer encryption** and all recipients also ask for encrypted email via Autocrypt. If you turn **Encrypt** off by hand, it stays off for that email.
- When you reply to or forward an encrypted email, **Encrypt** is already on.

If **Encrypt** is on and a key is missing, Franko does not send – never unencrypted. If your signing key is locked, the compose window asks for its passphrase (**Unlock**) and sends afterwards.

The copy in **Sent** is encrypted too – with your own key, so you can still read it later.

With OpenPGP, Franko sends your public key along so others can reply to you encrypted; you set this in the [identity](../../schreiben/identitaeten-und-signaturen/). Signed emails also carry the header `OpenPGP:` with your key's fingerprint. When you encrypt to several recipients, Franko puts their keys into the encrypted part as well (Autocrypt gossip), so everybody can reply to everybody encrypted.

## Encrypting the subject

With **Encrypt subject** (on by default, under **Settings → Keys & Certificates**), the real subject of an encrypted email is only in the encrypted part; on the outside it shows "[...]". Franko and other current mail programs show the real subject when you open the email. This applies to OpenPGP and S/MIME.

In the message list such emails show "[...]" – in **Sent**, in the outbox and for drafts on the server too – because Franko does not store decrypted content. You see the real subject as soon as you open the email.

Drafts of encrypted emails and replies to encrypted emails are only stored encrypted, to your own key – including in the **Drafts** folder on the server. Other mail programs see an encrypted email to you there.

:::note[What is not encrypted]
Sender, recipients and date stay readable with both methods, because mail servers need them for delivery. Franko only hides the subject while **Encrypt subject** is on; signed but unencrypted emails always show it.

Bcc recipients get the same encrypted email as everybody else. Looking closely, anyone can see the key IDs of all recipients in it – including those of Bcc recipients. If Bcc recipients really must stay hidden, send them the email separately.
:::
