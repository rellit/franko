---
title: Search
description: Find emails—in the current folder, the account or everywhere, with filters and search operators.
sidebar:
  order: 4
---

The search field sits on the right of the action bar. **Ctrl+F** (macOS: **Cmd+F**) jumps into it. As soon as you type, the list shows the **Suchergebnisse** (*search results*) instead of the folder—every letter narrows them down immediately.

**Esc** (or the **×** in the field) ends the search and takes you back to exactly where you were: the same folder, the same filters, the same selection, the same scroll position. If you pick another folder on the left instead, the search ends there.

## Where Franko searches

Next to the search field you choose the scope:

- **Dieser Ordner** (*This folder*) – the view you came from. In a role such as Sent or in the shared inbox, that means all assigned folders.
- **Dieses Konto** (*This account*) – all folders of the account. In the shared inbox, that is the account of the selected email, or the first account if nothing is selected.
- **Alle Konten** (*All accounts*) – all folders of all accounts.

Franko first searches its local storage—that's instant. New emails are added to the search index in the background shortly after they arrive.

Emails whose content hasn't been downloaded yet (for example, ones older than the account's prefetch period) are also searched on the server: after a short pause in typing, or immediately when you press **Enter**. Below the heading you then see “Server wird durchsucht …” (*searching the server*). Server results appear a little later and carry a small server icon. Without a connection, this part is skipped.

:::note
Encrypted emails are not added to the search index, so their content never sits unencrypted on your disk. You can still find them by sender and subject.
:::

## What you can type

Just words: Franko finds emails that contain all of the words—in the sender, recipients, subject or body. The beginning of a word is enough: `inv` finds “invoice” and “inventory”. Upper and lower case don't matter, and neither do accents: `cafe` finds “café”, and “ß” is the same as “ss”. “ue” is not “ü”, though.

Words in quotation marks are searched for as an exact phrase: `"size fits"`.

To narrow things down, there are search operators:

| Input | Finds |
| --- | --- |
| `from:anna` | Emails from senders where a word in the name or address starts with “anna” |
| `to:team@example.com` | Emails to this address (including Cc) |
| `subject:invoice` | “invoice” in the subject |
| `has:attachment` | Emails with attachments |
| `is:unread` | Unread emails |

You can combine them freely: `from:anna subject:"Quote 2027" has:attachment`. Anything Franko doesn't recognize as an operator—such as `foo:bar`—is simply searched as text; there is no error message.

The server compares a little more generously (it also finds words in the middle of other words), so it may find emails the local search leaves out.

## Filters

Above the results you can narrow them further with chips: **Ungelesen** (*Unread*), **Markiert** (*Flagged*), **Mit Anhang** (*With attachment*), **Zeitraum** (*Date range*: any time, last 7 days, last 30 days, last year) and—with several accounts—**Konto** (*Account*).

## Working with the results

Results are listed individually, not as conversations. Matching words are highlighted in the list (sender, subject) and in the preview (subject and text); in an email's HTML view, Franko doesn't highlight anything.

Otherwise you work with the results like with any other list: select, move, archive, open.
