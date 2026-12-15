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

Neu erzeugen: `sh generate.sh` (überschreibt alles; danach Tests anpassen, falls Fingerprints fest verdrahtet sind).
