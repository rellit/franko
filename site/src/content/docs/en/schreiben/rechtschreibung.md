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

The language is shown at the bottom of the compose window and can be switched for each email; **Don't check** turns spell checking off for that email. You set the default per [identity](../identitaeten-und-signaturen/); **Same as system** uses your system language. The list only offers languages that have a dictionary installed on your system. If there is none at all, the bottom of the window says “No dictionary installed – checking off”; **Set up** next to it opens **Settings → Writing**, which shows what to install (see below). As soon as dictionaries are there, the language list appears – in windows that are already open, too.

You find your user dictionary under **Settings → Writing → User dictionary**: add words there and remove them again; **Undo** brings back a removed word. It is the same on every system and is stored as `woerterbuch.txt` in Franko's data folder.

## Installing dictionaries

**Windows.** Spell checking is part of the language packs. Open **Settings → Time & language → Language & region**, add the language or open its **Language options**, and install the **Basic typing** feature (spell checking) if it is missing.

**macOS.** Spell checking is built in for many languages. Under **System Settings → Keyboard → Text Input → Edit**, choose the languages under **Spelling**, or **Automatic by Language**.

**Linux.** Franko uses the `libhunspell` library and Hunspell dictionaries; both come from your distribution's packages. If something is missing, **Settings → Writing → Spell checking** shows the right command for German and English on Arch, Debian, Ubuntu, Fedora and their derivatives (such as Manjaro, Linux Mint, AlmaLinux). **Copy command** puts it on the clipboard; run it in a terminal, then click **Search again** – no restart needed.

To install the packages by hand:

| Distribution | Command |
| --- | --- |
| Arch, Manjaro | `sudo pacman -S --needed hunspell hunspell-de hunspell-en_us` |
| Debian, Ubuntu, Linux Mint | `sudo apt install libhunspell-1.7-0 hunspell-de-de hunspell-en-us` |
| Fedora | `sudo dnf install hunspell hunspell-de hunspell-en-US` |
| openSUSE | `sudo zypper install hunspell myspell-de_DE myspell-en_US` |

Other languages follow the same pattern, such as `hunspell-fr` (Arch, Fedora) or `hunspell-fr` and `hunspell-es` (Debian, Ubuntu). Franko looks for dictionaries in the usual folders (`/usr/share/hunspell`, `/usr/share/myspell`, `~/.local/share/hunspell`).
