---
title: Managing keys
description: Set up your own OpenPGP keys and S/MIME certificates, and import and verify other people's keys.
sidebar:
  order: 3
---

You'll find all keys and certificates in one place: **Settings → Keys & Certificates**. At the top, **YOUR KEYS** lists your keys with a private part; below, **KEYS OF OTHERS** lists the keys of the people you write with, and **OFFERED KEYS** lists keys that came with emails and are still waiting for your yes. Each card shows name and address, the method, the fingerprint, the algorithm and how long the key is valid – **Expires soon** and **Expired** appear in a warning colour.

## Your own OpenPGP key

- **Create a new one:** choose an identity in the list, then **Create key**. Franko creates a modern key (Ed25519/Cv25519) for that identity's address. It is valid for three years and can then be [extended](#extending-and-revoking). Right afterwards Franko offers **Publish …** next to the message.
- **Import:** **Import …** and choose a key file (for example exported from GnuPG with `gpg --export-secret-keys --armor`). If the file is protected by a passphrase, Franko asks for it.

Give your **public** key to people who want to write to you encrypted: **Export public key** saves it as an `.asc` file, **Attach to email** opens a new email with the key attached.

Usually you don't even need that: Franko sends your public key along with every email, invisibly in the email header (Autocrypt), and as an attachment too if you like. You set this in the [identity](../../schreiben/identitaeten-und-signaturen/).

## Your own S/MIME certificate

You get S/MIME certificates from a certificate authority or your IT department, usually as a PKCS#12 file (`.p12` or `.pfx`) with a password. Choose **Import …**, the file, and enter the password. A PEM file that contains both the certificate and an unprotected private key works too.

Your own S/MIME keys must be RSA keys. **Export certificate** saves your certificate without the private key, for example for colleagues.

## Where private keys are kept

Private keys are kept in Franko's data folder, always protected by a passphrase. Franko stores that passphrase in your system's keyring and unlocks the key with it by itself.

If there is no keyring, the page shows a **Passphrase** field: Franko protects new own keys with it and asks for it as soon as you read an encrypted email or send a signed one.

:::caution[Backup]
Without your private key you can never read emails encrypted to you again. Keep a backup in a safe place: **Export with private key**, choose a passphrase for the backup, **Export**. You need that passphrase to restore the key.
:::

## Publishing your own key

With Autocrypt, everyone you write to gets your key. So that others can write to you encrypted as well, publish it in directories: **Publish …** on your key's card opens a choice.

| Target | Default | What happens |
| --- | --- | --- |
| **keys.openpgp.org** | on | Franko uploads the key and asks for your addresses to be confirmed. The service sends you one email per address; only then can people find the key by the address. |
| **Your provider's Web Key Directory** | on if there is one | If your mail provider offers a Web Key Service, Franko sends it the key encrypted by email (through the identity's outbox). The provider replies with a confirmation request. Without a Web Key Service the checkbox is greyed out. |
| **keys.mailvelope.com** | off | Like keys.openpgp.org, also with confirmation by email. |
| **keyserver.ubuntu.com** | off | Classic key server without confirmation. The key can never be deleted from this server. |

**Publish** uploads. You handle the confirmations in Franko:

- In the email from keys.openpgp.org or keys.mailvelope.com, a bar above the text shows **Confirm address**. The button opens the confirmation link in your browser. The bar only appears if the email names your key: if someone requests a confirmation for a different key with your address, Franko doesn't offer it – and you shouldn't click the link either.
- In your provider's confirmation request, the bar shows **Confirm publication**. Franko sends the reply back encrypted by email; shortly afterwards the Web Key Directory serves your key.

The card shows where the key is listed, for example "keys.openpgp.org · anna@example.org: awaiting confirmation" or "published". Once an address is confirmed at keys.openpgp.org (or keys.mailvelope.com), signed emails from that address name the location in the `OpenPGP:` header.

When you extend the key, add an address or revoke it, Franko uploads the new state to the same targets by itself. New addresses need to be confirmed there again, and with the Web Key Service every new version does.

