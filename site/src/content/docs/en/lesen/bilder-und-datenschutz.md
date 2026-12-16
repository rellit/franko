---
title: Images and privacy
description: Why Franko blocks images from the internet and how you allow them.
sidebar:
  order: 3
---

Many HTML emails, newsletters in particular, load images from the internet. That's more than decoration: a tiny, invisible image with a personalized address tells the sender **that**, **when** and often **where** you opened the email. That's why Franko does **not** load such external content by default.

Images that are part of the email itself (such as a logo in the signature) are always shown—they give nothing away.

## Allowing images for an email

If an email contains external content, a bar appears above it saying “Externe Inhalte wurden blockiert.” (*External content was blocked.*) with three options:

- **Einmal laden** (*Load once*)—only for this email, right now.
- **Immer für diesen Absender** (*Always for this sender*)—automatically from now on for emails from this address.
- **Immer für diese Domain** (*Always for this domain*)—automatically from now on for all senders of this domain (e.g. all `@example.com` addresses).

You manage what you've allowed under **Einstellungen → Lesen → Freigegebene Absender** (*Settings → Reading → Allowed senders*); the cross next to an entry revokes it. Domains are listed there with a leading `@`.

## The default setting

Under **Einstellungen → Lesen → Externe Inhalte** (*Settings → Reading → External content*):

| Setting | Effect |
| --- | --- |
| **Nie automatisch** (*Never automatically*) (default) | Automatically only for senders and domains you've allowed via the bar; otherwise only via the bar |
| **Vertrauenswürdige Absender** (*Trusted senders*) | Also automatically for addresses you have written to yourself (Franko checks your Sent folders for this) |
| **Immer** (*Always*) | Automatically for all emails—except spam |

In **Spam**, Franko never loads content automatically, no matter what is set or allowed; the bar still works there.

A separate setting per account will come with account management; until then, the default setting applies to all accounts.

## What else Franko does for you

- External content is fetched without cookies, without telling the server where the request comes from (referrer) and without identifying the program (user agent)—with a time limit and at most 8 MB per item.
- Scripts, forms and embedded web pages in emails are never run.
- The actual target of a link appears in the status bar before you click.
