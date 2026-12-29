---
title: Troubleshooting
description: Solutions to common problems with connection, sign-in, synchronization and display.
sidebar:
  order: 1
---

## Installation and launch

### Windows blocks Franko

Our Windows packages aren't signed. Windows therefore warns when you start Franko, or blocks it if Smart App Control is on. What you can do is explained under [Installation](../../erste-schritte/installation/#why-does-windows-warn-about-franko).

## Connection and sign-in

### "Server nicht gefunden" (*Server not found*)

The server name is misspelled, or your computer has no internet connection. Check the address in **Settings → Accounts → ** your account ** → Server** and compare it with your provider's details.

### "Keine Verbindung" (*No connection*) or "Zeitüberschreitung" (*Timeout*)

Usually the **Port** doesn't match the **Encryption** setting (993/TLS or 143/STARTTLS for IMAP, 465/TLS or 587/STARTTLS for SMTP), or a firewall is blocking the port. In company networks, sometimes only certain ports are open – ask your IT department.

### "Server bietet kein STARTTLS an" (*Server doesn't offer STARTTLS*)

You chose STARTTLS, but the server doesn't support it. Franko then stops on purpose instead of sending your password unencrypted. Try **TLS** on port 993 or 465.

### "Anmeldung abgelehnt" (*Sign-in rejected*)

- Are your user name (often your full email address) and password correct?
- Is **two-factor authentication** enabled at your provider? Then you need an [app password](../../erste-schritte/konto-einrichten/#app-passwords).
- Does IMAP access have to be enabled in your provider's settings first? With some providers it's turned off at the start.
- Have you changed your password recently? If the server rejects the sign-in while Franko is running, the folder pane shows **Sign-in rejected** below the account, with the button **Enter password**. Enter your current password there; Franko saves it in the keyring and reconnects right away. Until then, Franko doesn't retry, so that the server doesn't lock your account because of too many failed attempts.

### "Sign-in with browser needed"

The account signs in with [OAuth2](../../erste-schritte/konto-einrichten/#browser-sign-in-oauth2), and the authorization has expired or was revoked with your provider. Click **Sign in again …** below the account, then **Sign in with browser** in the wizard, then **Done**.

### "Credentials not readable"

Franko could not load the password, token or client certificate – usually the keyring is locked, or the certificate file was moved or deleted. The reason is shown in the status bar. Unlock the keyring, or choose the certificate file again with **Change servers …** on the account page.

### Certificate warning

See [Certificate warnings](../../sicherheit/anmeldung-und-zertifikate/#certificate-warnings). If the warning suddenly appears for a server that used to work, and you can't find an explanation (such as an announced certificate change), click **Cancel** and ask your provider.

### Franko asks for the password every time it starts

Franko can't find a keyring and therefore opens the **No keyring available** window. The reason reported by the system is shown below the explanatory text. On Linux: check whether GNOME Keyring or KWallet is running and unlocked. On all systems: allow Franko access when the system asks for it.

## Synchronization

### The account shows "Offline"

Franko can't reach the server right now – for example because the network is down or the server is restarting. You can keep working anyway: folders, counts and all mail that has already been downloaded come from the local cache, even right after starting without a network.

Franko retries on its own, first after a few seconds, then at growing intervals, up to at most every five minutes. As soon as the connection is back, the notice disappears and Franko catches up on whatever happened in the meantime. If the notice stays for a long time, check your internet connection and the points under [Connection and sign-in](#connection-and-sign-in).

### The account shows "Zertifikat nicht vertrauenswürdig" (*Certificate not trusted*)

The server presents a different certificate than when you set up the account, and the system can't verify it. Franko then doesn't connect – see [Certificate warning](#certificate-warning).

### New mail shows up late

Franko receives new mail in the inbox immediately via push. For other folders it checks regularly (default: every 5 minutes), unless the server offers push for all folders. To check right away, use the **Send and receive** icon next to the number of messages or press **F5**. You set the interval under **Settings → Accounts → ** your account ** → Synchronization**. If it says **Connections: 1** there, there is no push, and the inbox is also only checked at that interval.

### A folder is missing

By default, Franko only shows **subscribed** folders. Right-click the account → **Show all folders**, then subscribe to the folder. If several are affected, **Settings → Accounts →** your account shows a notice with the button **Subscribe to all**. The server stores the subscription, so other mail programs see it too. Franko only updates an unsubscribed folder when you open it. If the folder is assigned to a role, it doesn't appear in the tree a second time but in the place of that role.

### Mail is missing or shows up twice

1. Check the [special folders](../../ordnen/sonderordner/): are the right folders assigned?
2. Sent mail shows up twice: your server files a copy itself. Turn off **Save copy in Sent** for the account.
3. If nothing helps, clear the account's cache under **Settings → Advanced → Clear cache**. Franko downloads everything from the server again.

### "Zu viele Verbindungen" (*Too many connections*)

Some providers limit the number of simultaneous connections per mailbox – even across all your devices. Franko uses at most two per account: one for push, one for syncing. Close mail programs you don't need, or set the number of connections under **Synchronization** to 1 (which means no push).

## Display

### Franko is slow on a virtual machine

If Franko can't set up graphics when it starts, it restarts itself once and then draws without the graphics card. This is slower, but everything works. An up-to-date graphics driver or the virtual machine's 3D acceleration usually helps.

### An HTML mail looks wrong

Franko displays HTML without scripts, using its own lean renderer. With elaborate newsletters, the result sometimes differs from a browser. Try **Show as text** in the **…** menu of the message header, or look at the email with **Show source**. Do you have an example that would help us improve? [Report it](https://github.com/rellit/franko/issues) – without personal data.

### Images are missing

That's intentional: see [Images and privacy](../../lesen/bilder-und-datenschutz/).

### Spell check doesn't mark anything

No dictionary is installed for the selected language. On Linux, **Settings → Writing → Spell checking** shows what is missing, with the command to install it; then click **Search again**. See also [Installing dictionaries](../../schreiben/rechtschreibung/#installing-dictionaries).

## Reporting a bug

1. Open the **About Franko** dialog and click **Copy diagnostics**. This copies the version, platform and graphics system.
2. On [GitHub](https://github.com/rellit/franko/issues), describe what you did, what you expected and what happened, and paste the diagnostics.
3. If a log would help, you can find it via **Settings → Advanced → Open log folder**. It contains no passwords and no mail content, but it does contain server and folder names. Check it before you upload it.
