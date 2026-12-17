#!/bin/sh
# Erzeugt die Test-Zertifikate neu. Nur für Tests – die Schlüssel haben keinen Wert.
set -eu
cd "$(dirname "$0")"
# CA lange, Server-Zertifikate höchstens 825 Tage: macOS lehnt längere TLS-Serverzertifikate ab,
# auch von eigenen CAs (Apple, „Requirements for trusted certificates in iOS 13 and macOS 10.15“).
# Der Test `fixture_certificates_are_valid` warnt 60 Tage vor Ablauf.
days=7300
leaf_days=800
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -keyout ca.key -out ca.crt \
  -days $days -subj "/O=Franko Tests/CN=Franko Test CA" \
  -addext "basicConstraints=critical,CA:TRUE" -addext "keyUsage=critical,keyCertSign,cRLSign"
leaf() { # name san [extra x509 options]
  name=$1; san=$2; shift 2
  openssl req -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -keyout "$name.key" -out "$name.csr" \
    -subj "/O=Franko Tests/CN=${name}"
  printf 'subjectAltName=%s\nextendedKeyUsage=serverAuth\nbasicConstraints=CA:FALSE\n' "$san" > "$name.ext"
  openssl x509 -req -in "$name.csr" -CA ca.crt -CAkey ca.key -CAcreateserial -out "$name.crt" \
    -extfile "$name.ext" "$@"
  rm -f "$name.csr" "$name.ext"
}
leaf server-a "DNS:localhost,IP:127.0.0.1" -days $leaf_days
leaf server-b "DNS:localhost,IP:127.0.0.1" -days $leaf_days
leaf wrong-host "DNS:wrong.example" -days $leaf_days
leaf expired "DNS:localhost,IP:127.0.0.1" -not_before 20200101000000Z -not_after 20210101000000Z
# Selbstsigniertes Server-Zertifikat ohne CA (für „selbstsigniert“ im Dialog)
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -keyout self-signed.key \
  -out self-signed.crt -days $leaf_days -subj "/O=Franko Tests/CN=localhost" \
  -addext "subjectAltName=DNS:localhost,IP:127.0.0.1" -addext "extendedKeyUsage=serverAuth" \
  -addext "basicConstraints=CA:FALSE"
rm -f ca.srl
chmod 644 *.key *.crt
# Client-Zertifikate (M13) von derselben CA
sh ./generate-client.sh
