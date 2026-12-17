---
title: Spell checking
description: How Franko uses your system's spell checker and how to install dictionaries.
sidebar:
  order: 4
---

Franko checks your spelling as you type and marks unknown words. It doesn't ship its own dictionaries but uses those of your operating system – so the checking matches your other programs.

## Using it

- **Right-click** a marked word to see suggestions. Click one to replace the word.
- **Ignore** removes the mark in this email.
- **Add to dictionary** remembers the word permanently in Franko's own user dictionary.

Quotes, your signature, email and web addresses, and code are not checked.

## Choosing the language

The language is shown at the bottom of the compose window and can be switched for each email; **Don't check** turns spell checking off for that email. You set the default per [identity](../identitaeten-und-signaturen/); **Same as system** uses your system language. The list only offers languages that have a dictionary installed on your system. If there is none at all, the bottom of the window says “No dictionary installed – checking off”.

You find your user dictionary under **Settings → Writing → User dictionary**: add words there and remove them again; **Undo** brings back a removed word. It is the same on every system and is stored as `woerterbuch.txt` in Franko's data folder.

## Installing dictionaries

**Windows.** Spell checking is part of the language packs. Open **Settings → Time & language → Language & region**, add the language or open its **Language options**, and install the **Basic typing** feature (spell checking) if it is missing.

**macOS.** Spell checking is built in for many languages. Under **System Settings → Keyboard → Text Input → Edit**, choose the languages under **Spelling**, or **Automatic by Language**.

**Linux.** Franko uses Hunspell dictionaries. Install the package for your language, for example:

| Distribution | German | English |
| --- | --- | --- |
| Arch | `hunspell-de` | `hunspell-en_us` |
| Debian, Ubuntu | `hunspell-de-de` | `hunspell-en-us` |
| Fedora | `hunspell-de` | `hunspell-en-US` |

Then restart Franko. Franko looks for dictionaries in the usual folders (e.g. `/usr/share/hunspell`).
