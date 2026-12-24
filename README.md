<p align="center">
  <img src="docs/design/logo.svg" width="72" height="72" alt="Franko logo">
</p>

<h1 align="center">Franko</h1>

<p align="center"><b>Your mail, postage paid.</b><br>
A lean, fast and complete IMAP mail client for Windows, Linux and macOS – written in Rust with Iced.</p>

<p align="center">
  <a href="https://franko-mail.org/en/">User guide</a> ·
  <a href="docs/konzept/KONZEPT.md">Concept (German)</a> ·
  <a href="docs/plan/ROADMAP.md">Roadmap</a> ·
  <a href="README.de.md">Deutsch</a>
</p>

![Franko main window](docs/design/screens/franko-hauptfenster-hell.png)

> **Status:** Franko is close to version 1.0 and ready to use. The latest version is on the [releases page](https://github.com/rellit/franko/releases): for Linux as `.deb`, `.rpm`, AppImage and `.tar.gz` (with updates: [packages.rellit.de](https://packages.rellit.de) for apt, dnf, zypper and Flatpak, AUR `franko-bin` for Arch Linux), for Windows as MSI and ZIP, for macOS as `.dmg`. All steps: [Installation](https://franko-mail.org/en/erste-schritte/installation/). Changes: [CHANGELOG.md](CHANGELOG.md) (German).
>
> **Windows:** The packages aren't signed. Windows therefore warns when you start them, or blocks them if Smart App Control is on. [What this means and what you can do](https://franko-mail.org/en/erste-schritte/installation/#why-does-windows-warn-about-franko)
>
> **winget: coming later.** The package has been submitted but not accepted yet. Until then, use the MSI or the ZIP.

## Why “Franko”?

*franko* (also spelled *franco*) is an old German merchant's and postal term meaning **“postage paid – free for the recipient.”** It comes from the Italian *porto franco*, “carriage free”, and still lives on in the German verb *frankieren*, to put a stamp on a letter.

That is the whole idea: your mail arrives, and you pay nothing. Franko is free and open source under the MIT license – no account, no tracking, no ads, remote content blocked by default.

And as a bonus, *franco* also means *frank* – open and honest – which is exactly how a mail client should treat your data.

Pronounced **FRAHN-ko**.

## What Franko is

- **IMAP only, done properly.** Every common security and login method: implicit TLS, STARTTLS, SCRAM, PLAIN/LOGIN, OAuth2 (XOAUTH2/OAUTHBEARER), client certificates. Sending via SMTP submission.
- **Special folders that understand multiple clients.** If your server has both `Sent` and `Gesendet`, Franko shows both in one *Sent* entry and writes to the default you choose.
- **One toolbar.** Archive, spam and your own move buttons with custom icons and targets – all with keyboard shortcuts and undo instead of confirmation dialogs.
- **Three panes, your way.** Folder pane left or right, list and preview side by side or stacked, light or dark.
- **Threads, unified inbox, account colors, drag & drop, multi-select.**
- **Text and HTML mail**, remote images only when you allow them.
- **Write in plain text or Markdown**, sent as text + HTML. Signatures per identity, spell checking with your system's dictionaries.
- **S/MIME and OpenPGP**: verify, decrypt, sign, encrypt.

## What Franko is not

No calendar, no contacts app, no tasks, no plugins. Just mail. Exchange/EWS, Microsoft Graph, the Gmail API, POP3 and JMAP are out of scope for version 1.

## Documentation

- **User guide (English and German):** <https://franko-mail.org/en/> – sources in [`site/`](site/)
- **Concept and design:** [`docs/konzept/`](docs/konzept/), [`docs/design/`](docs/design/)
- **Roadmap and milestones:** [`docs/plan/`](docs/plan/)
- **Architecture decisions:** [`docs/adr/`](docs/adr/)

## Building

Requirements: Rust 1.98 or newer. On Linux additionally the development packages for Wayland/X11, xkbcommon, D-Bus and fontconfig, e.g. on Debian/Ubuntu:

```sh
sudo apt-get install pkg-config libxkbcommon-dev libwayland-dev libdbus-1-dev libfontconfig1-dev
```

```sh
cargo run -p franko-app                 # start Franko (debug build)
cargo run --release -p franko-app       # release build
cargo test --workspace                  # unit and headless UI tests
cargo xtask licenses                    # license check + target/licenses.html
cargo xtask icons                       # app icons in packaging/icons/ from docs/design/logo.svg
```

Environment variables: `FRANKO_PROFILE_DIR` puts settings, data and cache below one folder (handy for testing); `FRANKO_LOG` sets the log level (e.g. `debug`). The log file lives in the data directory under `logs/`.

## License

Franko is released under the [MIT License](LICENSE). It only uses dependencies under permissive licenses; the full list is generated at build time and shown in the app's *About* dialog.
