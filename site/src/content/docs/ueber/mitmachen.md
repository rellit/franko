---
title: Mitmachen
description: Fehler melden, Ideen einbringen, an Code und Hilfe mitarbeiten.
sidebar:
  order: 3
---

Franko wird offen auf GitHub entwickelt: [github.com/rellit/franko](https://github.com/rellit/franko).

## Fehler melden und Ideen einbringen

- **Fehler:** Lege ein [Issue](https://github.com/rellit/franko/issues) an. Wie du hilfreiche Angaben sammelst, steht unter [Einen Fehler melden](../../hilfe/fehlerbehebung/#einen-fehler-melden).
- **Ideen:** Ebenfalls als Issue. Beschreibe, was du erreichen willst, nicht nur, wie. Franko soll schlank bleiben; nicht jede Idee passt hinein, aber jede wird gelesen.
- **Sicherheitslücken** meldest du bitte **nicht** öffentlich, sondern über die Funktion „Report a vulnerability“ im Reiter *Security* des Repositorys.

:::caution[Keine echten Mails anhängen]
Hänge an Issues keine echten Mails, Passwörter oder Protokolle mit persönlichen Daten an. Ersetze Namen, Adressen und Inhalte durch Beispiele.
:::

## Hilfe verbessern

Diese Anwenderhilfe liegt im Ordner [`site/`](https://github.com/rellit/franko/tree/main/site) des Repositorys und ist in Markdown geschrieben. Jede Seite ist eine Datei unter `site/src/content/docs/` mit demselben Pfad wie ihre Adresse, die englischen liegen unter `en/`. Tippfehler, unklare Stellen, fehlende Erklärungen – alles willkommen.

## Am Code mitarbeiten

Franko ist in **Rust** mit der Oberflächenbibliothek **Iced** geschrieben. Bevor du loslegst:

1. Lies das [README](https://github.com/rellit/franko#readme) und die Roadmap unter `docs/plan/`.
2. Kündige größere Änderungen in einem Issue an.
3. Neue Abhängigkeiten müssen unter einer freizügigen Lizenz stehen (siehe [Lizenzen](../lizenzen/)); die CI prüft das.
4. Jede Änderung, die Nutzer sehen, bringt die passende Hilfeseite mit.

Mit deinem Beitrag stimmst du zu, dass er unter der MIT-Lizenz veröffentlicht wird.
