---
title: Writing mail
description: New emails, replies and forwards in the compose window.
sidebar:
  order: 1
---

**New** (Ctrl+N, macOS: Cmd+N) opens an empty compose window. You can have several of them open at the same time.

![Compose window for a reply with sender, recipient chip, formatting toolbar, the signature above the quote and the signature picker at the bottom](../../../../assets/screens/en/franko-verfassen-light.png)

## The fields

**From**. Choose the address you're writing from. Each sender address is an [identity](../identitaeten-und-signaturen/) and carries the color of its account. The account of the folder you're currently in is preselected.

**To, Cc, Bcc**. Type a name or an address; Franko suggests your [contacts](../kontakte/) first, then addresses that have already appeared in your emails. Press **Enter**, **comma** or **Tab** to turn it into a chip. You remove a chip with its cross or with Backspace. Expand **Cc** and **Bcc** when you need them.

:::note
All suggestions stay on your computer. Contacts and seen addresses never leave it.
:::

**Subject** and **Text**. The editor has two modes, which you switch at the top:

- **Plain text** – plain text without formatting.
- **Formatted** – you write directly in the formatted view: bold, italic, underline, links, headings, lists, quotes and images in the text. All about it in [Writing formatted mail](../markdown/).

## Attachments

Click **Attach** or drag files from your file manager into the window (dragging doesn't work under Wayland – use the button there). In **Formatted** mode, dragged images (PNG, JPEG, GIF, WebP) go into the text instead of the attachments; images chosen with **Attach** stay attachments. Attachments appear with name and size in a bar below the text; the cross removes one. File names with umlauts arrive unchanged. If the email is larger than your server accepts, Franko warns you before sending.

## Replying and forwarding

| Action | Shortcut | What happens |
| --- | --- | --- |
| **Reply** | Ctrl+R | To the sender (or the reply-to address), with the original as a quote |
| **Reply all** | Ctrl+Shift+R | Also to all recipients except yourself |
| **Forward** | Ctrl+L | Original in the text below “Forwarded message”, with its attachments; with the **Inline / As attachment** switch at the top of the window also as an attachment – then the original email stays unchanged |

When you reply, Franko automatically picks the identity the original email was sent to. Whether your text goes above or below the quote is set per identity.

In **Formatted** mode, the quote depends on what the original email looked like:

- Replying to a **plain text email** gives you a normal quote you can trim and answer between the lines.
- For an **HTML email**, the original sits in the quote as a block you can't change – with tables, images and layout, just as you read it. You can delete the block as a whole but not write inside it. It goes out unchanged when you send; only scripts and styles that Franko doesn't run when reading either are dropped.

In **Plain text** mode every email is quoted as text.

## Before sending

Franko points out two common slip-ups:

- The **subject is empty**.
- The text says “Anhang”, “angehängt” or “attached”, but **no file is attached**.

The notes appear above the subject. **Send anyway** sends the email as it is; if you change something first, Franko checks again the next time you send. If there is no recipient or an address is invalid (its chip turns yellow), Franko doesn't send.

## Sending

**Send** (Ctrl+Enter, macOS: Cmd+Enter) sends the email and puts a copy in **Sent**. Without a connection, it goes to the **Outbox** and is sent automatically as soon as the server can be reached. Details in [Drafts and outbox](../entwuerfe-und-postausgang/).

If you like a moment to think it over: under **Settings → Writing → Delay sending** you can set a few seconds of waiting time during which you can still undo sending.

## Closing the window

If you close a compose window that already contains something, Franko asks: **Keep draft** stores the draft in the Drafts folder, **Discard** deletes it, **Keep writing** leaves the window open. An empty window closes without asking. Esc is the same as closing.

## Signing and encrypting

With the **Sign** and **Encrypt** switches in the header you protect the email with S/MIME or OpenPGP. More in [Encryption and signatures](../../sicherheit/verschluesselung/).
