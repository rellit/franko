---
title: Actions and undo
description: Move, archive, delete, report as spam, select and organize by drag and drop—and undo all of it.
sidebar:
  order: 2
---

Every action applies to the whole selection—even if the emails come from different accounts. Every action is available in the action bar, in the context menu (right-click an email) and as a keyboard shortcut. An email window has the same bar as the main window, including your [move buttons](../verschiebe-knoepfe/); there, the bar and the keyboard shortcuts act on the email in that window. If the email leaves its folder, the window shows the next email (if there is none, it closes). **Delete permanently** is in the **…** menu there.

## Selecting

| What | How |
| --- | --- |
| One email | Click, or arrow keys |
| Add or remove single emails | Ctrl+Click (macOS: Cmd+Click) |
| A range | Shift+Click, or Shift+arrow keys |
| Everything in the list | Ctrl+A (macOS: Cmd+A) |

With several emails selected, the preview pane shows “N messages selected”; the actions in the bar then apply to all of them.

## The actions

| Action | Effect | Shortcut |
| --- | --- | --- |
| **Archive** | Moves to the default destination of the Archive role of the email's account | A |
| **Spam** | Moves to the default destination of the Spam role of the email's account and reports the email to the server as spam | J |
| **Not spam** | (only in Spam) back to the inbox, reports “not spam” | Shift+J |
| **Delete** | Moves to the trash | Del |
| **Delete permanently** | Deletes without going through the trash, after confirmation | Shift+Del |
| **Toggle read** | Toggles read/unread | M |
| **Flag** | Sets or removes the flag | S |
| Your own buttons | see [Move buttons](../verschiebe-knoepfe/) | Alt+1 … Alt+9 |

Deleting in the **Trash** deletes permanently (after confirmation).

Whatever an action takes out of the list—deleting, archiving, spam, moving—disappears right away; at the same moment the next email is selected (or the previous one if there is none).

### The Spam button

**Spam** moves the email and also sets a marker that many servers use to learn: their spam filter then recognizes similar emails on its own. In the Spam folder the button turns into **Not spam**—this moves the email back to the inbox and tells the server it got it wrong.

## Drag and drop

- **Dragging emails onto a folder** moves them. Hold down **Ctrl** (macOS: **Alt**) to copy instead.
- **Dragging emails onto a role** (e.g. Archive) puts them in that role's default destination.
- **Dragging emails onto a folder of another account** copies them there and deletes them in the original account—after asking you first.
- **Dragging emails onto the name of a collapsed account** puts them in that account's inbox.
- **Dragging folders in the tree** moves them under a new parent.
- **Files** from your file manager can be dragged into the compose window to attach them.

While you drag, a small label under the mouse pointer shows how many emails you're moving. The target under the pointer gets a bold frame in the accent color.

## Undo instead of confirmation

Franko doesn't ask “Really move?”. Instead, the action happens right away, and a bar appears at the bottom for a few seconds:

> 3 Nachrichten nach Archiv verschoben – **Undo**

Clicking **Undo** or pressing **Ctrl+Z** (macOS: **Cmd+Z**) brings everything back. This works for moving, archiving, spam, deleting, read status, flagging and **Mark all as read**—even for several steps in a row. A **copy** can't be undone; simply delete it.

Franko only asks first where nothing can easily be reversed: **deleting permanently**, **moving between accounts**, and **deleting** or **emptying** a folder. **Enter** confirms, **Esc** cancels.

## Working offline

All actions also work without a connection. Franko shows the result right away and syncs with the server as soon as it can be reached again. If an email has been deleted or moved elsewhere in the meantime, Franko silently drops the action.
