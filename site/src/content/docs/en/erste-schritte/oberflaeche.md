---
title: The interface
description: Folder pane, action bar, message list and preview pane — and how to adjust the layout to suit you.
sidebar:
  order: 3
---

Franko consists of one window with three areas and exactly one action bar. Everything else — composing, individual messages, settings — opens in its own window.

Franko's interface is currently available in German only, so this guide names menus and buttons exactly as the app shows them, with the English meaning in parentheses.

![Franko main window with the folder pane on the left, the list in the middle and the preview pane on the right](../../../../assets/screens/en/franko-hauptfenster-light.png)

## The areas

**Folder pane.** If you have more than one account, the very top shows **Unified**, with the inbox of all accounts (plus sent messages and drafts; adjustable under **General**, see [The unified inbox](../../ordnen/sonderordner/#the-unified-inbox)). Below that comes each account with its color, its [special folders](../../ordnen/sonderordner/) (**Inbox**, **Drafts**, **Sent**, **Archive**, **Spam**, **Trash** — *Inbox, Drafts, Sent, Archive, Spam, Trash*) and its other folders. Numbers show unread messages. Clicking the account name collapses the account; the number of unread messages in its inbox then appears next to the name. If a folder has subfolders, the arrow in its row expands and collapses them (**→** and **←** on the keyboard); when collapsed, the number includes their unread messages. Franko remembers what is collapsed, even after a restart. To change the order of the accounts, right-click an account name → **Move up** or **Move down**. A small layers icon means that there are several folders on the server behind this entry. Franko cuts off names that are too long, and the number stays visible; the entries end before the scroll bar.

**Action bar.** From left to right: **New** · **Reply**, **Reply all**, **Forward** · **Archive**, **Spam**, **Delete** · your own [move buttons](../../ordnen/verschiebe-knoepfe/) · **Toggle read**, **Flag** · and on the right, **Search**. If the window is too narrow, the buttons at the end move into the **…** menu.

**Message list.** One row per message or per [conversation](../../lesen/threads/). A dot in the accent color marks unread messages, a small flag marks flagged messages, and a paper clip marks attachments. In unified views, a colored stripe on the left shows the account. Above the list are the quick filters **Unread**, **Flagged** and **Attachment**, and below them the number of messages, the **Send and receive** icon (**F5**) and the sort order. The icon fetches new messages for the folder shown right away and sends whatever is waiting in the outbox after an error. The list only loads the visible rows from local storage — even folders with 100,000 messages scroll smoothly.

**Preview pane.** Shows the selected message with sender, recipients, date and subject. If you've selected several messages, it shows "12 Nachrichten ausgewählt" (*12 messages selected*) along with the matching actions.

**Status bar.** At the very bottom, Franko shows what it is doing right now – per account and folder, for example "Privat: Posteingang: 1.500 von 4.200 neuen Mails" (*Inbox: 1,500 of 4,200 new emails*) during the first sync, or "Privat: Archiv: Inhalte 20 von 50 werden geladen" (*Archive: loading contents 20 of 50*) while Franko downloads emails in advance for offline use. If you open an email whose content is still missing in the meantime, Franko fetches it first ("Mail wird geladen …", *Loading email …*). When nothing is running, it says **All up to date** with the time of the last sync. Problems such as "Offline – Franko versucht es weiter" (*Offline – Franko keeps trying*) or "Anmeldung abgelehnt" (*Sign-in rejected*) appear there too, with a warning icon.

**Title bar.** Franko draws its own title bar. Minimize, Maximize and Close sit at the top right of the action bar; drag the window by an empty spot in the action bar or by the top of the folder pane (where it says “Franko”, across its full width), and double-click there to maximize it. Right-clicking there opens the system's window menu. A thin frame sets the window apart from others; resize it at these edges. Franko remembers the size, the position and whether the window was maximized for the next start (on Wayland the system decides the position, on Windows Franko always opens on the main display). On macOS, the system's three colored buttons stay at the top left. Prefer your system's title bar, for example with a tiling window manager? Turn on **Use the system title bar** under **Settings → Appearance**.

**Menus.** Right-clicking an email, a folder or an account opens a context menu. A click outside it only closes the menu – it doesn't select anything else. **Esc** closes the menu too.

**Undo bar.** After every action, a bar briefly appears at the bottom, such as "3 Nachrichten nach Archiv verschoben – Rückgängig" (*3 messages moved to Archive – Undo*). There's more on this under [Actions and undo](../../ordnen/aktionen/).

## Customizing the layout

Under **Settings → Appearance**:

| Setting | Options |
| --- | --- |
| **Folder pane** | **Left**, **Right**, **Hidden** |
| **Space between accounts** | **None**, **Medium**, **Large** (in the folder pane, between the last folder of an account and the name of the next) |
| **List and preview** | **Side by side**, **Stacked**, **List only** |
| **List rows** | **Follow the layout** (two lines with **Side by side**, otherwise one line with columns), **Two lines**, **One line with columns** |
| **Density** | **Comfortable**, **Compact** (lower rows in the list and folder pane) |
| **Color scheme** | **same as system**, **light**, **dark** |
| **Language** | **Same as system**, **Deutsch**, **English** |
| **Use the system title bar** | off (Franko draws it), on |

If the folder pane is on the **Right** or **Hidden**, the action bar spans the full width of the window; minimize, maximize and close stay at the top right. **F9** hides the folder pane and shows it again – on the side where it was before. The same command is in the **…** menu of the action bar; while the folder pane is hidden, **Settings** is there as well.

With **Stacked**, the preview sits below the list and uses the full width. With **List only** there is no preview: a click only selects a message (it stays unread), **Enter** or a double-click opens it in its own window.

You can drag the dividers between the areas with the mouse – next to the folder pane (to its left when it is on the right), to the right of the list and, with **Stacked**, below the list. Over a divider the mouse pointer turns into a double arrow and the line takes on the accent color. Franko remembers their widths and heights.

![Franko in the dark color scheme, with its own title bar buttons at the top right](../../../../assets/screens/en/franko-hauptfenster-dark.png)

Single-line lists show column headers: **Sender**, **Subject**, **Date** and, if you like, **Folder** and **Size**. Clicking a column header sorts by it, a second click reverses the order. Drag a column header onto another one to move the column there. Right-click the column headers to show or hide columns; **Subject** always stays visible.

![Franko with the folder pane on the right and the list above the preview, one line with columns](../../../../assets/screens/en/franko-untereinander-light.png)

## Messages in their own windows

A **double-click** or **Enter** opens the selected message in its own window — with the same action bar as the main window (it acts on the message in that window) and arrows for the previous and next message. You can have several of these windows open at the same time.

## Keyboard

Use **Tab** to move between the folder pane, the list and the preview pane. In the list and the folder tree, you move with the arrow keys. In windows with input fields – **Settings**, **Add account**, composing – **Tab** jumps to the next field and **Shift+Tab** to the previous one; after the last field it starts again at the first. All shortcuts are listed under [Keyboard shortcuts](../../referenz/tastenkuerzel/).

## Help and “About Franko”

**F1** opens the help for the window you are in – in the settings, for the current page. **Help** and **About Franko** are at the bottom of the navigation in [**Settings**](../../referenz/einstellungen/), the shortcuts under **Settings → Keyboard shortcuts**. **About Franko** shows the version, commit, build date, platform and graphics; the **Info** tab lists version, build and commit once more, one below the other. **Copy diagnostics** puts these details on the clipboard for a bug report. See also [Licenses](../../ueber/lizenzen/).
