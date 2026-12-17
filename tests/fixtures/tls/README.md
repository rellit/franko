# Test-Zertifikate (ohne Wert)

Nur für Tests. Die Schlüssel sind öffentlich und dürfen nie außerhalb der Testumgebung benutzt werden.

| Datei | Inhalt |
| --- | --- |
| `ca.crt`, `ca.key` | „Franko Test CA“ (selbstsigniert) – steht in keinem Trust-Store, daher zeigt Franko den Zertifikatsdialog |
| `server-a.crt/.key` | `localhost`, `127.0.0.1`, von der Test-CA; Dovecot „full“ (Ports 10143/10993), Mailpit |
| `server-b.crt/.key` | wie A, anderer Schlüssel; Dovecot „alt“ (Port 12993) – für „anderes Zertifikat → erneuter Dialog“ |
| `expired.crt/.key` | `localhost`, abgelaufen 2021 |
| `wrong-host.crt/.key` | ausgestellt für `wrong.example` |
| `self-signed.crt/.key` | `localhost`, selbstsigniert ohne CA – für „selbstsigniert“ im Zertifikatsdialog |
| `client.crt/.key` | Client-Zertifikat (M13), `CN=franko-client`, EC P-256, PKCS#8, von der Test-CA; Benutzer für SASL EXTERNAL; Dovecot „cert“ (Port 13993) |
| `client-sec1.key` | derselbe Schlüssel als SEC1 (`EC PRIVATE KEY`) |
| `client-enc.key` | derselbe Schlüssel verschlüsselt (PKCS#8, PBES2/AES-256), Passphrase `franko-test` |
| `client.p12` | Zertifikat, Schlüssel und CA als PKCS#12 (AES-256, MAC SHA-256), Passphrase `franko-test` |
| `client-legacy.p12` | dasselbe im alten Verfahren (3DES, MAC SHA-1), wie es ältere Exporte liefern |
| `client-rsa.crt/.key` | Client-Zertifikat mit RSA-2048, Schlüssel im alten PKCS#1-Format (`RSA PRIVATE KEY`) |
| `client-foreign.crt/.key` | selbstsigniertes Client-Zertifikat ohne Test-CA – der Server lehnt es ab |

Server-Zertifikate gelten 800 Tage, die CA 20 Jahre: macOS lehnt TLS-Serverzertifikate mit mehr als 825 Tagen Laufzeit ab, auch von eigenen CAs. Der Test `fixture_certificates_are_valid` (`franko-net`) schlägt 60 Tage vor Ablauf fehl.

Neu erzeugen: `sh generate.sh` (überschreibt alles; Fingerprints sind nirgends fest verdrahtet). Nur die Client-Zertifikate mit der vorhandenen CA: `sh generate-client.sh`.
