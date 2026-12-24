---
title: Installation
description: Install, update and remove Franko on Linux, Windows and macOS.
sidebar:
  order: 1
---

## System requirements

| | Minimum |
| --- | --- |
| Linux | A current distribution with Wayland or X11, x64 or ARM64 |
| Windows | Windows 10 (64-bit) or later, x64 or ARM64 |
| macOS | One of the two latest major versions, Apple Silicon or Intel |
| Graphics | Vulkan, DirectX 12 or Metal; without suitable graphics, Franko falls back to software rendering (slower) |
| Mailbox | An email account with IMAP access and SMTP sending |

Franko doesn't need any additional software. For [spell checking](../../schreiben/rechtschreibung/), it uses your system's dictionaries.

## Linux

The packages are available for `x86_64` (Intel/AMD) and `aarch64` (ARM64). Franko runs on distributions that are at least as recent as Ubuntu 22.04 or Debian 12 (glibc 2.35), which includes current Fedora and openSUSE. RHEL 9 and its derivatives are too old.

**Debian, Ubuntu, Linux Mint** (Franko 0.13 or later): download the `.deb` from the [releases page](https://github.com/rellit/franko/releases), `franko_<Version>-1_amd64.deb` for Intel/AMD or `franko_<Version>-1_arm64.deb` for ARM64, and install it:

```sh
sudo apt install ./franko_*_amd64.deb
```

**Fedora** (Franko 0.13 or later): download `franko-<Version>-1.x86_64.rpm` or `franko-<Version>-1.aarch64.rpm` and install it:

```sh
sudo dnf install ./franko-*.x86_64.rpm
```

**openSUSE** (Franko 0.13 or later): the same file as for Fedora. The package on the releases page isn't signed, hence the option; compare the [checksum](#verifying-the-download) first:

```sh
sudo zypper install --allow-unsigned-rpm ./franko-*.x86_64.rpm
```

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

## Windows

The packages aren't signed. Windows therefore warns when you start them, or blocks them if Smart App Control is on. [What this means and what you can do](#why-does-windows-warn-about-franko)

Download the installer from the [releases page](https://github.com/rellit/franko/releases) and run it:

| Computer | File |
| --- | --- |
| Intel or AMD (x64) | `franko-<Version>-windows-x86_64.msi` |
| ARM (e.g. Snapdragon) | `franko-<Version>-windows-aarch64.msi` |

The installer sets Franko up for all users and adds an entry to the Start menu.

To use Franko without installing it, take the ZIP archive `franko-<Version>-windows-x86_64.zip` (or `-aarch64.zip`): unpack it and run `franko.exe`.

**winget: coming later.** The package has been submitted but not accepted yet. Until then, use the MSI or the ZIP.

<!-- Anker der anderen Sprache: src/lang-redirect.js nimmt ihn beim Umleiten mit. -->
<span id="warum-warnt-windows-vor-franko"></span>

### Why does Windows warn about Franko?

Franko is a new project. Our Windows packages aren't digitally signed, and Windows doesn't know the files yet. That's why a warning appears when you start them. It doesn't mean Windows found anything harmful, only that it can't judge Franko.

**“Windows protected your PC” (SmartScreen):** Click **More info**, then **Run anyway**. The warning may come back with each new version.

**Windows blocks Franko completely, with no “Run anyway”:** **Smart App Control** is probably on, a protection feature of Windows 11. It allows no exceptions for single programs, so Franko doesn't run on this PC at the moment. We advise against turning it off just for Franko. On a work computer, a policy set by your IT department may also be the reason.

**Checking that the file is genuine:** Download Franko only from our [releases page on GitHub](https://github.com/rellit/franko/releases) and compare the [checksum with `SHA256SUMS`](#verifying-the-download). The source code is open, and GitHub builds the packages from it in public.

**Why don't you just sign it?** Certificates cost money and need regular renewal, and even newly signed programs can trigger a warning at first. Free offers for open source expect a project to be well known already. We aren't there yet.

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

## Opening email links with Franko

After installing from the `.deb`, the `.rpm`, the AUR or the archive in `~/.local` (Linux), or via the MSI (Windows), you can choose Franko as the program for email links. Franko never makes itself the default.

- **Linux:** in your desktop's settings under **Default applications**, at **Email**, or in a terminal:

```sh
xdg-settings set default-url-scheme-handler mailto franko.desktop
```

- **Windows:** **Settings → Apps → Default apps → Franko**, then set Franko for **MAILTO**.

Clicking an email address in the browser then opens a compose window. Franko takes recipients, Cc, Bcc, subject and text from the link, but never attachments. Nothing is sent until you click **Send**. The AppImage and the ZIP don't register with the system. On macOS this doesn't work yet.

## Verifying the download

The releases page has a file `SHA256SUMS` with the checksums of all packages. Download it into the same folder as the package and check:

```sh
sha256sum --check --ignore-missing SHA256SUMS          # Linux
shasum -a 256 --check --ignore-missing SHA256SUMS      # macOS
```

On Windows, `Get-FileHash franko-<Version>-windows-x86_64.msi` in PowerShell shows the checksum; compare it with the line in `SHA256SUMS`.

## Updating

When it starts, Franko checks whether a new version is available and shows a notice if there is one. It doesn't update itself. Update the same way you installed it (a new `.deb` or `.rpm`, your AUR helper, a new AppImage, a new MSI or `.dmg`). You can turn the check off under **Settings → General**.

## Uninstalling

Remove Franko through the Windows Control Panel, your package manager, or by deleting the app. This leaves your settings and cache behind. If you want to remove everything, also delete these folders:

| System | Settings | Cache and data |
| --- | --- | --- |
| Linux | `~/.config/franko` | `~/.local/share/franko`, `~/.cache/franko` |
| Windows | `%APPDATA%\Franko` | `%LOCALAPPDATA%\Franko` |
| macOS | `~/Library/Application Support/Franko` | `~/Library/Application Support/Franko`, `~/Library/Caches/Franko` |

Delete saved passwords in your system's keyring (the entries start with "franko"), or remove the accounts in Franko beforehand.

## Building from source

You need a current [Rust toolchain](https://rustup.rs/) (1.98 or later). On Linux, you also need the development packages for Wayland/X11 and D-Bus (the exact list is in the repository's README).

```sh
git clone https://github.com/rellit/franko.git
cd franko
cargo run --release -p franko-app
```