:::note[What the services learn]
When you publish, the chosen services receive your public key with its addresses – that is the point. keys.openpgp.org and keys.mailvelope.com only show addresses after your confirmation and remove them again on request; keyserver.ubuntu.com shows everything at once and forever.
:::

### Web Key Directory for your own domain

If you run the website of your mail domain yourself, set up the Web Key Directory there: **Export WKD files** asks for a folder and puts the files for both methods into it, for each address of the key:

- `openpgpkey.<domain>/.well-known/openpgpkey/<domain>/hu/<hash>` with `policy` next to it – the advanced method with its own subdomain `openpgpkey.<domain>`,
- `<domain>/.well-known/openpgpkey/hu/<hash>` with `policy` next to it – the direct method.

Upload the contents of the matching folder to the root of the website, reachable over HTTPS. Then Franko, GnuPG (`gpg --locate-keys`) and other programs find your key.

## Extending and revoking

New keys are valid for three years. 30 days before they expire, the card and the compose window show the notice "Your key expires on …". **Extend validity …** offers **1 year**, **2 years** or **3 years** from today. Franko extends the key and its subkeys and updates the publication; people who already have your key get the new validity with your next email (Autocrypt) or from the directory.

When you create or import a private key, Franko stores a **revocation certificate**: `openpgp/<fingerprint>.rev.asc` in the data folder. **Revoke …** asks for the reason on the card – **Compromised**, **Replaced** or **No longer used** – and only **Revoke permanently** carries it out. This cannot be undone:

- The key no longer signs and is no longer sent along via Autocrypt.
- Franko sends the revocation to all targets where the key is published.
- You can still read emails encrypted to you.

If the private key cannot be unlocked right now – no keyring and no passphrase entered – Franko revokes with the stored revocation certificate, then without a reason.

## Adding an address

If an account has several identities and one of their addresses is missing from your key, the card shows "‹address› is missing from the key." with **Add address**. Franko adds a user ID for that address; from then on the key signs for it too and is sent along with its emails. If the key is published, Franko uploads it again – confirm the new address as described above.

## Transferring to another device

To use your key on another computer – in Franko or another program with Autocrypt – choose **Transfer to another device …**. Franko puts an "Autocrypt Setup Message" in your inbox: an email to yourself that contains the private key, encrypted. Franko shows a **setup code** of 36 digits once. Write it down; after **Done** it is gone.

On the other device, open the email. A bar above the text has a field for the code and **Set up key**; if there is no keyring on that device, choose a passphrase for the key in the second field. Dashes and spaces in the code don't matter. A wrong code changes nothing. Once the key is set up, you can delete the email.

:::caution
Whoever has the email and the setup code has your private key. Don't pass the code on, and only type it on your own devices.
:::

## Other people's keys

Franko collects the keys of the people you write with in several ways:

