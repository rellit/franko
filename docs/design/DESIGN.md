# Franko – Design

Ruhige Flächen, **Petrol als einziger Akzent**, Kontofarben nur als Streifen, Punkt und Chip – und genau eine Aktionsleiste. Alle Layout-Varianten bestehen aus denselben drei Bausteinen: Ordnerleiste, Liste, Vorschau.

- **Editierbare Canvas:** [Franko – Design](https://claude.ai/artifact/UAC8ffRTd5JkAvPu1rG8BZ) (Quelle der Screens)
- **Screens als PNG:** [`screens/`](screens/) (2× Auflösung)
- **Screens als HTML:** [`mockups/`](mockups/) – im Browser öffnen; Inline-Styles zeigen exakte Abstände und Farben
- **Tokens:** [`tokens.json`](tokens.json) – verbindliche Farben, Schriftgrößen, Maße für das Iced-Theme
- **Diagramme:** [`diagramme/`](diagramme/) – Rollen-Modell und Architektur

## Screens

| Screen | Datei | Zeigt |
| --- | --- | --- |
| Hauptfenster hell | `franko-hauptfenster-hell.png` | Ordnerleiste links, Liste mit Threads, Vorschau einer Konversation mit S/MIME-Siegel, Aktionsleiste mit eigenen Verschiebe-Knöpfen |
| Hauptfenster dunkel | `franko-hauptfenster-dunkel.png` | Liste und Vorschau untereinander, Ordnerleiste rechts, Rolle „Gesendet“ mit Spalte *Ordner*, verschlüsselte Mail, Rückgängig-Leiste |
| Verfassen | `franko-verfassen.png` | Markdown-Modus, Rechtschreibvorschläge, Signieren/Verschlüsseln (OpenPGP), fehlender Schlüssel |
| Sonderordner | `franko-sonderordner.png` | Rollen mit mehreren Quellordnern und Default-Ziel, Einstellungs-Navigation |
| About | `franko-about.png` | Version, Diagnose kopieren, durchsuchbare Lizenzliste |
| Gestaltung | `franko-gestaltung.png` | Farben hell/dunkel, Kontofarben, Schriftskala, Bausteine, Maße |

Alle Namen, Adressen und Inhalte in den Mockups sind erfunden.

## Regeln

1. **Ein Akzent.** Petrol (`#0B6B74` hell, `#177C85` Knopf / `#7CCFD4` Text dunkel) nur für Primärknopf, Auswahl, Ungelesen-Punkt, Links und Fokus. Keine weiteren Akzentfarben.
2. **Kontofarben** (8 Vorgaben, frei wählbar) erscheinen nur als 3-px-Streifen links in Listenzeilen, als Punkt im Ordnerbaum und als Chip. Nie als Fläche. Petrol ist keine Kontofarbe.
3. **Status-Farben** nur für Bedeutung: Grün = Signatur gültig, Gelb = Warnung (z. B. Schlüssel fehlt), Rot = ungültig/Fehler.
4. **Schrift:** Inter, Basisgröße 14 px (bewusst größer als in IDEs). Ziffern tabellarisch nur in Zeit-/Datumsspalten.
5. **Icons:** Lucide (ISC), Strich 1,75 px, 16–18 px, immer mit Tooltip bzw. Accessible Name, wenn ohne Text. Tooltips erscheinen nach 0,6 s, nie sofort.
6. **Kontrast:** Text mindestens 4,5:1 – auch kleine graue Labels. Die Tokens sind darauf geprüft; neue Farben ebenfalls prüfen. Auf der Auswahlfläche (`selection`, hell `#D5EAEB` seit 0.9.2, vorher `#E1F0F0`) erreicht `textTertiary` das nicht: Ausgewählte Listenzeilen zeigen Tertiärtext (Datum, Größe, Ordner) deshalb in `textSecondary`.
7. **Keine Bestätigungsdialoge** für umkehrbare Aktionen; stattdessen Rückgängig-Leiste unten mittig (8 s).
8. **Fensterleiste:** Franko zeichnet sie selbst (ADR 0014): Minimieren, Maximieren, Schließen als flache 16-px-Icons rechts in der Aktionsleiste bzw. in einer 36-px-Leiste mit Titel in Nebenfenstern; Schließen färbt sich beim Überfahren rot (`danger`). Ein 1-px-Rahmen in `windowFrame` grenzt das Fenster ab (nicht maximiert). Unter macOS die Ampelknöpfe des Systems. Die Systemleiste ist in den Einstellungen wählbar.
9. **Hell/Dunkel** folgt dem System, manuell umschaltbar. Dichte: komfortabel (Default) / kompakt.
10. **Statusleiste** unten über die ganze Breite (28 px, Hintergrund wie die Ordnerleiste, Meta-Schrift): was gerade läuft, je Konto und Ordner mit Fortschritt; Probleme mit Warnsymbol; sonst „Alles aktuell · Stand HH:MM“ in Tertiärfarbe. Die Rückgängig-Leiste schwebt darüber (ADR 0012).
11. **Schlank vor vollständig:** Selten gebrauchte Funktionen gehören in ein unauffälliges „…“-Menü statt in Knopfreihen (z. B. Mailkopf: HTML/Text, Details, Quelltext, eigenes Fenster). Überlange Texte werden abgeschnitten, nie über Icons oder Knöpfe gezeichnet.
12. **Menüs** (Kontextmenüs, „…“) liegen in einer Ebene über dem Fenster. Ein Klick daneben – links oder rechts – schließt das Menü und wirkt sonst nirgends; Esc schließt es ebenfalls.
13. **Trennlinien** neben Ordnerleiste und Liste (1 px) sind ziehbar: Greifzone 3 px links und 5 px rechts der Linie, Zeiger Doppelpfeil, beim Überfahren und Ziehen 3 px in Akzentfarbe. Grenzen: Ordnerleiste 180–480 px, Liste ab 280 px, rechts bleiben mindestens 320 px für die Vorschau. Gespeichert wird nur eine gezogene Breite; sonst gelten `sidebarWidth` und `listWidth`. Steht die Ordnerleiste rechts, liegt ihre ziehbare Linie links von ihr; im Layout *untereinander* ist die Linie unter der Liste ziehbar (Höhe ab 120 px, darunter bleiben mindestens 200 px für die Vorschau, Vorgabe `listHeight`).
14. **Layout-Varianten** (Konzept): Ordnerleiste links (Aktionsleiste über Liste und Vorschau), rechts oder ausgeblendet (dann reicht die Aktionsleiste über die ganze Breite, die Fensterknöpfe bleiben oben rechts); Liste und Vorschau nebeneinander, untereinander oder nur Liste. Einzeilige Listen zeigen Spaltenköpfe (Absender, Betreff, Ordner, Datum, Größe); Klick sortiert, Rechtsklick blendet Spalten ein und aus, Ziehen auf einen anderen Kopf verschiebt. Kompakte Dichte nutzt `listRowTwoLineCompact`, `listRowOneLineCompact` und `folderRowCompact`.

## Umsetzung in Iced

- Ein eigenes `Theme`-Modul in `franko-app` liest die Werte aus `tokens.json` (per `include_str!` + serde beim Start oder per Build-Skript als Konstanten). Keine Farbwerte direkt in Widgets.
- Widget-Stile über die `style`-Funktionen von Iced je Komponente (Button primär/sekundär/Icon, Listenzeile, Ordnereintrag, Chip, Siegel, Toast).
- Icons als SVG (`iced::widget::svg`, Quellen per `include_bytes!`), Farbe über den Stil, nicht im SVG.
- Inter wird mitgeliefert (OFL-1.1) und beim Start geladen; Fallback auf die Systemschrift.
