---
description: Den nächsten offenen Franko-Meilenstein planen und umsetzen
---

Arbeite am nächsten offenen Meilenstein von Franko. $ARGUMENTS

1. Lies `CLAUDE.md`, `docs/plan/ROADMAP.md` und `docs/plan/TESTSTRATEGIE.md`.
2. Nimm den ersten Meilenstein mit Status „offen“ (oder den in den Argumenten genannten) und lies seine Datei unter `docs/plan/meilensteine/` sowie die dort verlinkten Konzeptabschnitte.
3. Prüfe, ob alle Voraussetzungen erfüllt sind. Fehlt etwas oder ist eine offene Entscheidung betroffen, halte an und frage nach.
4. Lege einen Branch `m<NN>-<kurzname>` an und setze die Status-Spalte in der Roadmap auf „in Arbeit“.
5. Zerlege die Aufgaben in kleine Schritte. Schreibe für jedes Abnahmekriterium zuerst den Test, dann den Code.
6. Aktualisiere die Anwenderhilfe für alles, was Nutzer sehen, und hake umgesetzte Punkte in `docs/plan/HILFE-ANNAHMEN.md` ab. `npm run build` in `site/` muss durchlaufen.
7. Gehe am Ende jedes Abnahmekriterium durch, hake es in der Meilenstein-Datei ab und notiere Abweichungen unter „Offene Punkte“.
8. Fasse zusammen: Was ist fertig, was ist offen, welche Entscheidungen braucht es.
