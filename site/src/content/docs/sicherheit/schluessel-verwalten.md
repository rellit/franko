---
title: Schlüssel verwalten
description: Eigene OpenPGP-Schlüssel und S/MIME-Zertifikate einrichten, fremde Schlüssel übernehmen und prüfen.
sidebar:
  order: 3
---

Alle Schlüssel und Zertifikate findest du an einer Stelle: **Einstellungen → Schlüssel & Zertifikate**. Oben stehen unter **EIGENE SCHLÜSSEL** deine Schlüssel mit privatem Teil, darunter unter **SCHLÜSSEL ANDERER** die Schlüssel deiner Kommunikationspartner und unter **ANGEBOTENE SCHLÜSSEL** Schlüssel, die mit Mails kamen und noch auf dein Ja warten. Jede Karte zeigt Name und Adresse, das Verfahren, den Fingerabdruck, den Algorithmus und wie lange der Schlüssel gilt – **Läuft bald ab** und **Abgelaufen** stehen in Warnfarbe.

## Eigener OpenPGP-Schlüssel

- **Neu erzeugen:** Identität in der Auswahlliste wählen, dann **Schlüssel erzeugen**. Franko erzeugt einen modernen Schlüssel (Ed25519/Cv25519) für die Adresse dieser Identität. Er gilt drei Jahre und lässt sich dann [verlängern](#gültigkeit-verlängern-und-widerrufen). Gleich danach bietet Franko neben der Meldung **Veröffentlichen …** an.
- **Importieren:** **Importieren …** und eine Schlüsseldatei wählen (z. B. aus GnuPG exportiert mit `gpg --export-secret-keys --armor`). Ist die Datei mit einer Passphrase geschützt, fragt Franko danach.

Gib deinen **öffentlichen** Schlüssel an Menschen weiter, die dir verschlüsselt schreiben wollen: **Öffentlichen Schlüssel exportieren** speichert ihn als `.asc`-Datei, **An Mail anhängen** öffnet eine neue Mail mit dem Schlüssel als Anhang.

Meist ist das gar nicht nötig: Franko schickt deinen öffentlichen Schlüssel mit jeder Mail unsichtbar im Mailkopf mit (Autocrypt), auf Wunsch zusätzlich als Anhang. Das stellst du an der [Identität](../../schreiben/identitaeten-und-signaturen/) ein.

## Eigenes S/MIME-Zertifikat

S/MIME-Zertifikate erhältst du von einer Zertifizierungsstelle oder deiner IT-Abteilung, meist als PKCS#12-Datei (`.p12` oder `.pfx`) mit Passwort. Wähle **Importieren …**, die Datei und gib das Passwort ein. Eine PEM-Datei, die Zertifikat und ungeschützten privaten Schlüssel zusammen enthält, geht auch.

Eigene S/MIME-Schlüssel müssen RSA-Schlüssel sein. **Zertifikat exportieren** speichert dein Zertifikat ohne privaten Schlüssel, etwa für Kollegen.

## Wo private Schlüssel liegen

Private Schlüssel liegen in Frankos Datenordner, immer mit einer Passphrase geschützt. Die Passphrase legt Franko im Schlüsselbund deines Systems ab und entsperrt den Schlüssel damit von selbst.

Gibt es keinen Schlüsselbund, steht auf der Seite ein Feld **Passphrase**: Damit schützt Franko neue eigene Schlüssel, und es fragt sie ab, sobald du eine verschlüsselte Mail liest oder signiert sendest.

:::caution[Sicherung]
Ohne deinen privaten Schlüssel kannst du an dich verschlüsselte Mails nie wieder lesen. Bewahre eine Sicherungskopie an einem sicheren Ort auf: **Mit privatem Schlüssel exportieren**, eine Passphrase für die Sicherung wählen, **Exportieren**. Die Passphrase brauchst du beim Einspielen.
:::

## Eigenen Schlüssel veröffentlichen

Mit Autocrypt bekommt jeder deinen Schlüssel, dem du schreibst. Damit dir auch andere verschlüsselt schreiben können, veröffentlichst du ihn in Verzeichnissen: **Veröffentlichen …** auf der Karte deines Schlüssels öffnet eine Auswahl.

| Ziel | Vorgabe | Was passiert |
| --- | --- | --- |
| **keys.openpgp.org** | an | Franko lädt den Schlüssel hoch und bittet um Bestätigung deiner Adressen. Der Dienst schickt dir je Adresse eine Mail; erst danach findet man den Schlüssel über die Adresse. |
| **Web Key Directory deines Anbieters** | an, wenn es ihn gibt | Bietet dein Mailanbieter einen Web Key Service an, schickt Franko ihm den Schlüssel verschlüsselt per Mail (über den Postausgang der Identität). Der Anbieter antwortet mit einer Bestätigungsanfrage. Ohne Web Key Service ist der Haken ausgegraut. |
| **keys.mailvelope.com** | aus | Wie keys.openpgp.org, ebenfalls mit Bestätigung per Mail. |
| **keyserver.ubuntu.com** | aus | Klassischer Schlüsselserver ohne Bestätigung. Von diesem Server lässt sich der Schlüssel nie mehr löschen. |

**Veröffentlichen** lädt hoch. Die Bestätigungen erledigst du in Franko:

- In der Mail von keys.openpgp.org oder keys.mailvelope.com steht über dem Text eine Leiste mit **Adresse bestätigen**. Der Knopf öffnet den Bestätigungslink im Browser. Die Leiste erscheint nur, wenn die Mail deinen Schlüssel nennt: Fordert jemand mit deiner Adresse eine Bestätigung für einen anderen Schlüssel an, bietet Franko sie nicht an – klick den Link dann auch nicht.
- In der Bestätigungsanfrage deines Anbieters steht **Veröffentlichung bestätigen**. Franko schickt die Antwort verschlüsselt per Mail zurück; kurz darauf liefert das Web Key Directory deinen Schlüssel aus.

Auf der Karte steht, wo der Schlüssel liegt, etwa „keys.openpgp.org · anna@example.org: Bestätigung ausstehend“ oder „veröffentlicht“. Sobald eine Adresse bei keys.openpgp.org (oder keys.mailvelope.com) bestätigt ist, nennen signierte Mails von dieser Adresse in der Kopfzeile `OpenPGP:` die Fundstelle.

Verlängerst du den Schlüssel, fügst eine Adresse hinzu oder widerrufst ihn, lädt Franko den neuen Stand von selbst an dieselben Ziele hoch. Neue Adressen musst du dort wieder bestätigen, beim Web Key Service auch jede neue Fassung.

:::note[Was die Dienste erfahren]
Beim Veröffentlichen bekommen die gewählten Dienste deinen öffentlichen Schlüssel mit seinen Adressen – das ist der Zweck. keys.openpgp.org und keys.mailvelope.com zeigen Adressen erst nach deiner Bestätigung und löschen sie auf Wunsch wieder; keyserver.ubuntu.com zeigt alles sofort und für immer.
:::

### Web Key Directory für die eigene Domain

Betreibst du die Website deiner Maildomain selbst, richtest du das Web Key Directory dort ein: **WKD-Dateien exportieren** fragt nach einem Ordner und legt darin für jede Adresse des Schlüssels die Dateien für beide Methoden ab:

- `openpgpkey.<domain>/.well-known/openpgpkey/<domain>/hu/<hash>` und `policy` daneben – die erweiterte Methode mit eigener Subdomain `openpgpkey.<domain>`,
- `<domain>/.well-known/openpgpkey/hu/<hash>` und `policy` daneben – die direkte Methode.

Lade den Inhalt des passenden Ordners ins Wurzelverzeichnis der Website, erreichbar über HTTPS. Dann finden Franko, GnuPG (`gpg --locate-keys`) und andere Programme deinen Schlüssel.

## Gültigkeit verlängern und widerrufen

Neue Schlüssel gelten drei Jahre. 30 Tage vor dem Ablauf erscheint auf der Karte und im Verfassen-Fenster der Hinweis „Dein Schlüssel läuft am … ab“. **Gültigkeit verlängern …** bietet **1 Jahr**, **2 Jahre** oder **3 Jahre** ab heute an. Franko verlängert Schlüssel und Unterschlüssel und aktualisiert die Veröffentlichung; wer deinen Schlüssel schon hat, bekommt die neue Gültigkeit mit deiner nächsten Mail (Autocrypt) oder aus dem Verzeichnis.

Beim Erzeugen und beim Import eines privaten Schlüssels legt Franko ein **Widerrufszertifikat** ab: `openpgp/<Fingerabdruck>.rev.asc` im Datenordner. **Widerrufen …** fragt auf der Karte nach dem Grund – **Kompromittiert**, **Ersetzt** oder **Nicht mehr genutzt** –, erst **Endgültig widerrufen** führt es aus. Das lässt sich nicht rückgängig machen:

- Der Schlüssel signiert nicht mehr und wird nicht mehr per Autocrypt mitgeschickt.
- Franko verteilt den Widerruf an alle Ziele, an denen der Schlüssel veröffentlicht ist.
- An dich verschlüsselte Mails kannst du weiterhin lesen.

Lässt sich der private Schlüssel gerade nicht entsperren – kein Schlüsselbund und keine Passphrase eingegeben –, widerruft Franko mit dem abgelegten Widerrufszertifikat, dann ohne Grund.

## Adresse hinzufügen

Hat ein Konto mehrere Identitäten und fehlt eine ihrer Adressen in deinem Schlüssel, steht auf der Karte „Im Schlüssel fehlt ‹Adresse›.“ mit **Adresse hinzufügen**. Franko ergänzt eine User-ID für diese Adresse; danach signiert der Schlüssel auch für sie und kommt mit ihren Mails mit. Ist der Schlüssel veröffentlicht, lädt Franko ihn neu hoch – die neue Adresse bestätigst du wie oben.

## Auf ein anderes Gerät übertragen

Um deinen Schlüssel auf einem anderen Rechner zu nutzen – in Franko oder einem anderen Programm mit Autocrypt –, wähle **Auf anderes Gerät übertragen …**. Franko legt eine „Autocrypt Setup Message“ in deinen Posteingang: eine Mail an dich selbst, die den privaten Schlüssel verschlüsselt enthält. Dazu zeigt Franko einmalig einen **Setup-Code** aus 36 Ziffern. Schreib ihn dir auf; nach **Fertig** ist er nicht mehr zu sehen.

Auf dem anderen Gerät öffnest du die Mail. Über dem Text steht eine Leiste mit einem Feld für den Code und **Schlüssel einrichten**; gibt es dort keinen Schlüsselbund, wählst du im zweiten Feld eine Passphrase für den Schlüssel. Bindestriche und Leerzeichen im Code spielen keine Rolle. Ein falscher Code ändert nichts. Ist der Schlüssel eingerichtet, kannst du die Mail löschen.

:::caution
Wer die Mail und den Setup-Code hat, hat deinen privaten Schlüssel. Gib den Code nicht weiter und tippe ihn nur auf deinen eigenen Geräten ein.
:::

## Schlüssel anderer

Franko sammelt Schlüssel deiner Kommunikationspartner auf mehreren Wegen:

- **Aus signierten Mails:** S/MIME-Zertifikate, die in einer gültigen Signatur stecken, übernimmt Franko.
- **Mit Mails mitgeschickt:** Viele Mailprogramme senden ihren OpenPGP-Schlüssel unsichtbar im Mailkopf mit (Autocrypt) oder hängen ihn an. Franko merkt ihn sich beim Öffnen der Mail als Angebot – siehe [Mitgeschickte Schlüssel](#mitgeschickte-schlüssel).
- **Aus Schlüsselverzeichnissen:** Beim Verfassen, für neue Kontakte und auf Klick sucht Franko in den Verzeichnissen, die du gewählt hast – siehe [Schlüsselverzeichnisse](#schlüsselverzeichnisse).
- **Manuell:** **Importieren …** und eine Schlüsseldatei wählen, etwa einen Schlüssel, den dir jemand als Anhang geschickt hat.

## Mitgeschickte Schlüssel

Einen Schlüssel, der mit einer Mail kam, übernimmt Franko nicht ungefragt – sonst könnte jeder, der eine Mail unter fremdem Namen schickt, einen eigenen Schlüssel unterschieben. Stattdessen steht über der Mail eine Leiste „‹Name› hat einen OpenPGP-Schlüssel mitgeschickt.“ mit dem Fingerabdruck und zwei Knöpfen:

- **Schlüssel übernehmen** – ab jetzt verschlüsselt Franko an diesen Schlüssel und prüft Signaturen damit; das Siegel wird grün.
- **Nicht übernehmen** – die Leiste verschwindet, und derselbe Schlüssel wird nicht noch einmal angeboten. Gleich danach holt **Rückgängig** das Angebot zurück.

Bis du ihn übernimmst, zeigt das Siegel einer damit signierten Mail Gelb, und die Details sagen „Schlüssel nicht übernommen“. Alle offenen Angebote stehen außerdem auf dieser Seite unter **ANGEBOTENE SCHLÜSSEL**, mit Herkunft, Datum und denselben Knöpfen, und im Verfassen-Fenster, sobald du einem solchen Empfänger verschlüsselt schreiben willst.

Franko findet mitgeschickte Schlüssel

- im Mailkopf (Autocrypt),
- als angehängte Schlüsseldatei (`.asc` bzw. `application/pgp-keys`), wenn sie zur Absenderadresse passt,
- in verschlüsselten Mails an mehrere Empfänger: Darin stecken oft die Schlüssel der übrigen Empfänger (Autocrypt-Gossip), damit alle einander verschlüsselt antworten können. Franko liest sie nur aus Mails mit gültiger Signatur.

Wie Franko damit umgeht, stellst du auf dieser Seite unter **Schlüssel aus Mails** ein:

| Wahl | Wirkung |
| --- | --- |
| *Nachfragen* (Vorgabe) | Wie oben: Angebot mit Leiste im Mailkopf |
| *Automatisch übernehmen* | Der erste Schlüssel für eine Adresse gilt sofort („Vertrauen beim ersten Kontakt“). Ein **anderer** Schlüssel für eine bekannte Adresse wird weiterhin nur angeboten |
| *Nie* | Franko übernimmt keine Schlüssel aus Mails und merkt sich auch keine Angebote |

Eine neue Fassung eines Schlüssels, den du schon hast – etwa mit verlängerter Gültigkeit oder einem Widerruf –, führt Franko ohne Nachfrage zusammen. Schickt jemand einen **anderen** Schlüssel als den bekannten, sagt die Leiste das ausdrücklich („… einen anderen OpenPGP-Schlüssel mitgeschickt als den bisher bekannten“). Vergleiche dann besser den Fingerabdruck, bevor du ihn übernimmst.

Aus fremden Schlüsseln entfernt Franko beim Übernehmen und Importieren Beglaubigungen durch Dritte und Fotos. Sehr große Schlüssel (über 256 KB, im Mailkopf über 32 KB) lehnt es ab. Schlüssel, die Franko schon vor dieser Version kannte, gelten weiter als übernommen.

## Schlüsselverzeichnisse

Unter **SCHLÜSSELVERZEICHNISSE** wählst du, wo Franko öffentliche Schlüssel sucht. Franko fragt sie immer in dieser Reihenfolge; der erste Treffer gilt.

| Verzeichnis | Vorgabe | Was es tut |
| --- | --- | --- |
| **Web Key Directory** | an | Fragt beim Mailanbieter der Adresse nach (`openpgpkey.<domain>`, dann `<domain>`) – bestätigt die Adresse. |
| **DNS (DANE)** | an | Liest den Schlüssel aus dem DNS der Domain. Franko nimmt ihn nur, wenn die DNSSEC-Signatur geprüft ist – bestätigt die Adresse. |
| **keys.openpgp.org** | an | Öffentlicher Schlüsselserver. Zeigt nur Adressen, die ihr Inhaber per Mail bestätigt hat. |
| **keys.mailvelope.com** | aus | Schlüsselserver von Mailvelope, ebenfalls nur mit bestätigten Adressen. |
| **keyserver.ubuntu.com** | aus | Klassischer Schlüsselserver (HKP), der Adressen nicht prüft. Franko fragt ihn deshalb nur nach einem Fingerabdruck, nie nach einer Adresse. |

**Was Franko mit einem Treffer macht:** Findet Franko einen Schlüssel **über die Adresse** (WKD, DANE, keys.openpgp.org, keys.mailvelope.com), gilt er sofort als übernommen – diese Verzeichnisse bürgen dafür, dass der Schlüssel zur Adresse gehört. Franko behält dabei nur die User-ID dieser Adresse. Kennt Franko für die Adresse schon einen anderen, noch gültigen Schlüssel, ersetzt es ihn nicht still, sondern bietet den neuen an. Treffer **über einen Fingerabdruck** (etwa für den Schlüssel einer Signatur) sind immer nur Angebote, und Franko nimmt nur einen Schlüssel, der genau diesen Fingerabdruck hat.

Gesucht wird

- mit **Automatisch suchen** (Vorgabe an): beim Verfassen für Empfänger, für die Franko keinen Schlüssel kennt, und wenn du einen Kontakt anlegst oder importierst. Dieselbe Adresse fragt Franko höchstens alle sechs Stunden.
- auf Klick: **Schlüssel suchen** im Verfassen-Fenster fragt alle gewählten Verzeichnisse, auch wenn gerade erst gesucht wurde; **Suchen** im Kontakt sucht für dessen Adressen.
- im Siegel einer Mail, deren Schlüssel fehlt („Nicht prüfbar – Schlüssel fehlt“): **Schlüssel suchen** fragt zuerst nach der Absenderadresse und dann nach dem Fingerabdruck aus der Signatur.

**Schlüssel regelmäßig aktualisieren** (Vorgabe an) holt etwa einmal pro Woche neue Ablaufdaten und Widerrufe für die Schlüssel anderer, die du übernommen hast – einzeln und zu zufälligen Zeiten, damit die Abfragen kein Muster ergeben. Kam ein Schlüssel aus dem Web Key Directory, fragt Franko dort; sonst bei keys.openpgp.org nach seinem Fingerabdruck.

:::note[Was die Verzeichnisse erfahren]
Jede Suche verrät dem Verzeichnis die gesuchte Adresse bzw. den Fingerabdruck und deine IP-Adresse, ein Web Key Directory dem Mailanbieter des Empfängers. Franko sendet dabei keine Cookies und keinen Referrer. Willst du das nicht, schalte **Automatisch suchen** aus und suche nur auf Klick – oder wähle die Verzeichnisse ab.
:::

## Vertrauen

**OpenPGP:** Den ersten Schlüssel, den du für eine Adresse übernimmst, importierst oder in einem Verzeichnis findest, merkt sich Franko („Vertrauen beim ersten Kontakt“). Ändert er sich später, zeigt das Siegel Gelb, bis du **Neuen Schlüssel annehmen** wählst. Willst du ganz sicher sein, vergleiche den **Fingerabdruck** mit deinem Gegenüber, etwa am Telefon, und klicke auf **Als überprüft markieren** – hier oder in den Details des Siegels. **Überprüfung zurücknehmen** macht das rückgängig.

**S/MIME:** Zertifikate prüft Franko gegen die Zertifizierungsstellen deines Systems. Zertifikate ohne anerkannte Stelle, etwa aus der eigenen Firma, kannst du mit **Zertifikat vertrauen** annehmen; **Nicht mehr vertrauen** nimmt das zurück. Sperrlisten (CRL) und OCSP fragt Franko nicht ab.

## Schlüssel löschen

**Löschen** fragt auf der Karte nach, weil es sich nicht rückgängig machen lässt; erst **Endgültig löschen** entfernt den Schlüssel. Bei einem eigenen Schlüssel löscht Franko auch seine Passphrase aus dem Schlüsselbund – sichere ihn vorher, wenn du an dich verschlüsselte Mails noch lesen willst.

:::note
Smartcards und Hardware-Token (z. B. YubiKey) sowie eine Anbindung an GnuPG unterstützt Franko in Version 1 nicht.
:::
