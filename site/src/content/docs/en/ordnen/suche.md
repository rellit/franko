---
title: Search
description: Find emails—in the current folder, the account or everywhere, with filters and search operators.
sidebar:
  order: 4
---

The search field sits on the right of the action bar. **Ctrl+F** (macOS: **Cmd+F**) jumps into it; **Esc** ends the search and takes you back to the previous view.

## Where Franko searches

Next to the search field you choose the scope: **Dieser Ordner** (*This folder*), **Dieses Konto** (*This account*) or **Alle Konten** (*All accounts*). In a role such as Sent, “Dieser Ordner” searches all assigned folders.

Franko first searches its local storage—that's instant. Emails whose content hasn't been downloaded yet are also searched on the server. These results appear a little later and are marked as such.

:::note
Encrypted emails are not added to the search index, so their content never sits unencrypted on your disk. You can still find them by sender and subject.
:::

## What you can type

Just words: Franko finds emails that contain all of the words—in the sender, recipients, subject or body. Upper and lower case don't matter. Words in quotation marks are searched for as an exact phrase.

To narrow things down, there are search operators:

| Input | Finds |
| --- | --- |
| `from:anna` | Emails from senders whose name or address contains “anna” |
| `to:team@example.com` | Emails to this address (including Cc) |
| `subject:invoice` | “invoice” in the subject |
| `has:attachment` | Emails with attachments |
| `is:unread` | Unread emails |

You can combine them freely: `from:anna subject:"Quote 2027" has:attachment`.

## Filters

Below the search field you can narrow the results further with chips: **Ungelesen** (*Unread*), **Markiert** (*Flagged*), **Mit Anhang** (*With attachment*), **Zeitraum** (*Date range*) and **Konto** (*Account*).

You work with the results like with any other list: select, move, archive, open.
