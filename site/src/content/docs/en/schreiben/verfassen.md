---
title: Writing mail
description: New emails, replies and forwards in the compose window.
sidebar:
  order: 1
---

**Neu** (*New*) (Ctrl+N, macOS: Cmd+N) opens an empty compose window. You can have several of them open at the same time.

![Compose window with sender, recipient chips, formatting toolbar and spelling suggestions](../../../../assets/screens/franko-verfassen.png)

## The fields

**Von** (*From*). Choose the address you're writing from. Each sender address is an [identity](../identitaeten-und-signaturen/) and carries the color of its account. The account of the folder you're currently in is preselected.

**An, Cc, Bcc** (*To, Cc, Bcc*). Type a name or an address; Franko suggests your [contacts](../kontakte/) first, then addresses that have already appeared in your emails. Press **Enter**, **comma** or **Tab** to turn it into a chip. You remove a chip with its cross or with Backspace. Expand **Cc** and **Bcc** when you need them.

:::note
All suggestions stay on your computer. Contacts and seen addresses never leave it.
:::

**Betreff** (*Subject*) and **Text**. The editor has two modes, which you switch at the top:

- **Nur Text** (*Plain text*) – plain text without formatting.
- **Formatiert** (*Formatted*) – bold, italic, lists, links and quotes via a small toolbar or with [Markdown](../markdown/).

## Attachments

Click **Anhängen** (*Attach*) or drag files from your file manager into the window (dragging doesn't work under Wayland – use the button there). Attachments appear with name and size in a bar below the text; the cross removes one. File names with umlauts arrive unchanged. If the email is larger than your server accepts, Franko warns you before sending.

## Replying and forwarding

| Action | Shortcut | What happens |
| --- | --- | --- |
| **Antworten** (*Reply*) | Ctrl+R | To the sender (or the reply-to address), with the original as a quote |
| **Allen antworten** (*Reply all*) | Ctrl+Shift+R | Also to all recipients except yourself |
| **Weiterleiten** (*Forward*) | Ctrl+L | Original in the text below “Weitergeleitete Nachricht” (*Forwarded message*), with its attachments; with the **Im Text / Als Anhang** (*Inline / As attachment*) switch at the top of the window also as an attachment – then the original email stays unchanged |

When you reply, Franko automatically picks the identity the original email was sent to. Whether your text goes above or below the quote is set per identity.

## Before sending

Franko points out two common slip-ups:

- The **subject is empty**.
- The text says “Anhang”, “angehängt” or “attached”, but **no file is attached**.

The notes appear above the subject. **Trotzdem senden** (*Send anyway*) sends the email as it is; if you change something first, Franko checks again the next time you send. If there is no recipient or an address is invalid (its chip turns yellow), Franko doesn't send.

## Sending

**Senden** (*Send*) (Ctrl+Enter, macOS: Cmd+Enter) sends the email and puts a copy in **Gesendet** (*Sent*). Without a connection, it goes to the **Postausgang** (*Outbox*) and is sent automatically as soon as the server can be reached. Details in [Drafts and outbox](../entwuerfe-und-postausgang/).

If you like a moment to think it over: under **Einstellungen → Schreiben → Senden verzögern** (*Settings → Writing → Delay sending*) you can set a few seconds of waiting time during which you can still undo sending.

## Closing the window

If you close a compose window that already contains something, Franko asks: **Entwurf behalten** (*Keep draft*) stores the draft in the Drafts folder, **Verwerfen** (*Discard*) deletes it, **Weiter schreiben** (*Keep writing*) leaves the window open. An empty window closes without asking. Esc is the same as closing.

## Signing and encrypting

With the **Signieren** (*Sign*) and **Verschlüsseln** (*Encrypt*) switches in the header you protect the email with S/MIME or OpenPGP. More in [Encryption and signatures](../../sicherheit/verschluesselung/).
