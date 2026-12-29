---
title: Special folders
description: Inbox, Sent, Drafts, Archive, Spam and Trash—even if your server has several folders for them.
sidebar:
  order: 1
---

Every mailbox has folders with a special job: sent mail, drafts, archive, spam, trash. Unfortunately their names differ from server to server and from mail program to mail program, and there are often several of them—for example `Sent` from one program and `Gesendet` from another. Franko solves this with **roles**.

## What a role is

A role is an entry in the folder tree, e.g. **Sent**. Behind it there can be **any number of folders** on the server:

- **Reading:** The role shows the emails of **all** assigned folders together.
- **Writing:** Everything that goes into the role—a sent email, a draft, a click on **Archive** or **Spam**—ends up in the **Default destination**. That is exactly one of the assigned folders.

An example: your **Sent** role has `Sent` and `Gesendet` assigned, and `Sent` is the default destination. In the list you see sent emails from both folders; Franko puts newly sent emails in `Sent`. A small label in the list (or the **Folder** column) shows which folder an email comes from.

In the folder tree each role of an account appears exactly once, always in the same order: Inbox, Drafts, Sent, Archive, Spam, Trash—roles without a folder are left out. If a role has several folders, a **layers icon** next to its name shows it. The unread count of a role is the sum of all its folders.

| Role | Typical folders on the server |
| --- | --- |
| **Inbox** | INBOX (always exactly this one) |
| **Drafts** | Drafts, Entwürfe |
| **Sent** | Sent, Gesendet, Sent Items, Gesendete Objekte |
| **Archive** | Archive, Archiv |
| **Spam** | Junk, Spam, Junk-E-Mail |
| **Trash** | Trash, Papierkorb, Deleted Items, Gelöschte Elemente |

An email is always in exactly one real folder. If you move an email **out of** a role, it leaves its actual folder. If you delete permanently in the trash, the email is deleted in the folder where it actually is.

## Automatic assignment

When you set up an account, Franko assigns folders:

1. **What the server says:** Many servers mark their special folders. These folders are assigned, and the first one becomes the default destination.
2. **What the name reveals:** Franko also suggests folders with typical names (see the table; several languages are recognized). Suggestions never become the default destination on their own and only take effect once you tick them.

One exception: if your server doesn't mark a role at all and **exactly one** folder matches its name, Franko uses that folder right away—otherwise you wouldn't have a Sent role at all, for example. If several match, the role stays empty until you tick a folder on the **Special folders** page and choose a destination.

## Changing the assignment

In **Settings**, open **Special folders** under the account in the **ACCOUNTS** section on the left—or right-click the account in the folder tree → **Special folders …**.

![The Special folders settings page with checkboxes and default destination](../../../../assets/screens/en/franko-sonderordner-light.png)

For each role you see all eligible folders, each with its **origin**: for example “\Sent vom Server” (*from the server*—the server marks it), “Name suggestion” or “Assigned by you”.

- **Checkbox ticked** = the folder belongs to the role, and its emails are shown.
- **destination** = this folder is the default destination. Only ticked folders can be chosen.
- With **Assign another folder to a role** you pick a role and any folder, then click **Assign**.

Changes take effect immediately. Folders assigned to a role aren't shown a second time in the regular folder tree, so nothing appears twice. To turn this off, untick **Don't show assigned folders again in the folder tree**.

### Setting it on the server too

The page offers the option **Also mark default destinations on the server**. Franko then marks the chosen default destinations as special folders on the server—including destinations you change later. **Caution:** This also changes the behavior of your other mail programs (e.g. on your phone) that read these markers. That's why the option is off by default.

Your server has to be able to set special folders after the fact (the METADATA extension). If it can't, the option is greyed out with the note “Your server doesn't support this.”. Until Franko has connected once, it doesn't know yet.

## The unified inbox

As soon as two or more accounts take part, the very top of the folder tree shows **Unified** with the **Inbox** of these accounts. With just one account the section is not there; Franko then starts in that account's inbox. Each row has its account's color stripe on the left. Actions always take effect in the right account: a click on **Spam** moves each email to the Spam folder of **its own** account.

Whether **Unified** is there at all and which folders appear in it, you set in **Settings** on the **General** page in the **Unified view** section. **Combine accounts under “Unified” at the top** turns the section on and off; below it you tick the folders. Initially these are **Inbox**, **Sent** and **Drafts**. If you turn the view off, **Unified** disappears; your choice of folders is kept for later. If no folder is ticked, the section is gone as well. Without the unified inbox, Franko starts in the inbox of your first account. A unified role shows all folders of that role from the accounts taking part together, sorted by date.

Which accounts take part, you decide for each account on its **Special folders** page with **Also show this account's mail under “Unified”** (on at first). An account that does not take part stays in the folder tree with all its folders; only its emails are missing under **Unified**. Next to it, **Choose folders in General** takes you to the **General** page. If the unified view is turned off, the checkbox is locked and the page says “The unified view is turned off.” with the link **Turn on in General**.

## Managing folders

Right-clicking a folder offers: **Send and receive**, **New subfolder …**, **Rename …**, **Delete folder …**, **Subscribe** or **Unsubscribe**, **Mark all as read** and, for Spam and Trash, **Empty …**. You type the name right in the menu; deleting and emptying ask first. **Mark all as read** is also there when you right-click the account: then it applies to all folders of the account at once. Either way, **Undo** in the bar at the bottom brings back exactly the emails that were unread before. You rearrange folders by dragging and dropping them in the tree. To show unsubscribed folders, right-click the account → **Show all folders**; a check mark shows the option is on, and a second click hides them again.
