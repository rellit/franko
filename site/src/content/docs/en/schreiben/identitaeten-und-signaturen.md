---
title: Identities and signatures
description: Several sender addresses per account, with matching signatures.
sidebar:
  order: 3
---

## Identities

An **identity** is a sender address with a name. Every account has at least one. If you write from an account with several addresses – say `info@` and `firstname@` – create an identity for each one: **Einstellungen → Konten →** choose the account **→ Identitäten → Identität hinzufügen** (*Settings → Accounts → … → Identities → Add identity*).

| Field | Meaning |
| --- | --- |
| **Name** | How you appear to the recipient |
| **Adresse** (*Address*) | The sender address |
| **Antwort an** (*Reply to*) | Optional: the address replies should go to |
| **Signatur für neue Mails** (*Signature for new mail*) | A signature from your list, or **keine** (*none*) |
| **Signatur für Antworten und Weiterleitungen** (*Signature for replies and forwards*) | Likewise; often a shorter one |
| **Antwort über / unter dem Zitat** (*Reply above / below the quote*) | Where your text goes when you reply |
| **Editor-Modus** (*Editor mode*) | Starts new emails in **Nur Text** (*Plain text*) or **Formatiert** (*Formatted*) |
| **Rechtschreibung** (*Spelling*) | Default language for the spell checker |
| **Signieren / Verschlüsseln** (*Sign / Encrypt*) | Method (S/MIME or OpenPGP) and whether to sign by default |

When you reply, Franko automatically picks the identity the email was addressed to.

:::caution
Many servers only accept sender addresses that belong to your account. If you enter someone else's address, sending may fail or the email may end up in the recipient's spam folder.
:::

## Signatures

You manage signatures in one place under **Einstellungen → Signaturen** (*Settings → Signatures*), as a list with names such as “Work long”, “Work short”, “Personal”. Each signature can be **Nur Text** or **Formatiert**; the editor is the same one you use for writing emails.

In your identities you decide which signature is inserted into new emails and which into replies.

In the compose window you can switch the signature at any time with the selector at the bottom. If you change the sender identity, Franko swaps the signature along with it – unless you have changed it by hand.

**Trennzeile** (*Separator line*): If you like, Franko puts the usual separator line `-- ` in front of the signature. Many mail programs use it to recognize the signature and hide it when replying. You can set this under **Einstellungen → Signaturen**.

:::note
Images in signatures (a logo, for example) are planned for a later version.
:::
