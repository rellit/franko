---
title: Writing formatted mail (Markdown)
description: How the “Formatiert” (Formatted) mode works and which Markdown syntax Franko understands.
sidebar:
  order: 2
---

In **Formatiert** (*Formatted*) mode you write text with simple markup. You can use the small formatting toolbar above the text or type the characters directly – Franko understands **Markdown**, a widely used, easy-to-read syntax. You already see the result highlighted as you type.

## What recipients get

Franko sends formatted emails in two versions: as HTML (so they look formatted in most programs) and as plain text (for programs that don't display HTML). Both are generated from your Markdown text. The HTML version contains no images or fonts from the internet.

## Syntax

| You type | Result | Toolbar / shortcut |
| --- | --- | --- |
| `**bold**` | **bold** | Ctrl+B |
| `*italic*` | *italic* | Ctrl+I |
| `~~strikethrough~~` | ~~strikethrough~~ | |
| `[Text](https://example.com)` | [Text](https://example.com) | Ctrl+K |
| `- Item` | Bulleted list | |
| `1. Item` | Numbered list | |
| `> quoted` | Quote | |
| `` `Code` `` | `Code` | |
| `# Heading` | Heading | |

A blank line starts a new paragraph. A web address such as `https://example.com` automatically becomes a link.

To write a code block, put it between two lines of three backticks:

````md
```
cargo run --release
```
````

## Plain text or formatted?

- **Nur Text** (*Plain text*) is ideal for mailing lists, technical communication and anyone who prefers it. When sending, Franko wraps long lines so that they flow back together for the recipient (`format=flowed`).
- **Formatiert** suits emails with lists, emphasis or links.

You set which mode a new window opens in per [identity](../identitaeten-und-signaturen/). If you switch from **Formatiert** to **Nur Text**, the Markdown characters stay in place as normal text.

:::note
Franko version 1 does not have a full editor that lays out emails like a word processor (fonts, colors, tables).
:::
