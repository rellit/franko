#!/usr/bin/env bash
# Erzeugt Testschlüssel und Testnachrichten mit GnuPG und OpenSSL in einem Arbeitsordner.
# Alles ist Wegwerf-Material ohne Wert; nichts davon landet im Repository.
#   crypto/make-fixtures.sh /tmp/franko-crypto
set -euo pipefail
W=${1:?Arbeitsordner}
rm -rf "$W"; mkdir -p "$W"
export GNUPGHOME="$W/gnupg"; mkdir -m700 "$GNUPGHOME"
q() { gpg --batch --quiet --pinentry-mode loopback --passphrase '' "$@"; }

q --quick-gen-key "Franko Ed <ed@example.org>" ed25519 sign never
q --quick-add-key "$(gpg --list-keys --with-colons ed@example.org | awk -F: '/^fpr/{print $10; exit}')" cv25519 encr never
q --quick-gen-key "Franko RSA <rsa@example.org>" rsa3072 sign never
q --quick-add-key "$(gpg --list-keys --with-colons rsa@example.org | awk -F: '/^fpr/{print $10; exit}')" rsa3072 encr never
for k in ed rsa; do
  gpg --armor --export "$k@example.org" > "$W/$k.pub.asc"
  q --armor --export-secret-keys "$k@example.org" > "$W/$k.sec.asc"
done

printf 'Hallo Franko,\r\nGrüße aus GnuPG und OpenSSL.\r\n' > "$W/msg.txt"
for k in ed rsa; do
  q --yes -u "$k@example.org" --armor --detach-sign -o "$W/msg.$k.sig" "$W/msg.txt"
  q --yes --trust-model always -r "$k@example.org" --armor --encrypt -o "$W/msg.$k.asc" "$W/msg.txt"
done

openssl req -x509 -newkey rsa:2048 -nodes -keyout "$W/smime.key" -out "$W/smime.crt" -days 365 \
  -subj "/CN=Franko Test/emailAddress=test@example.org" \
  -addext "keyUsage=digitalSignature,keyEncipherment" -addext "extendedKeyUsage=emailProtection" 2>/dev/null
openssl cms -sign -in "$W/msg.txt" -signer "$W/smime.crt" -inkey "$W/smime.key" -binary -nodetach \
  -outform DER -out "$W/signed.der"
openssl cms -encrypt -in "$W/msg.txt" -aes-256-cbc -recip "$W/smime.crt" -binary \
  -outform DER -out "$W/enveloped.der"
openssl cms -encrypt -in "$W/msg.txt" -aes-256-cbc -recip "$W/smime.crt" -keyopt rsa_padding_mode:oaep -binary \
  -outform DER -out "$W/enveloped-oaep.der"
echo "Fixtures in $W"
