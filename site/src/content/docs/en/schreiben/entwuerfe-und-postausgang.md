---
title: Drafts and outbox
description: How Franko saves drafts and reliably sends mail, even without a connection.
sidebar:
  order: 5
---

## Drafts

Franko continuously saves what you write on your computer – a crash or power cut costs you a few seconds of text at most. When you close the window, and at regular intervals, Franko also stores the draft on the server, in the default destination of the [**Entwürfe**](../../ordnen/sonderordner/) (*Drafts*) role. That way you'll find it on your other devices too.

- **Resume a draft:** Open the **Entwürfe** role and double-click the draft. It opens in the compose window; when you send it, Franko removes the copy on the server.
- **Discard a draft:** Close the compose window and choose **Verwerfen** (*Discard*), or delete the draft in the **Entwürfe** role.
- **After a crash** Franko reopens every compose window that was still open the next time it starts – with text and attachments.

If an account has no Drafts role, the draft stays on your computer only and reopens the next time Franko starts.

## Sent

After sending, Franko puts a copy in the default destination of the **Gesendet** (*Sent*) role. Some servers (at large providers, for example) do that themselves – then you'd have every email twice. In that case, turn the copy off: **Einstellungen → Konten →** your account **→ Kopie in Gesendet ablegen** (*Settings → Accounts → … → Save copy in Sent*).

## Outbox

If Franko can't send an email right away – because you're offline or the server isn't responding – it goes to the **Postausgang** (*Outbox*). The Outbox shows up in the folder tree as soon as it contains something. Franko tries again automatically as soon as there is a connection. Each email is sent exactly once.

Until the next connection, Franko first waits half a minute, then longer and longer, ten minutes at most. As soon as the account is back online, Franko tries right away.

If sending fails for good (for instance because the server rejects the email), Franko marks it in the **Postausgang** with the server's error message. Click **Postausgang** in the folder tree; each email there has three buttons:

- **Jetzt senden** (*Send now*) tries again right away.
- **Bearbeiten** (*Edit*) brings the email back into the compose window – to correct it and send it again.
- **Löschen** (*Delete*) discards it (after asking).

:::note
If the connection drops at exactly the moment the server accepts the email, Franko can't know whether it arrived. Rather than possibly sending it twice, Franko leaves it in the outbox with the note “Versand unterbrochen” (*Sending interrupted*). The same applies if Franko was closed while sending. Check Sent or with the recipient whether it is there, and if needed send it with **Jetzt senden**.
:::

## Delay sending

Under **Einstellungen → Schreiben → Senden verzögern** (*Settings → Writing → Delay sending*) you can set a waiting time of a few seconds. During that time Franko shows “Mail wird gesendet – **Rückgängig**” (*Sending mail – Undo*) at the bottom. One click brings the email back into the compose window. You can choose 5, 10, 20 or 30 seconds; the delay is off by default.
