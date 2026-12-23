---
title: Installation
description: Install, update and remove Franko on Windows, Linux and macOS.
sidebar:
  order: 1
---

:::note[winget]
All packages below are on the [releases page](https://github.com/rellit/franko/releases), and the AUR has `franko-bin`. Franko becomes available through winget once Microsoft has accepted the package; until then, use the MSI or the ZIP on Windows.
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

Alternatively, download the installer from the [releases page](https://github.com/rellit/franko/releases) and run it:

| Computer | File |
| --- | --- |
| Intel or AMD (x64) | `franko-<Version>-windows-x86_64.msi` |
| ARM (e.g. Snapdragon) | `franko-<Version>-windows-aarch64.msi` |

The installer sets Franko up for all users and adds an entry to the Start menu. Because it isn't digitally signed yet, Windows SmartScreen may show a warning: click **More info** and then **Run anyway**.

To use Franko without installing it, take the ZIP archive `franko-<Version>-windows-x86_64.zip` (or `-aarch64.zip`): unpack it and run `franko.exe`.

## Linux

The packages are available for `x86_64` (Intel/AMD) and `aarch64` (ARM64). Franko runs on distributions that are at least as recent as Ubuntu 22.04 (glibc 2.35).

**Arch Linux and derivatives** (AUR):

```sh
yay -S franko-bin
```

**All distributions** (AppImage): download `franko-<Version>-linux-x86_64.AppImage` from the [releases page](https://github.com/rellit/franko/releases), make the file executable and run it:

```sh
chmod +x franko-*-linux-x86_64.AppImage
./franko-*-linux-x86_64.AppImage
```

**Without AppImage** (archive): `franko-<Version>-linux-x86_64.tar.gz` contains the program as `bin/franko` and the launcher, icon and description under `share/`. You can run `bin/franko` directly, or copy both into your home folder so that Franko shows up in the application menu:

```sh
tar xzf franko-*-linux-x86_64.tar.gz
cp -r franko-*-linux-x86_64/bin franko-*-linux-x86_64/share ~/.local/
```

To store passwords securely, Franko needs a **keyring service** (Secret Service) such as GNOME Keyring or KWallet. On the common desktops it's already running. If it's missing, Franko asks for your passwords every time it starts.

## Opening email links with Franko

After installing via MSI or winget (Windows), or from the AUR or the archive in `~/.local` (Linux), you can choose Franko as the program for email links. Franko never makes itself the default.

- **Windows:** **Settings → Apps → Default apps → Franko**, then set Franko for **MAILTO**.
- **Linux:** in your desktop's settings under **Default applications**, at **Email**, or in a terminal:

```sh
xdg-settings set default-url-scheme-handler mailto franko.desktop
```

Clicking an email address in the browser then opens a compose window. Franko takes recipients, Cc, Bcc, subject and text from the link, but never attachments. Nothing is sent until you click **Send**. The AppImage and the ZIP don't register with the system. On macOS this doesn't work yet.

## macOS

Download `franko-<Version>-macos-universal.dmg` from the [releases page](https://github.com/rellit/franko/releases). It runs on Macs with Apple silicon and with Intel. Open the disk image and drag Franko into the **Applications** folder.

:::note[First launch on a Mac]
Franko isn't signed and notarized by Apple for macOS yet. That's why macOS reports that the app can't be opened the first time you launch it. Here's how to allow it once:

1. Try to open Franko, then close the message.
2. Open **System Settings → Privacy & Security**.
3. Scroll down to "“Franko” was blocked …" and click **Open Anyway**.
4. Confirm with your password or Touch ID.

Up to macOS 14 there's a shortcut: in the **Applications** folder, right-click Franko, choose **Open** and confirm with **Open**.

After that, Franko starts normally.
:::

## Verifying the download

The releases page has a file `SHA256SUMS` with the checksums of all packages. Download it into the same folder as the package and check:

```sh
sha256sum --check --ignore-missing SHA256SUMS          # Linux
shasum -a 256 --check --ignore-missing SHA256SUMS      # macOS
```

On Windows, `Get-FileHash franko-<Version>-windows-x86_64.msi` in PowerShell shows the checksum; compare it with the line in `SHA256SUMS`.

## Updating

When it starts, Franko checks whether a new version is available and shows a notice if there is one. It doesn't update itself. Update the same way you installed it (`winget upgrade rellit.Franko`, your AUR helper, a new AppImage or `.dmg`). You can turn the check off under **Settings → General**.

## Uninstalling

Remove Franko through the Windows Control Panel, your package manager, or by deleting the app. This leaves your settings and cache behind. If you want to remove everything, also delete these folders:

| System | Settings | Cache and data |
| --- | --- | --- |
| Windows | `%APPDATA%\Franko` | `%LOCALAPPDATA%\Franko` |
| Linux | `~/.config/franko` | `~/.local/share/franko`, `~/.cache/franko` |
| macOS | `~/Library/Application Support/Franko` | `~/Library/Application Support/Franko`, `~/Library/Caches/Franko` |

Delete saved passwords in your system's keyring (the entries start with "franko"), or remove the accounts in Franko beforehand.

## Building from source

You need a current [Rust toolchain](https://rustup.rs/) (1.98 or later). On Linux, you also need the development packages for Wayland/X11 and D-Bus (the exact list is in the repository's README).

```sh
git clone https://github.com/rellit/franko.git
cd franko
cargo run --release -p franko-app
```
