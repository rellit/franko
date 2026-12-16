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

In the folder tree each role of an account appears exactly once, always in the same order: Inbox, Drafts, Sent, Archive, Spam, Trash—roles without a folder are left out. If a role has several folders, a **layers icon** next to its name shows it. The unread count of a role is the sum of all its folders.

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

One exception: if your server doesn't mark a role at all and **exactly one** folder matches its name, Franko uses that folder right away—otherwise you wouldn't have a Sent role at all, for example. If several match, the role stays empty until you tick a folder on the **Sonderordner** page and choose a destination.

## Changing the assignment

In **Einstellungen** (*Settings*), open **Sonderordner** (*Special folders*) under the account in the **KONTEN** (*Accounts*) section on the left—or right-click the account in the folder tree → **Sonderordner …**.

![The Sonderordner (special folders) settings page with checkboxes and default destination](../../../../assets/screens/franko-sonderordner.png)

For each role you see all eligible folders, each with its **Herkunft** (*origin*): for example “\Sent vom Server” (*from the server*—the server marks it), “Namensvorschlag” (*name suggestion*) or “Von dir zugeordnet” (*assigned by you*).

- **Checkbox ticked** = the folder belongs to the role, and its emails are shown.
- **Radio button (Ziel)** (*destination*) = this folder is the default destination. Only ticked folders can be chosen.
- With **Weiteren Ordner einer Rolle zuordnen** (*Assign another folder to a role*) you pick a role and any folder, then click **Zuordnen** (*Assign*).

Changes take effect immediately. Folders assigned to a role aren't shown a second time in the regular folder tree, so nothing appears twice. To turn this off, untick **Zugeordnete Ordner im Ordnerbaum nicht noch einmal zeigen** (*Don't show assigned folders again in the folder tree*).

### Setting it on the server too

The page offers the option **Standardziele auch am Server markieren** (*Also mark default destinations on the server*). Franko then marks the chosen default destinations as special folders on the server—including destinations you change later. **Caution:** This also changes the behavior of your other mail programs (e.g. on your phone) that read these markers. That's why the option is off by default.

Your server has to be able to set special folders after the fact (the METADATA extension). If it can't, the option is greyed out with the note “Dein Server unterstützt das nicht.” (*Your server doesn't support this.*). Until Franko has connected once, it doesn't know yet.

## The unified inbox

At the very top of the folder tree is **Gemeinsam** (*Unified*) with the **Posteingang** of all accounts. Each row has its account's color stripe on the left. Actions always take effect in the right account: a click on **Spam** moves each email to the Spam folder of **its own** account.

You choose which roles besides the inbox appear under **Gemeinsam** on the **Sonderordner** page (of any account) in the **Gemeinsame Ansicht** (*Unified view*) section. Initially these are **Gesendet** (*Sent*) and **Entwürfe** (*Drafts*). A unified role shows all folders of that role from all accounts together, sorted by date.

## Managing folders

Right-clicking a folder offers: **Neuer Unterordner …** (*New subfolder*), **Umbenennen …** (*Rename*), **Ordner löschen …** (*Delete folder*), **Abonnieren** (*Subscribe*) or **Abbestellen** (*Unsubscribe*), **Alle als gelesen markieren** (*Mark all as read*) and, for Spam and Trash, **Leeren …** (*Empty*). You type the name right in the menu; deleting and emptying ask first. You rearrange folders by dragging and dropping them in the tree. To show unsubscribed folders, right-click the account → **Alle Ordner anzeigen** (*Show all folders*); a check mark shows the option is on, and a second click hides them again.
