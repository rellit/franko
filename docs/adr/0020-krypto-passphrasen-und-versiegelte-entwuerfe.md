# 0020 – Krypto in der App: Passphrasen im Schlüsselbund, versiegelte Entwürfe

- **Status:** angenommen
- **Datum:** 2026-12-17
- **Meilenstein:** M12

## Kontext

Das Konzept lässt offen, wie genau private Schlüssel abgelegt werden („im Schlüsselbund des
Betriebssystems oder passphrasegeschützt im Datenverzeichnis“), und sagt nichts zu Entwürfen.
Harte Regeln: Geheimnisse nur im Schlüsselbund oder passphrasegeschützt; entschlüsselte Inhalte nie
in Cache oder Volltextindex; der Server bleibt die Wahrheit (Entwürfe liegen auch im
Entwürfe-Ordner). Ein Entwurf als Antwort auf eine verschlüsselte Mail enthält deren Text als Zitat –
im Klartext abgelegt, wäre er genau der entschlüsselte Inhalt, den die Regel verbietet.

Schlüsselbund-Einträge sind klein und je System verschieden begrenzt (Windows: 2,5 KB je Eintrag);
ein S/MIME-Schlüssel mit Zertifikatkette passt nicht immer hinein.

## Optionen

| Option | Vorteile | Nachteile | Lizenz |
| --- | --- | --- | --- |
| Ganzen privaten Schlüssel im Schlüsselbund | ein Ort | Größenlimits, Export/Sicherung umständlich | – |
| Schlüssel immer passphrasegeschützt im Datenordner, Passphrase (zufällig) im Schlüsselbund | ein Format für alle Systeme, kleine Einträge, ohne Schlüsselbund dieselbe Ablage mit eigener Passphrase | zwei Teile gehören zusammen | – |
| Entwürfe im Klartext wie bisher | einfach | entschlüsselter Text in Cache-DB und auf dem Server | – |
| Entwürfe vertraulicher Mails verschlüsselt an den eigenen Schlüssel („versiegelt“) | Regel eingehalten, andere Clients sehen eine verschlüsselte Mail | ohne Schlüssel kein Wiederherstellen, Suche findet sie nicht | – |

## Entscheidung

Private Schlüssel liegen immer passphrasegeschützt in `<Daten>/keys` (`franko-crypto`-Ablage);
die Passphrase erzeugt Franko zufällig und legt sie unter `franko-crypto:<verfahren>:<Fingerabdruck>`
in den Schlüsselbund. Ohne dauerhaften Schlüsselbund gibt der Nutzer auf der Seite *Schlüssel &
Zertifikate* eine eigene Passphrase vor, die Franko beim Entsperren abfragt (Lesen: Karte mit
**Entsperren**, Senden: Zeile im Verfassen-Fenster); **Passphrase im Schlüsselbund merken** legt sie
nachträglich ab. Entwürfe, bei denen *Verschlüsseln* an ist oder die auf eine verschlüsselte Mail
antworten bzw. sie weiterleiten, werden versiegelt: die lokale Entwurfskopie (JSON und
weitergeleitete Teile) als an den eigenen Schlüssel verschlüsselte MIME-Entität, die Kopie im
Entwürfe-Ordner als normale PGP/MIME- bzw. S/MIME-Mail an den eigenen Schlüssel.

## Folgen

- `franko-secrets` bekommt die Art `CryptoKey`; `Crypto` (franko-app) hält die Ablage und die
  entsperrten Schlüssel nur im Speicher.
- Ein versiegelter Entwurf, der sich nicht öffnen lässt (Schlüssel gelöscht, Ablage fehlt), bleibt
  liegen und wird beim Start übersprungen (Protokoll ohne Inhalt).
- Die Hilfe beschreibt Sicherung (**Mit privatem Schlüssel exportieren**), das Passphrase-Feld ohne
  Schlüsselbund und die versiegelten Entwürfe; das Konzept nennt die Ablage jetzt genau.
