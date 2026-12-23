#!/usr/bin/env bash
# Erzeugt die Interop-Fixtures für franko-crypto mit GnuPG und OpenSSL (M12, ADR 0009).
#
# Alles ist Wegwerf-Material ohne Wert: Schlüssel, Zertifikate und Mails gelten nur für Tests.
# Ausgabe nach tests/fixtures/crypto im Workspace (überschreibt alles). Erzeugt mit GnuPG 2.4.9
# und OpenSSL 4.1.1; die Tests lesen nur die erzeugten Dateien, brauchen die Werkzeuge also nicht.
#
#   bash crates/franko-crypto/tests/make-fixtures.sh [ausgabeordner]
set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
OUT=${1:-"$HERE/../../../tests/fixtures/crypto"}
PW=franko-test
mkdir -p "$OUT"
OUT=$(cd "$OUT" && pwd)
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
rm -f "$OUT"/*.asc "$OUT"/*.gpg "$OUT"/*.eml "$OUT"/*.pem "$OUT"/*.crt "$OUT"/*.key "$OUT"/*.p12

crlf() { sed 's/\r*$/\r/'; }

# ------------------------------------------------------------------------------------------------
# Inhalt, der signiert/verschlüsselt wird: eine MIME-Entität mit Umlauten (quoted-printable), CRLF.
printf 'Content-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\nHallo Franko,\r\nGr=C3=BC=C3=9Fe aus GnuPG und OpenSSL.\r\n' > "$WORK/entity"

head_of() { # $1 From, $2 To, $3 Subject, $4 Message-ID
  printf 'From: %s\r\nTo: %s\r\nSubject: %s\r\nDate: Thu, 17 Dec 2026 10:00:00 +0100\r\nMessage-ID: <%s>\r\nMIME-Version: 1.0\r\n' "$1" "$2" "$3" "$4"
}

# ------------------------------------------------------------------------------------------------
# OpenPGP mit GnuPG
export GNUPGHOME="$WORK/gnupg"
mkdir -m700 "$GNUPGHOME"
q() { gpg --batch --quiet --pinentry-mode loopback --passphrase "$PW" "$@"; }
fpr() { gpg --list-keys --with-colons "$1" | awk -F: '/^fpr/{print $10; exit}'; }

q --quick-gen-key "Franko Ed <ed@example.org>" ed25519 sign never
q --quick-add-key "$(fpr ed@example.org)" cv25519 encr never
q --quick-gen-key "Franko RSA <rsa@example.org>" rsa3072 sign never
q --quick-add-key "$(fpr rsa@example.org)" rsa3072 encr never
for k in ed rsa; do
  gpg --armor --export "$k@example.org" > "$OUT/pgp-$k.pub.asc"
  gpg --export "$k@example.org" > "$OUT/pgp-$k.pub.gpg"
  q --armor --export-secret-keys "$k@example.org" > "$OUT/pgp-$k.sec.asc"
done

# Zwei User-IDs und eine Beglaubigung von RSA (Import-Hygiene, ADR 0023).
q --quick-gen-key "Franko Multi <multi@example.org>" ed25519 sign never
q --quick-add-key "$(fpr multi@example.org)" cv25519 encr never
q --quick-add-uid "multi@example.org" "Franko Zweit <zweit@example.org>"
q --yes -u rsa@example.org --quick-sign-key "$(fpr multi@example.org)"
gpg --armor --export multi@example.org > "$OUT/pgp-multi.pub.asc"

# Ein Schlüssel in drei Fassungen: mit Ablaufdatum, verlängert, widerrufen (Zusammenführen, ADR 0023).
q --quick-gen-key "Franko Update <update@example.org>" ed25519 sign 2027-06-01
q --quick-add-key "$(fpr update@example.org)" cv25519 encr 2027-06-01
gpg --armor --export update@example.org > "$OUT/pgp-update-v1.pub.asc"
q --quick-set-expire "$(fpr update@example.org)" 2030-06-01
q --quick-set-expire "$(fpr update@example.org)" 2030-06-01 '*'
gpg --armor --export update@example.org > "$OUT/pgp-update-v2.pub.asc"
sed 's/^:-----BEGIN/-----BEGIN/' "$GNUPGHOME/openpgp-revocs.d/$(fpr update@example.org).rev" > "$WORK/update.rev"
gpg --batch --quiet --import "$WORK/update.rev"
gpg --armor --export update@example.org > "$OUT/pgp-update-revoked.pub.asc"

# PGP/MIME signiert (RFC 3156, Kap. 5): Signatur über die Entität, CRLF wie übertragen.
name_of() { case $1 in ed) echo "Franko Ed <ed@example.org>" ;; *) echo "Franko RSA <rsa@example.org>" ;; esac; }
pgp_signed() { # $1 Schlüssel, $2 Datei
  local B="franko-fixture-signed-$1"
  q --yes -u "$1@example.org" --digest-algo SHA256 --armor --detach-sign -o "$WORK/sig-$1.asc" "$WORK/entity"
  {
    head_of "$(name_of "$1")" "Alice <alice@example.org>" "PGP/MIME signiert" "pgp-signed-$1@example.org"
    printf 'Content-Type: multipart/signed; micalg=pgp-sha256;\r\n protocol="application/pgp-signature"; boundary="%s"\r\n\r\n' "$B"
    printf 'This is an OpenPGP/MIME signed message (RFC 4880 and 3156)\r\n--%s\r\n' "$B"
    cat "$WORK/entity"
    printf '\r\n--%s\r\nContent-Type: application/pgp-signature; name="signature.asc"\r\nContent-Description: OpenPGP digital signature\r\nContent-Disposition: attachment; filename="signature.asc"\r\n\r\n' "$B"
    crlf < "$WORK/sig-$1.asc"
    printf '\r\n--%s--\r\n' "$B"
  } > "$OUT/$2"
}
pgp_signed ed pgp-signed-ed.eml
pgp_signed rsa pgp-signed-rsa.eml
# Manipuliert: ein Wort im signierten Teil geändert.
sed 's/Franko,/Frank0,/' "$OUT/pgp-signed-ed.eml" > "$OUT/pgp-signed-ed-tampered.eml"

# PGP/MIME verschlüsselt (RFC 3156, Kap. 4).
pgp_encrypted() { # $1 Absender, $2 Datei, weitere Argumente an gpg
  local from=$1 file=$2; shift 2
  local B="franko-fixture-encrypted"
  q --yes --trust-model always --armor -o "$WORK/enc.asc" "$@" "$WORK/entity"
  {
    head_of "$(name_of "$from")" "Franko Ed <ed@example.org>" "PGP/MIME verschlüsselt" "${file%.eml}@example.org"
    printf 'Content-Type: multipart/encrypted; protocol="application/pgp-encrypted";\r\n boundary="%s"\r\n\r\n' "$B"
    printf 'This is an OpenPGP/MIME encrypted message (RFC 4880 and 3156)\r\n--%s\r\n' "$B"
    printf 'Content-Type: application/pgp-encrypted\r\nContent-Description: PGP/MIME version identification\r\n\r\nVersion: 1\r\n\r\n--%s\r\n' "$B"
    printf 'Content-Type: application/octet-stream; name="encrypted.asc"\r\nContent-Description: OpenPGP encrypted message\r\nContent-Disposition: inline; filename="encrypted.asc"\r\n\r\n'
    crlf < "$WORK/enc.asc"
    printf '\r\n--%s--\r\n' "$B"
  } > "$OUT/$file"
}
pgp_encrypted rsa pgp-encrypted-ed.eml --encrypt -r ed@example.org
pgp_encrypted rsa pgp-encrypted-rsa.eml --encrypt -r rsa@example.org
pgp_encrypted rsa pgp-signed-encrypted.eml --sign -u rsa@example.org --encrypt -r ed@example.org
pgp_encrypted rsa pgp-bzip2.eml --compress-algo bzip2 --encrypt -r ed@example.org

# Inline-PGP (nur lesen): klarsigniert und verschlüsselt im text/plain-Teil.
printf 'Hallo Franko,\nGrüße als Inline-PGP.\n' > "$WORK/inline.txt"
q --yes -u ed@example.org --digest-algo SHA256 --clearsign -o "$WORK/inline.sig" "$WORK/inline.txt"
{
  head_of "Franko Ed <ed@example.org>" "Alice <alice@example.org>" "Inline signiert" "inline-signed@example.org"
  printf 'Content-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: 8bit\r\n\r\n'
  crlf < "$WORK/inline.sig"
} > "$OUT/pgp-inline-signed.eml"
q --yes --trust-model always --armor --encrypt -r ed@example.org -o "$WORK/inline.enc" "$WORK/inline.txt"
{
  head_of "Franko RSA <rsa@example.org>" "Franko Ed <ed@example.org>" "Inline verschlüsselt" "inline-encrypted@example.org"
  printf 'Content-Type: text/plain; charset=us-ascii\r\n\r\n'
  crlf < "$WORK/inline.enc"
} > "$OUT/pgp-inline-encrypted.eml"

# ------------------------------------------------------------------------------------------------
# S/MIME mit OpenSSL: kleine Test-CA, zwei Nutzer (Alice, Bob), ein abgelaufenes Zertifikat.
cd "$WORK"
openssl req -x509 -newkey rsa:2048 -nodes -keyout ca.key -out ca.crt -days 18250 \
  -subj "/CN=Franko S-MIME Test CA" \
  -addext "basicConstraints=critical,CA:TRUE" -addext "keyUsage=critical,keyCertSign,cRLSign" 2>/dev/null
user_cert() { # $1 Name, $2 Adresse, weitere Argumente an openssl x509
  local name=$1 mail=$2; shift 2
  openssl req -newkey rsa:2048 -nodes -keyout "$name.key" -out "$name.csr" \
    -subj "/CN=Franko $name/emailAddress=$mail" 2>/dev/null
  printf 'basicConstraints=CA:FALSE\nkeyUsage=critical,digitalSignature,keyEncipherment\nextendedKeyUsage=emailProtection\nsubjectAltName=email:%s\nsubjectKeyIdentifier=hash\nauthorityKeyIdentifier=keyid\n' "$mail" > "$name.ext"
  openssl x509 -req -in "$name.csr" -CA ca.crt -CAkey ca.key -extfile "$name.ext" -out "$name.crt" "$@" 2>/dev/null
}
user_cert alice alice@example.org -days 18000
user_cert bob bob@example.org -days 18000
user_cert expired old@example.org -not_before 20200101000000Z -not_after 20210101000000Z
cp ca.crt "$OUT/smime-ca.crt"
for n in alice bob expired; do
  cp "$n.crt" "$OUT/smime-$n.crt"
  # Unverschlüsseltes PKCS#8 – nur für die Gegenprobe mit `openssl cms` in den Tests.
  openssl pkey -in "$n.key" -out "$OUT/smime-$n.key"
done
# PKCS#12: aktuelles Format (PBES2, AES-256-CBC, PBKDF2-SHA256, MAC SHA-256) und das alte
# (3DES für den Schlüssel, RC2-40 für die Zertifikate, MAC SHA-1), wie ältere Windows-Exporte.
openssl pkcs12 -export -inkey alice.key -in alice.crt -certfile ca.crt -name "Franko Alice" \
  -passout "pass:$PW" -out "$OUT/smime-alice.p12"
openssl pkcs12 -export -legacy -inkey alice.key -in alice.crt -certfile ca.crt -name "Franko Alice" \
  -passout "pass:$PW" -out "$OUT/smime-alice-legacy.p12"

smime_head() { # $1 From, $2 To, $3 Subject, $4 Message-ID
  printf 'From: %s\r\nTo: %s\r\nSubject: %s\r\nDate: Thu, 17 Dec 2026 10:00:00 +0100\r\nMessage-ID: <%s>\r\n' "$1" "$2" "$3" "$4"
}
# multipart/signed (abgetrennt) mit Kette, SHA-256.
{ smime_head "Alice <alice@example.org>" "Bob <bob@example.org>" "S/MIME signiert" "smime-signed@example.org"
  openssl cms -sign -in entity -signer alice.crt -inkey alice.key -certfile ca.crt -md sha256 | crlf
} > "$OUT/smime-signed.eml"
sed 's/Franko,/Frank0,/' "$OUT/smime-signed.eml" > "$OUT/smime-signed-tampered.eml"
# application/pkcs7-mime; smime-type=signed-data (eingebettet).
{ smime_head "Alice <alice@example.org>" "Bob <bob@example.org>" "S/MIME signiert (opak)" "smime-opaque@example.org"
  openssl cms -sign -nodetach -in entity -signer alice.crt -inkey alice.key -certfile ca.crt -md sha256 | crlf
} > "$OUT/smime-signed-opaque.eml"
# Abgelaufenes Zertifikat.
{ smime_head "Old <old@example.org>" "Bob <bob@example.org>" "S/MIME abgelaufen" "smime-expired@example.org"
  openssl cms -sign -in entity -signer expired.crt -inkey expired.key -certfile ca.crt -md sha256 | crlf
} > "$OUT/smime-signed-expired.eml"
# Verschlüsselt an Alice: RSA PKCS#1 v1.5 und RSA-OAEP, jeweils AES-256-CBC.
{ smime_head "Bob <bob@example.org>" "Alice <alice@example.org>" "S/MIME verschlüsselt" "smime-enveloped@example.org"
  openssl cms -encrypt -in entity -aes-256-cbc alice.crt | crlf
} > "$OUT/smime-enveloped.eml"
{ smime_head "Bob <bob@example.org>" "Alice <alice@example.org>" "S/MIME verschlüsselt (OAEP)" "smime-enveloped-oaep@example.org"
  openssl cms -encrypt -in entity -aes-256-cbc -recip alice.crt -keyopt rsa_padding_mode:oaep | crlf
} > "$OUT/smime-enveloped-oaep.eml"
# Erst signiert (Bob), dann verschlüsselt an Alice.
openssl cms -sign -in entity -signer bob.crt -inkey bob.key -certfile ca.crt -md sha256 | crlf > signed-bob
{ smime_head "Bob <bob@example.org>" "Alice <alice@example.org>" "S/MIME signiert und verschlüsselt" "smime-signed-enveloped@example.org"
  openssl cms -encrypt -in signed-bob -aes-256-cbc alice.crt | crlf
} > "$OUT/smime-signed-enveloped.eml"

echo "Fixtures in $OUT"
