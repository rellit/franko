# 0005 – Virtualisierte Nachrichtenliste

- **Status:** angenommen
- **Datum:** 2026-12-15
- **Meilenstein:** M01

## Kontext

Zielwert aus dem Konzept: Ordner mit 100.000 Mails flüssig scrollen. Iced 0.14 hat kein
virtualisiertes Listen-Widget; `scrollable` mit einer `column` legt jede Zeile als Widget an.

Spike: `spikes/virtual-list`. Das Programm scrollt selbst (erst gleichmäßig 40 px pro Bild, dann
Sprünge an zufällige Stellen), misst Bildabstände und `view()`-Zeiten und beendet sich
(`cargo run --release -p spike-virtual-list`, `MODE=naive` zum Vergleich). Zeilenhöhe 62 px
(`sizes.listRowTwoLine`), Fenster 1440 × 900.

## Messwerte

Linux (Wayland), Ryzen 7 5800X, Radeon RX 580, Release-Build:

| Variante | Zeilen | Bilder/s | Bildabstand p95 / max | Sprung bis nächstes Bild p95 | `view()` p95 | RSS |
| --- | --- | --- | --- | --- | --- | --- |
| **virtuell, wgpu** | 100.000 | 59,6 (vsync) | 16,9 / 20,0 ms | 16,1 ms | 0,01 ms | 135 MiB |
| **virtuell, tiny-skia** | 100.000 | 59,6 (vsync) | 16,9 / 30,6 ms | 10,4 ms | 0,01 ms | 54 MiB |
| alle Zeilen in `column` | 10.000 | 6,2 | 60 / 3.441 ms | – | 4,6 ms | 430 MiB |
| alle Zeilen in `column` | 100.000 | < 1 | – | 270 ms | 74 ms | 3.359 MiB |

## Optionen

| Option | Vorteile | Nachteile | Lizenz |
| --- | --- | --- | --- |
| A: alle Zeilen als Widgets | trivial | ab ca. 5.000 Zeilen unbrauchbar (siehe Messung) | – |
| **B: `scrollable` + Abstandshalter + nur sichtbare Zeilen** | nur Iced-Bordmittel; `on_scroll` liefert Versatz und Höhe; konstant ca. 20 Widgets; Sprünge über `operation::scroll_to` | feste Zeilenhöhe je Dichte nötig; Scrollposition liegt im Zustand der App | – |
| C: eigenes Widget mit `canvas` | volle Kontrolle über Zeichnen | Text, Fokus, Barrierefreiheit, Auswahl selbst bauen | – |

## Entscheidung

Die Nachrichtenliste ist ein **virtualisiertes `scrollable`** (B): oben und unten ein `space` mit der
Höhe der nicht sichtbaren Zeilen, dazwischen nur die sichtbaren Zeilen plus Puffer; die Zeilenhöhe
ist je Dichte fest (Token `listRowTwoLine`/`listRowOneLine`).

## Folgen

- Das Listen-Widget aus dem Spike wird in M04 (Lesen) als `ui::virtual_list` übernommen und mit
  Unit-Tests für die Indexberechnung (erste/letzte sichtbare Zeile, Ränder) versehen.
- Threads: ein- und ausgeklappte Threads ändern nur die Zeilenanzahl, nicht die Zeilenhöhe.
- Tastaturnavigation (↑/↓, Bild auf/ab) scrollt per `operation::scroll_to`, damit die Auswahl
  sichtbar bleibt.

## Nachtrag M06 (Threads)

Abweichend von „Threads ändern nur die Zeilenanzahl“: Mails einer aufgeklappten Konversation stehen
wie im Mockup einzeilig (`listRowOneLine`) unter der zweizeiligen Thread-Zeile. Die Liste rechnet
deshalb mit Präfixsummen der Zeilenhöhen (`virtual_list::offsets`, `visible_at`, `show_at`,
`view_at`); ohne aufgeklappte Konversation sind alle Zeilen gleich hoch. Die Präfixsummen werden
nur beim Laden, Auf- und Zuklappen neu gebaut (O(n), bei 100.000 Zeilen unter einer Millisekunde),
die sichtbaren Zeilen findet eine binäre Suche. Konstant bleibt: nur die sichtbaren Zeilen plus
Puffer sind Widgets.
