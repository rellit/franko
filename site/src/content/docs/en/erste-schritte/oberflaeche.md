---
title: The interface
description: Folder pane, action bar, message list and preview pane — and how to adjust the layout to suit you.
sidebar:
  order: 3
---

Franko consists of one window with three areas and exactly one action bar. Everything else — composing, individual messages, settings — opens in its own window.

Franko's interface is currently available in German only, so this guide names menus and buttons exactly as the app shows them, with the English meaning in parentheses.

![Franko main window with the folder pane on the left, the list in the middle and the preview pane on the right](../../../../assets/screens/franko-hauptfenster-hell.png)

## The areas

**Folder pane.** At the very top is **Gemeinsam** (*Unified*), with the inbox of all accounts (plus sent messages and drafts). Below that comes each account with its color, its [special folders](../../ordnen/sonderordner/) (**Posteingang**, **Entwürfe**, **Gesendet**, **Archiv**, **Spam**, **Papierkorb** — *Inbox, Drafts, Sent, Archive, Spam, Trash*) and its other folders. Numbers show unread messages. Clicking the account name collapses the account; the number of unread messages in its inbox then appears next to the name. A small layers icon means that there are several folders on the server behind this entry.

**Action bar.** From left to right: **Neu** (*New*) · **Antworten** (*Reply*), **Allen antworten** (*Reply all*), **Weiterleiten** (*Forward*) · **Archivieren** (*Archive*), **Spam**, **Löschen** (*Delete*) · your own [move buttons](../../ordnen/verschiebe-knoepfe/) · **Gelesen umschalten** (*Toggle read*), **Markieren** (*Flag*) · and on the right, **Suche** (*Search*). If the window is too narrow, the buttons at the end move into the **…** menu.

**Message list.** One row per message or per [conversation](../../lesen/threads/). A dot in the accent color marks unread messages, a small flag marks flagged messages, and a paper clip marks attachments. In unified views, a colored stripe on the left shows the account. Above the list are the quick filters **Ungelesen** (*Unread*), **Markiert** (*Flagged*) and **Anhang** (*Attachment*), with the sort order below them. The list only loads the visible rows from local storage — even folders with 100,000 messages scroll smoothly.

**Preview pane.** Shows the selected message with sender, recipients, date and subject. If you've selected several messages, it shows "12 Nachrichten ausgewählt" (*12 messages selected*) along with the matching actions.

**Status bar.** At the very bottom, Franko shows what it is doing right now – per account and folder, for example "Privat: Posteingang: 1.500 von 4.200 neuen Mails" (*Inbox: 1,500 of 4,200 new emails*) during the first sync, or "Privat: Archiv: Inhalte 20 von 50 werden geladen" (*Archive: loading contents 20 of 50*) while Franko downloads emails in advance for offline use. If you open an email whose content is still missing in the meantime, Franko fetches it first ("Mail wird geladen …", *Loading email …*). When nothing is running, it says **Alles aktuell** (*All up to date*) with the time of the last sync. Problems such as "Offline – Franko versucht es weiter" (*Offline – Franko keeps trying*) or "Anmeldung abgelehnt" (*Sign-in rejected*) appear there too, with a warning icon.

**Title bar.** Franko draws its own title bar. Minimize, Maximize and Close sit at the top right of the action bar; drag the window by an empty spot in the action bar or above the folder pane, and double-click there to maximize it. Resize it at the edges. On macOS, the system's three colored buttons stay at the top left. Prefer your system's title bar, for example with a tiling window manager? Turn on **System title bar** under **Settings → Appearance**.

**Undo bar.** After every action, a bar briefly appears at the bottom, such as "3 Nachrichten nach Archiv verschoben – Rückgängig" (*3 messages moved to Archive – Undo*). There's more on this under [Actions and undo](../../ordnen/aktionen/).

## Customizing the layout

Under **Einstellungen → Darstellung** (*Settings → Appearance*):

| Setting | Options |
| --- | --- |
| **Ordnerleiste** (*Folder pane*) | **links** (*left*), **rechts** (*right*), **ausgeblendet** (*hidden*) |
| **Liste und Vorschau** (*List and preview*) | **nebeneinander** (*side by side*), **untereinander** (*stacked*), **nur Liste** (*list only*) |
| **Listenzeilen** (*List rows*) | **zweizeilig** (*two lines*; default with **nebeneinander**) or **einzeilig mit Spalten** (*single line with columns*; default with **untereinander**) |
| **Dichte** (*Density*) | **komfortabel** (*comfortable*), **kompakt** (*compact*) |
| **Farbschema** (*Color scheme*) | **wie das System** (*same as system*), **hell** (*light*), **dunkel** (*dark*) |
| **Language** | **Same as system**, **Deutsch**, **English** |
| **System title bar** | off (Franko draws it), on |

You can drag the dividers between the areas with the mouse. Franko remembers their widths and heights.

![Franko in dark mode, with list and preview pane stacked and the folder pane on the right](../../../../assets/screens/franko-hauptfenster-dunkel.png)

In the single-line list layout, you can right-click the column headers to show or hide columns (e.g. **Ordner** (*Folder*), **Größe** (*Size*)) and drag and drop them to change their order. Clicking a column header sorts by that column.

## Messages in their own windows

A **double-click** or **Enter** opens the selected message in its own window — with its own action bar and arrows for the previous and next message. You can have several of these windows open at the same time.

## Keyboard

Use **Tab** to move between the folder pane, the list and the preview pane. In the list and the folder tree, you move with the arrow keys. In windows with input fields – **Einstellungen** (*Settings*), **Konto hinzufügen** (*Add account*), composing – **Tab** jumps to the next field and **Shift+Tab** to the previous one; after the last field it starts again at the first. All shortcuts are listed under [Keyboard shortcuts](../../referenz/tastenkuerzel/).
