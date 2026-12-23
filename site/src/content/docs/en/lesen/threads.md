---
title: Conversations (threads)
description: How Franko groups emails into conversations and how you work with them.
sidebar:
  order: 2
---

Franko groups emails that reply to each other into a **conversation**. The list then shows a single row for the whole exchange.

## What a conversation looks like

The row shows the participants, the subject, the number of emails and the latest activity. A dot on the left means there are unread emails in it; if only some are unread, their number appears next to it, for example **2 new**.

- **Expand:** click the arrow in the row or press **Right arrow**.
- **Collapse:** click again or press **Left arrow**.

When expanded, the individual emails appear as single lines below the conversation; clicking one shows that email in the preview pane.

When you select the conversation itself, the preview pane shows the whole exchange, one email below the other, oldest at the top. Emails you've already read are collapsed and show only their beginning; unread emails and the newest one are open. Clicking an email expands or collapses it; the icon at the top right of an open email opens it in its own window. **Enter** or double-clicking the conversation opens its newest email in its own window.

## Your own replies

To make the exchange complete, Franko includes your own replies from **Sent** in the conversation, shown as **me** and marked **Sent**. They stay in the Sent folder—Franko only displays them. You can turn this off under **Settings → Reading → Show own replies in conversations**.

## Actions on conversations

An action on a **collapsed** conversation applies to all emails of that conversation **in the current view**. **Read** (*Read*; the button in the action bar or **M**) marks all of its emails as read — or, if they are all read already, as unread again. If you archive a conversation in the inbox, all of its emails move from the inbox to the archive. In both cases your own replies stay unchanged in Sent.

If you want to act on just one email, expand the conversation and select that email.

## Turning conversations off

For individual folders — including the unified views such as the unified inbox — you turn grouping off and on again by right-clicking the folder → **Show as conversations**; the check mark shows the current state. The default for all folders is under **Settings → Reading → Show emails as conversations**. What you set for a folder is an exception to this default.

In **Sent** and **Drafts**, Franko doesn't add your own replies — they're already there.

## How Franko detects conversations

Mail programs add hidden references to the previous emails to every reply (`In-Reply-To`, `References`). That's how Franko recognizes what belongs together. If a reply lacks this information, Franko matches it by the subject without “Re:”, “AW:”, “Fwd:” or “WG:” — even if the first email of the conversation is gone. In rare cases a reply ends up in the wrong conversation this way. Two emails with the same subject that are both not replies — monthly invoices, for example — stay separate.
