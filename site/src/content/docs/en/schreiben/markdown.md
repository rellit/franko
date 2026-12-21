---
title: Writing formatted mail
description: How Formatted mode works – the formatting toolbar, quick formatting while typing, links, images and the clipboard.
sidebar:
  order: 2
---

In **Formatted** mode you write directly in the formatted view: bold text looks bold, images sit in the text, links are underlined. You format with the toolbar above the text, with keyboard shortcuts or with a few characters while typing.

![Compose window in Formatted mode with the formatting toolbar, a selected image and the sizes Small, Medium, Large, Original](../../../../assets/screens/en/franko-verfassen-formatiert-light.png)

## The formatting toolbar

| Button | Effect | Shortcut |
| --- | --- | --- |
| **B** | Bold | Ctrl+B |
| *I* | Italic | Ctrl+I |
| U | Underline | Ctrl+U |
| Link | Insert or edit a link | Ctrl+K |
| **H** | Heading | |
| • | Bulleted list | |
| 1. | Numbered list | |
| “ | Quote | |
| Image | **Insert image** | |

With a selection, a button formats the selection; without one, it applies to what you type next. The buttons for heading, lists and quote work on the whole paragraph – a second click turns it back into a normal paragraph. In lists, **Tab** indents an item and **Shift+Tab** outdents it. **Enter** in an empty list item ends the list.

## Quick formatting while typing

If you prefer typing to clicking, you can use a few Markdown characters. Franko converts them right away:

| You type | Result |
| --- | --- |
| `**bold**` | **bold** |
| `*italic*` | *italic* |
| `- ` or `* ` at the start of a paragraph | Bulleted list |
| `1. ` at the start of a paragraph | Numbered list |
| `> ` at the start of a paragraph | Quote |
| `# ` at the start of a paragraph | Heading |

If a conversion isn't what you wanted, **Ctrl+Z** undoes it – the characters you typed stay.

## Links

**Ctrl+K** or the link button opens a line for the address below the toolbar. With a selection, the selected text becomes the link; otherwise Franko inserts the address itself as a link. **Apply** (or Enter) sets the link, **Cancel** (or Esc) closes the line. If the cursor is inside a link, you edit it the same way; **Remove link** turns it back into normal text. Franko adds `https://` to addresses without it, and an email address becomes a `mailto:` link.

## Images

Insert images with the **Insert image** button, by dragging them from your file manager or from the clipboard (PNG, JPEG, GIF and WebP). A clicked image gets a frame:

- Drag the **handle** at the bottom right to make it larger or smaller; the aspect ratio stays.
- The buttons **Small**, **Medium**, **Large** and **Original** next to the toolbar set fixed widths (240, 480 and 720 pixels or the image's own width). The same sizes are in the context menu under **Image size**.
- **Delete** or **Backspace** removes the selected image.

New images start at **Medium**. When sending, Franko scales each image down to twice the chosen width (at most 1600 pixels) so it stays sharp on high-resolution screens, rotates phone photos the right way up and removes metadata such as the location where the photo was taken.

## Context menu

Right-clicking in the text opens a menu with **Cut**, **Copy**, **Paste** and **Insert link …** or **Edit link …** and **Remove link**. On an image it also offers the sizes, on a misspelled word it first shows the suggestions of the [spell checker](../rechtschreibung/).

## Clipboard

When you copy from Franko, the text goes to the clipboard both formatted and as plain text – other programs take the version they can use. A single selected image is copied as an image.

When you paste from a browser, word processor or another email, Franko keeps paragraphs, headings, lists, quotes, bold, italic, underline, strikethrough and links. Fonts, colors, sizes, scripts and images from the internet are dropped so your email looks consistent. An image on its own in the clipboard (a screenshot, for example) is pasted as an image.

## What recipients get

Franko sends formatted emails in two versions: as HTML (so they look formatted in most programs) and as plain text (for programs that don't display HTML). Images in the text are embedded, not attached. The HTML version contains no images or fonts from the internet.

## Plain text or Formatted?

- **Plain text** is ideal for mailing lists, technical communication and anyone who prefers it. Franko wraps long lines when sending so they flow back together at the recipient's end (`format=flowed`).
- **Formatted** suits emails with lists, emphasis, links or images.

You set which mode a new window starts in per [identity](../identitaeten-und-signaturen/). If you switch from **Formatted** to **Plain text**, the formatting is dropped and images in the text become attachments. If you switch straight back without changing anything, everything is as before.

Drafts from Franko 0.9 that were still written in Markdown open formatted and go out exactly as they would have back then.

:::note
The editor deliberately offers no fonts, font sizes, colors or tables. Tables in an email you reply to stay intact in the quote, though – see [Writing emails](../verfassen/#replying-and-forwarding).
:::
