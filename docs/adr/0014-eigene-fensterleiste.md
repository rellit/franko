# 0014 – Eigene Fensterleiste

- **Status:** angenommen
- **Datum:** 2026-12-16
- **Meilenstein:** nach M10 (Wunsch des Maintainers)

## Kontext

Konzept und Design-Regel 8 sahen die Titelleiste des Betriebssystems vor (Snap-Layouts unter Windows, Tiling unter
Linux). Unter Wayland zeichnet winit ohne Server-Dekoration aber eine eigene, grobe Ersatzleiste, die nicht zu Franko
passt, und auch unter Windows und X11 wirkt die Systemleiste über der Aktionsleiste wie eine zweite Kopfzeile. Der
Maintainer möchte eine eigene Fensterleiste mit Minimieren, Maximieren und Schließen.

## Optionen

| Option | Vorteile | Nachteile | Lizenz |
| --- | --- | --- | --- |
| Systemleiste behalten | Snap-Layouts, gewohnt | doppelte Kopfzeile, unter Wayland die Ersatzleiste von winit | – |
| Eigene Leiste über allem (36 px) | einfach | noch eine Zeile mehr | – |
| **Eigene Steuerung in der vorhandenen Kopfzeile** | eine Zeile, ruhig; leere Flächen ziehen das Fenster | Snap-Layout-Menü von Windows 11 entfällt (Win+Pfeile und Ziehen an den Rand gehen weiter) | – |

## Entscheidung

Franko-Fenster haben keine Systemdekoration. Im Hauptfenster sitzen Minimieren, Maximieren und Schließen rechts in der
Aktionsleiste; deren leere Fläche und der Kopf der Ordnerleiste ziehen das Fenster, ein Doppelklick maximiert. Die
übrigen Fenster (Einstellungen, Konto hinzufügen, Mail, Verfassen) bekommen eine schlanke Leiste mit Titel und
denselben Knöpfen. An den Rändern lässt sich die Größe ziehen (`window::drag_resize`). Ein 1-px-Rahmen in der
Farbe `windowFrame` grenzt das Fenster von den darunterliegenden ab, weil ohne Systemdekoration weder Rahmen noch
Schatten da sind; maximiert entfällt er (Nachtrag nach Rückmeldung des Maintainers). Unter macOS bleiben die
Ampelknöpfe des Systems (transparente Titelleiste, Inhalt bis oben), dort zeichnet Franko keine eigenen Knöpfe. Wer
lieber die Leiste des Systems hat (z. B. mit einem Tiling-Fenstermanager), schaltet unter **Darstellung →
Fensterleiste des Systems** um; das wirkt sofort (`window::toggle_decorations`).

## Folgen

- Konzept (Layout-Varianten) und Design-Regel 8 angepasst.
- Neue Einstellung `appearance.system-titlebar` (Vorgabe aus).
- Neues Farb-Token `windowFrame` (hell `#A3A29B`, dunkel `#4E4E56`). Einen Schatten zeichnet Franko nicht: Dafür
  bräuchte es ein durchsichtiges Fenster mit Innenabstand, das nicht jeder Compositor kann.
- Hilfe: `erste-schritte/oberflaeche.md`.
