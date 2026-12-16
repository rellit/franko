---
title: Special folders
description: Inbox, Sent, Drafts, Archive, Spam and Trash—even if your server has several folders for them.
sidebar:
  order: 1
---

Every mailbox has folders with a special job: sent mail, drafts, archive, spam, trash. Unfortunately their names differ from server to server and from mail program to mail program, and there are often several of them—for example `Sent` from one program and `Gesendet` from another. Franko solves this with **roles**.

## What a role is

A role is an entry in the folder tree, e.g. **Gesendet** (*Sent*). Behind it there can be **any number of folders** on the server:

- **Reading:** The role shows the emails of **all** assigned folders together.
- **Writing:** Everything that goes into the role—a sent email, a draft, a click on **Archiv** (*Archive*) or **Spam**—ends up in the **Standardziel** (*Default destination*). That is exactly one of the assigned folders.

An example: your **Gesendet** role has `Sent` and `Gesendet` assigned, and `Sent` is the default destination. In the list you see sent emails from both folders; Franko puts newly sent emails in `Sent`. A small label in the list (or the **Ordner** (*Folder*) column) shows which folder an email comes from.

| Role | Typical folders on the server |
| --- | --- |
| **Posteingang** (*Inbox*) | INBOX (always exactly this one) |
| **Entwürfe** (*Drafts*) | Drafts, Entwürfe |
| **Gesendet** | Sent, Gesendet, Sent Items, Gesendete Objekte |
| **Archiv** | Archive, Archiv |
| **Spam** | Junk, Spam, Junk-E-Mail |
| **Papierkorb** (*Trash*) | Trash, Papierkorb, Deleted Items, Gelöschte Elemente |

An email is always in exactly one real folder. If you move an email **out of** a role, it leaves its actual folder. If you delete permanently in the trash, the email is deleted in the folder where it actually is.

## Automatic assignment

When you set up an account, Franko assigns folders:

1. **What the server says:** Many servers mark their special folders. These folders are assigned, and the first one becomes the default destination.
2. **What the name reveals:** Franko also suggests folders with typical names (see the table; several languages are recognized). Suggestions never become the default destination on their own and only take effect once you tick them.

## Changing the assignment

Open **Einstellungen → Sonderordner** (*Settings → Special folders*) (or right-click an account → **Sonderordner …**) and choose the account.

![The Sonderordner (special folders) settings page with checkboxes and default destination](../../../../assets/screens/franko-sonderordner.png)

For each role you see all eligible folders, each with its origin: “Server” or “Vorschlag” (*Suggestion*).

- **Checkbox ticked** = the folder belongs to the role, and its emails are shown.
- **Radio button** = this folder is the default destination.
- **Ordner hinzufügen** (*Add folder*) lets you assign any other folder.

Folders assigned to a role aren't shown a second time in the regular folder tree, so nothing appears twice. You can turn this off on the same settings page.

### Setting it on the server too

If your server supports it, the page offers the option **Standardziele auch am Server markieren** (*Also mark default destinations on the server*). Franko then marks the chosen folders as special folders on the server. **Caution:** This also changes the behavior of your other mail programs (e.g. on your phone) that read these markers. That's why the option is off by default.

## The unified inbox

At the very top of the folder tree is **Gemeinsam** (*Unified*) with the **Posteingang** of all accounts. Each row has its account's color stripe on the left. Actions always take effect in the right account: a click on **Spam** moves each email to the Spam folder of **its own** account.

You choose which roles besides the inbox appear under **Gemeinsam** (e.g. Sent or Drafts of all accounts) under **Einstellungen → Sonderordner → Gemeinsame Ansicht** (*Settings → Special folders → Unified view*).

## Managing folders

Right-clicking a folder offers: **Neuer Unterordner** (*New subfolder*), **Umbenennen** (*Rename*), **Löschen** (*Delete*), **Abonnieren** (*Subscribe*) or **Abbestellen** (*Unsubscribe*), **Alle als gelesen markieren** (*Mark all as read*) and, for Spam and Trash, **Leeren** (*Empty*). You rearrange folders by dragging and dropping them in the tree. To show unsubscribed folders, right-click the account → **Alle Ordner anzeigen** (*Show all folders*).
