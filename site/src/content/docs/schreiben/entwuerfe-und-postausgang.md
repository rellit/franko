---
title: Entwürfe und Postausgang
description: Wie Franko Entwürfe sichert und Mails auch ohne Verbindung zuverlässig verschickt.
sidebar:
  order: 5
---

## Entwürfe

Franko sichert, was du schreibst, laufend auf deinem Rechner – ein Absturz oder Stromausfall kostet dich höchstens ein paar Sekunden Text. Beim Schließen des Fensters und in regelmäßigen Abständen legt Franko den Entwurf außerdem auf dem Server ab, im Standardziel der Rolle [Entwürfe](../../ordnen/sonderordner/). So findest du ihn auch auf deinen anderen Geräten.

- **Entwurf fortsetzen:** Öffne die Rolle **Entwürfe** und doppelklicke auf den Entwurf. Er öffnet sich im Verfassen-Fenster; beim Senden entfernt Franko die Fassung auf dem Server.
- **Entwurf verwerfen:** Schließe das Verfassen-Fenster und wähle **Verwerfen**, oder lösche den Entwurf in der Rolle Entwürfe.
- **Nach einem Absturz** öffnet Franko beim nächsten Start alle Fenster wieder, die noch offen waren – mit Text und Anhängen.

Hat ein Konto keine Rolle Entwürfe, bleibt der Entwurf nur auf deinem Rechner und öffnet sich beim nächsten Start wieder.

## Gesendet

Nach dem Senden legt Franko eine Kopie im Standardziel der Rolle **Gesendet** ab. Manche Server (z. B. bei großen Anbietern) tun das selbst – dann hättest du jede Mail doppelt. Schalte die Kopie in diesem Fall ab: **Einstellungen → Konten →** Konto **→ Kopie in Gesendet ablegen**.

## Postausgang

Kann Franko eine Mail nicht sofort senden – weil du offline bist oder der Server nicht antwortet –, landet sie im **Postausgang**. Er erscheint im Ordnerbaum, sobald er etwas enthält. Franko versucht es automatisch erneut, sobald eine Verbindung besteht. Jede Mail wird dabei genau einmal verschickt.

Bis zur nächsten Verbindung wartet Franko zunächst eine halbe Minute, dann immer länger, höchstens zehn Minuten. Meldet sich das Konto wieder, versucht Franko es sofort.

Schlägt der Versand dauerhaft fehl (etwa weil der Server die Mail ablehnt), markiert Franko sie im Postausgang mit der Fehlermeldung des Servers. Klicke im Ordnerbaum auf **Postausgang**; jede Mail hat dort drei Knöpfe:

- **Jetzt senden** versucht es sofort noch einmal.
- **Bearbeiten** holt die Mail zurück ins Verfassen-Fenster – zum Korrigieren und erneuten Senden.
- **Löschen** verwirft sie (nach einer Rückfrage).

:::note
Bricht die Verbindung genau in dem Moment ab, in dem der Server die Mail annimmt, weiß Franko nicht, ob sie angekommen ist. Statt sie womöglich doppelt zu verschicken, lässt Franko sie dann mit dem Hinweis „Versand unterbrochen“ im Postausgang stehen. Dasselbe gilt, wenn Franko während des Sendens beendet wurde. Prüfe in Gesendet bzw. beim Empfänger, ob sie da ist, und sende sie bei Bedarf mit **Jetzt senden**.
:::

## Senden verzögern

Unter **Einstellungen → Schreiben → Senden verzögern** stellst du eine Wartezeit von einigen Sekunden ein. Während dieser Zeit zeigt Franko unten „Mail wird gesendet – **Rückgängig**“. Ein Klick holt die Mail zurück ins Verfassen-Fenster. Zur Wahl stehen 5, 10, 20 oder 30 Sekunden; standardmäßig ist die Verzögerung aus.
