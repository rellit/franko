---
title: Installation
description: Install, update and remove Franko on Windows, Linux and macOS.
sidebar:
  order: 1
---

:::caution[No version released yet]
Franko is still in development. The package sources below apply from version 1.0 on; until then, you can [build Franko from source](#building-from-source).
:::

## System requirements

| | Minimum |
| --- | --- |
| Windows | Windows 10 (64-bit) or later, x64 or ARM64 |
| Linux | A current distribution with Wayland or X11, x64 or ARM64 |
| macOS | One of the two latest major versions, Apple Silicon or Intel |
| Graphics | Vulkan, DirectX 12 or Metal; without suitable graphics, Franko falls back to software rendering (slower) |
| Mailbox | An email account with IMAP access and SMTP sending |

Franko doesn't need any additional software. For [spell checking](../../schreiben/rechtschreibung/), it uses your system's dictionaries.

## Windows

With **winget** in a Command Prompt or PowerShell:

```powershell
winget install rellit.Franko
```

Alternatively, download the installer (`.msi`) from the [releases page](https://github.com/rellit/franko/releases) and run it. Because the installer isn't digitally signed yet, Windows SmartScreen may show a warning: click **More info** and then **Run anyway**.

## Linux

**Arch Linux and derivatives** (AUR):

```sh
yay -S franko-bin
```

**All distributions** (AppImage): download `Franko-<Version>-x86_64.AppImage` from the [releases page](https://github.com/rellit/franko/releases), make the file executable and run it:

```sh
chmod +x Franko-*.AppImage
./Franko-*.AppImage
```

To store passwords securely, Franko needs a **keyring service** (Secret Service) such as GNOME Keyring or KWallet. On the common desktops it's already running. If it's missing, Franko asks for your passwords every time it starts.

## macOS

Download `Franko-<Version>.dmg` from the [releases page](https://github.com/rellit/franko/releases), open the disk image and drag Franko into the **Applications** folder.

:::note[First launch on a Mac]
Franko isn't signed and notarized by Apple for macOS yet. That's why macOS reports that the app can't be opened the first time you launch it. Here's how to allow it once:

1. Try to open Franko, then close the message.
2. Open **System Settings → Privacy & Security**.
3. Scroll down to "“Franko” was blocked …" and click **Open Anyway**.
4. Confirm with your password or Touch ID.

After that, Franko starts normally. If you want to make sure the file hasn't been tampered with, check the SHA-256 checksum on the releases page first.
:::

## Updating

When it starts, Franko checks whether a new version is available and shows a notice if there is one. It doesn't update itself. Update the same way you installed it (`winget upgrade rellit.Franko`, your AUR helper, a new AppImage or `.dmg`). You can turn the check off under **Einstellungen → Allgemein** (*Settings → General*).

## Uninstalling

Remove Franko through the Windows Control Panel, your package manager, or by deleting the app. This leaves your settings and cache behind. If you want to remove everything, also delete these folders:

| System | Settings | Cache and data |
| --- | --- | --- |
| Windows | `%APPDATA%\Franko` | `%LOCALAPPDATA%\Franko` |
| Linux | `~/.config/franko` | `~/.local/share/franko`, `~/.cache/franko` |
| macOS | `~/Library/Application Support/Franko` | `~/Library/Application Support/Franko`, `~/Library/Caches/Franko` |

Delete saved passwords in your system's keyring (the entries start with "franko"), or remove the accounts in Franko beforehand.

## Building from source

You need a current [Rust toolchain](https://rustup.rs/) (1.88 or later). On Linux, you also need the development packages for Wayland/X11 and D-Bus (the exact list is in the repository's README).

```sh
git clone https://github.com/rellit/franko.git
cd franko
cargo run --release -p franko-app
```
