---
title: Move buttons
description: Your own buttons in the action bar that put emails where they belong with a single click.
sidebar:
  order: 3
---

If you regularly sort emails into the same folders—“Invoices”, “Later”, “Project X”—create your own buttons for them. They sit in the action bar after **Archive**, **Spam** and **Delete** and get keyboard shortcuts automatically. Every email window has them in its bar too; there, the button and its shortcut act on the email in that window.

## Creating a button

1. Open **Settings → Action bar**.
2. Click **Add button**.
3. Fill in the fields:

| Field | Meaning |
| --- | --- |
| **Label** | Shown as a tooltip |
| **Destination** | A **role** (e.g. Rolle Archiv, *Archive role*) or a **specific folder** of an account |
| **Icon** | Pick one from the built-in icon collection; the search field filters by name (e.g. “clock”) |
| **Copy instead of move** | The email stays where it is; the destination gets a copy |
| **Also mark as read** | Marks the emails as read when moving them |
| **Show label next to the icon** | Shows the text in the bar as well |

4. Use the **↑** and **↓** arrows to put the buttons in order. The first nine visible buttons get the shortcuts **Alt+1** to **Alt+9**.

The gear opens a button for editing, **×** removes it. Click the eye icon to hide a button without deleting it—the shortcuts then move up.

## Role or specific folder?

- A button with a **role** as its destination works everywhere and for all accounts: each email ends up in the matching folder of **its own** account. Good for things like “Archive” that every account has.
- A button with a **specific folder** only works on emails from that folder's account. If you've selected emails from another account – or an email window shows an email from another account – the button is grayed out, and its tooltip tells you why. To move emails between accounts, use drag and drop.

## When there isn't enough room

If the window is narrower than the bar, the buttons at the end move into the **…** menu at the end of the bar – in the main window and in email windows alike. The keyboard shortcuts keep working.
