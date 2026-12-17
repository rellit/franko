#!/bin/sh
# Erzeugt die Client-Zertifikate der Tests (M13) neu, ausgestellt von der Test-CA (ca.crt/ca.key).
# Nur für Tests – Schlüssel und Passphrasen haben keinen Wert. Passphrase überall: franko-test
set -eu
cd "$(dirname "$0")"
leaf_days=800
pass=pass:franko-test

# EC P-256, CN = Benutzername für SASL EXTERNAL (Dovecot nimmt den commonName).
openssl req -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -keyout client.key -out client.csr \
  -subj "/O=Franko Tests/CN=franko-client"
printf 'extendedKeyUsage=clientAuth\nbasicConstraints=CA:FALSE\nkeyUsage=critical,digitalSignature\n' > client.ext
openssl x509 -req -in client.csr -CA ca.crt -CAkey ca.key -CAcreateserial -out client.crt \
  -extfile client.ext -days $leaf_days
# Derselbe Schlüssel als SEC1 („EC PRIVATE KEY“) und verschlüsselt als PKCS#8 (PBES2, AES-256).
openssl ec -in client.key -out client-sec1.key
openssl pkcs8 -topk8 -in client.key -out client-enc.key -v2 aes-256-cbc -v2prf hmacWithSHA256 \
  -passout $pass
# PKCS#12 modern (AES-256, PBKDF2/SHA-256, MAC SHA-256) und alt (3DES, SHA-1) mit Kette.
openssl pkcs12 -export -in client.crt -inkey client.key -certfile ca.crt -name franko-client \
  -out client.p12 -passout $pass
openssl pkcs12 -export -in client.crt -inkey client.key -certfile ca.crt -name franko-client \
  -out client-legacy.p12 -passout $pass -keypbe PBE-SHA1-3DES -certpbe PBE-SHA1-3DES -macalg sha1

# RSA mit Schlüssel im alten PKCS#1-Format („RSA PRIVATE KEY“).
openssl genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:2048 -out client-rsa.pk8
openssl rsa -in client-rsa.pk8 -traditional -out client-rsa.key
openssl req -new -key client-rsa.key -out client-rsa.csr -subj "/O=Franko Tests/CN=franko-client-rsa"
openssl x509 -req -in client-rsa.csr -CA ca.crt -CAkey ca.key -CAcreateserial -out client-rsa.crt \
  -extfile client.ext -days $leaf_days

# Selbstsigniert, nicht von der Test-CA: Der Server muss es ablehnen.
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -keyout client-foreign.key \
  -out client-foreign.crt -days $leaf_days -subj "/O=Franko Tests/CN=franko-client" \
  -addext "extendedKeyUsage=clientAuth" -addext "basicConstraints=CA:FALSE"

rm -f client.csr client-rsa.csr client.ext client-rsa.pk8 ca.srl
chmod 644 client*.key client*.crt client*.p12