- **From signed emails:** Franko keeps S/MIME certificates contained in a valid signature.
- **Sent along with emails:** Many mail programs send their OpenPGP key invisibly in the email header (Autocrypt) or attach it. Franko remembers it as an offer when you open the email – see [Keys sent along](#keys-sent-along).
- **From key directories:** While composing, for new contacts and on request, Franko searches the directories you have chosen – see [Key directories](#key-directories).
- **Manually:** **Import …** and choose a key file, for example a key someone sent you as an attachment.

## Keys sent along

Franko does not take a key that came with an email without asking – otherwise anyone sending an email under someone else's name could slip in a key of their own. Instead, a bar above the email says "‹Name› sent their OpenPGP key along." with the fingerprint and two buttons:

- **Accept key** – from now on Franko encrypts to this key and checks signatures with it; the seal turns green.
- **Don't accept** – the bar disappears, and the same key is not offered again. Right afterwards, **Undo** brings the offer back.

Until you accept it, the seal of an email signed with it shows yellow, and the details say "Key not accepted". All open offers are also listed on this page under **OFFERED KEYS**, with origin, date and the same buttons, and in the compose window as soon as you want to write to such a recipient encrypted.

Franko finds keys sent along

- in the email header (Autocrypt),
- as an attached key file (`.asc` or `application/pgp-keys`) if it matches the sender address,
- in encrypted emails to several recipients: these often contain the keys of the other recipients (Autocrypt gossip), so everybody can reply to everybody encrypted. Franko only reads them from emails with a valid signature.

How Franko handles them is set on this page under **Keys from emails**:

| Choice | Effect |
| --- | --- |
| *Ask* (default) | As above: an offer with a bar in the email header |
| *Accept automatically* | The first key for each address counts right away ("Trust on first use"). A **different** key for a known address is still only offered |
| *Never* | Franko neither accepts keys from emails nor remembers offers |

A new version of a key you already have – for example with an extended expiry date or a revocation – is merged without asking. If someone sends a **different** key than the known one, the bar says so explicitly ("… sent a different OpenPGP key than the one known so far"). Better compare the fingerprint before you accept it.

When accepting or importing other people's keys, Franko removes third-party certifications and photos. It rejects very large keys (over 256 KB, over 32 KB in the email header). Keys Franko already knew before this version still count as accepted.

## Key directories

Under **KEY DIRECTORIES** you choose where Franko looks for public keys. Franko always asks them in this order; the first hit wins.

| Directory | Default | What it does |
| --- | --- | --- |
| **Web Key Directory** | on | Asks the mail provider of the address (`openpgpkey.<domain>`, then `<domain>`) – confirms the address. |
| **DNS (DANE)** | on | Reads the key from the domain's DNS. Franko only takes it if the DNSSEC signature is verified – confirms the address. |
| **keys.openpgp.org** | on | Public key server. Only shows addresses their owner has confirmed by email. |
| **keys.mailvelope.com** | off | Mailvelope's key server, also only with confirmed addresses. |
| **keyserver.ubuntu.com** | off | Classic key server (HKP) that does not check addresses. Franko therefore only asks it for a fingerprint, never for an address. |

**What Franko does with a hit:** If Franko finds a key **by address** (WKD, DANE, keys.openpgp.org, keys.mailvelope.com), it counts as accepted right away – these directories vouch that the key belongs to the address. Franko only keeps the user ID of that address. If Franko already knows a different key for the address that is still valid, it does not replace it silently but offers the new one. Hits **by fingerprint** (for example for the key of a signature) are always just offers, and Franko only takes a key with exactly that fingerprint.

Franko searches

- with **Search automatically** (on by default): while composing, for recipients Franko has no key for, and when you add or import a contact. Franko asks for the same address at most every six hours.
- on request: **Find keys** in the compose window asks every chosen directory, even right after a search; **Search** in a contact searches for its addresses.
- in the seal of an email whose key is missing ("Cannot verify – key missing"): **Find keys** first asks by the sender address and then by the fingerprint from the signature.

**Refresh keys regularly** (on by default) fetches new expiry dates and revocations about once a week for the keys of others you have accepted – one at a time and at random times, so the requests form no pattern. If a key came from the Web Key Directory, Franko asks there; otherwise keys.openpgp.org by its fingerprint.

:::note[What the directories learn]
Every search tells the directory the address or fingerprint searched for and your IP address; a Web Key Directory tells the recipient's mail provider. Franko sends no cookies and no referrer. If you don't want that, turn off **Search automatically** and only search on request – or deselect the directories.
:::

## Trust

**OpenPGP:** Franko remembers the first key you accept, import or find in a directory for an address ("Trust on first use"). If it changes later, the seal shows yellow until you choose **Accept new key**. If you want to be completely sure, compare the **Fingerprint** with the other person, for example by phone, and click **Mark as verified** – here or in the seal details. **Withdraw verification** undoes it.

**S/MIME:** Franko checks certificates against your system's certificate authorities. You can accept certificates without a recognised authority, for example from your own company, with **Trust certificate**; **Stop trusting** undoes it. Franko does not query revocation lists (CRL) or OCSP.

## Deleting keys

**Delete** asks for confirmation on the card, because it cannot be undone; only **Delete permanently** removes the key. For your own key, Franko also deletes its passphrase from the keyring – back it up first if you still want to read emails encrypted to you.

:::note
Franko version 1 does not support smart cards and hardware tokens (e.g. YubiKey), nor a connection to GnuPG.
:::
