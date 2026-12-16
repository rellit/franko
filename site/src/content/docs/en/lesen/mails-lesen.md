---
title: Reading mail
description: Read emails in the preview pane and in their own window, HTML or text, attachments, details and source.
sidebar:
  order: 1
---

Click an email in the list and the preview pane shows it right away—Franko loads it from local storage, even without a network connection. Emails older than the period you've set for downloading content in advance are fetched from the server the first time you open them.

## The message header

At the top you see **Von** (*From*), **An** (*To*), **Cc**, **Datum** (*Date*) and **Betreff** (*Subject*), plus a chip showing the account. For signed or encrypted emails, a seal or a lock shows the result of the check (see [Encryption and signatures](../../sicherheit/verschluesselung/)).

- **Details** expands all header lines of the email (e.g. `Received`, `Message-ID`).
- **Quelltext** (*Source*) shows the email exactly as it is stored on the server. Handy for looking into delivery problems or suspicious emails. **Als Datei speichern** (*Save as file*) saves the raw email unchanged as an `.eml` file; for very large emails (over 1 MB) the view shows only the beginning.
- The icon to the right of these opens the email in its own window.

Clicking **Details** or **Quelltext** a second time takes you back to the text.

## HTML or text

Many emails contain two versions: a formatted one (HTML) and a plain-text one. Franko shows the HTML version by default. Use the **HTML / Text** toggle in the message header to switch for the current email; you change the default under **Einstellungen → Lesen → Bevorzugte Fassung** (*Settings → Reading → Preferred version*): **HTML** or **Nur Text** (*Plain text*). The toggle only appears for emails that have an HTML version at all.

Franko always shows HTML emails **without scripts, forms or embedded pages**, on a white background—the way most senders designed them. Images and other content from the internet are only loaded once you allow them—see [Images and privacy](../bilder-und-datenschutz/). Images that are part of the email itself (such as a logo) appear in place in the text and not a second time in the attachment bar; in the text version they appear there as normal attachments.

Text in the HTML version can't be selected yet. To copy text, switch to **Text**.

If an HTML email can't be displayed for some reason, Franko shows the text version along with a short note.

Franko shows plain-text emails in a proportional font or, if you choose so under **Einstellungen → Lesen**, in a monospaced font. Quoted passages (lines starting with `>`) are colored by quote level, and links are clickable.

## Links

When you hover the mouse over a link, its actual target appears at the bottom in the status bar. That way you can tell whether a link really goes where its text claims. Clicking opens the link in your default browser.

## Attachments

Attachments appear in a bar below the message header, each with its name and size.

- **Clicking** an attachment opens it with the matching program on your system.
- The **arrow icon** next to it (**Speichern unter …** (*Save as …*)) saves an attachment.
- **Alle speichern** (*Save all*) saves all attachments to a folder; if a file with the same name already exists there, Franko appends “(2)” instead of overwriting it.

Saved attachments are byte-for-byte identical to the original files. Franko downloads large emails with attachments from the server only when you open them. Dragging attachments from Franko to the desktop isn't possible in version 1; use **Speichern unter …** instead.

Forwarded emails sent as attachments (type `message/rfc822`) appear below the text as an embedded email; clicking the line “Weitergeleitete Nachricht” (*Forwarded message*) expands and collapses it. Calendar invitations (`.ics`) appear as a normal attachment. `winmail.dat` from Outlook also stays a normal attachment.

## Read and flagged

An email counts as read as soon as you open it in the preview pane. Under **Einstellungen → Lesen** you can choose **Nach 2 Sekunden** (*After 2 seconds*) or **Nach 5 Sekunden** (*After 5 seconds*) instead, or turn off automatic marking with **Nie automatisch** (*Never automatically*). The **Gelesen** (*Read*) button in the action bar also toggles the status. **M** toggles read/unread, **S** sets or removes the flag. The status is synced with the server and is the same on all your devices.

## Reading in a separate window

**Double-click** or press **Enter** to open the email in its own window. There you have the same actions as in the main window; with **Vorherige Mail** (*Previous email*) and **Nächste Mail** (*Next email*) at the top (or **↑** and **↓**) you move through the emails in the order the list had when you opened the window. **Esc** closes the window.

## Sorting and filtering

Above the list you choose the sort order (**Datum**, **Absender** (*Sender*), **Betreff**, **Größe** (*Size*)); the arrow next to it reverses the order. Date and size start with the newest or largest email, sender and subject are sorted alphabetically—subjects ignoring a leading “Re:”, “AW:” or “Fwd:”. The quick filters **Ungelesen** (*Unread*), **Markiert** (*Flagged*) and **Anhang** (*Attachment*) can be combined; **Alle** (*All*) clears them. For searching, see [Search](../../ordnen/suche/).
