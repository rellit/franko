---
title: Identities and signatures
description: Several sender addresses per account, with matching signatures.
sidebar:
  order: 3
---

## Identities

An **identity** is a sender address with a name. Every account has at least one. If you write from an account with several addresses – say `info@` and `firstname@` – create an identity for each one: in **Settings**, under **ACCOUNTS** on the left, click **Account** below the account, then **Add identity** in the **Identities** section. The new identity takes its name and signatures from the first one. **Remove** deletes an identity without asking; **Undo** brings it back.

| Field | Meaning |
| --- | --- |
| **Name** | How you appear to the recipient |
| **Address** | The sender address |
| **Reply-to** | Optional: the address replies should go to |
| **Signature for new emails** | A signature from your list, or **None** |
| **Signature for replies and forwards** | Likewise; often a shorter one |
| **Reply above / below the quote** | Where your text goes when you reply |
| **Editor mode** | Starts new emails in **Plain text** or **Formatted** |
| **Spelling** | Default language for the spell checker; **Same as system** uses the system language |
| **Encryption** | Method (**OpenPGP** or **S/MIME**) and **Sign new emails by default** |
| **Send my key along (Autocrypt)** | Puts your public OpenPGP key invisibly into the header of every email, so others can write to you encrypted (default: on) |
| **Prefer encryption** | Tells others via Autocrypt that you'd like encrypted email. If all recipients want the same, Franko turns **Encrypt** on by itself |
| **Encrypt when possible** | Turns **Encrypt** on as soon as keys are available for every recipient |
| **Attach public key** | Also attaches your public key as a file `OpenPGP_0x….asc`, for recipients whose program doesn't know Autocrypt |

The four OpenPGP switches take effect as soon as there is an own OpenPGP key for the identity's address – even if the identity signs with S/MIME. How Franko handles keys that others send along is described under [Managing keys](../../sicherheit/schluessel-verwalten/#keys-sent-along).

When you reply, Franko automatically picks the identity the email was addressed to.

:::caution
Many servers only accept sender addresses that belong to your account. If you enter someone else's address, sending may fail or the email may end up in the recipient's spam folder.
:::

## Signatures

You manage signatures in one place under **Settings → Signatures**, as a list with names such as “Work long”, “Work short”, “Personal”. Each signature can be **Plain text** or **Formatted**.

You edit a **formatted** signature in the same editor as an email: with bold, italic, underline, links and images, such as a company logo. A small formatting toolbar with **Insert image** sits above the signature; you set an image's size as in an email, with the handle or with **Small**, **Medium**, **Large** and **Original**. Images from the clipboard work too. Franko keeps the images in the `signatures` folder next to the settings file.

![The Signatures settings page with the signature “Personal” open and the separator line option](../../../../assets/screens/en/franko-signaturen-light.png)

In your identities you decide which signature is inserted into new emails and which into replies.

In the compose window you can switch the signature at any time with the selector at the bottom. If you change the sender identity, Franko swaps the signature along with it – unless you have changed it by hand or picked another one at the bottom yourself. In replies the signature sits above the quote when you reply above the quote, otherwise below it.

In emails in **Formatted** mode, the signature appears with its formatting and images; the images are embedded, not attached. In emails in **Plain text** mode, its plain text version appears – without images.

**Separator line**: If you like, Franko puts the usual separator line `-- ` in front of the signature. Many mail programs use it to recognize the signature and hide it when replying. You can set this under **Settings → Signatures**.

:::note
If you switch a formatted signature to **Plain text**, only its text remains; formatting and images are dropped.
:::
