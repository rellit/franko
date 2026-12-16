#!/usr/bin/env python3
"""Englische Hilfe auf englische UI-Namen umstellen (ADR 0013).

Früher stand in der englischen Hilfe `**Deutsch** (*English*)`, weil die App nur Deutsch sprach.
Seit sie Englisch kann, nennt die englische Hilfe die englischen Namen aus dem Katalog
`crates/franko-core/i18n/en/*.txt`. Das Skript

1. ersetzt `**Deutsch** (*English*)` durch `**<Katalog>**` (ohne Katalogeintrag: die Bedeutung
   aus der Klammer), auch für Pfade mit `→`;
2. ersetzt übrige `**Deutsch**`, die im Katalog oder in Schritt 1 vorkamen;
3. listet fett gesetzte Texte, die noch deutsch aussehen, zum Nacharbeiten von Hand.

Aufruf aus dem Repo-Wurzelordner: `python3 site/scripts/en-ui-names.py [--write]`.
Ohne `--write` zeigt es nur, was es ändern würde.
"""

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
CATALOG = ROOT / "crates/franko-core/i18n/en"
DOCS = ROOT / "site/src/content/docs/en"


def catalog() -> dict[str, str]:
    out: dict[str, str] = {}
    for f in sorted(CATALOG.glob("*.txt")):
        de = None
        for line in f.read_text(encoding="utf-8").splitlines():
            if line.startswith("#") or not line.strip():
                de = None if not line.strip() else de
                continue
            if line.startswith("= ") and de is not None:
                out.setdefault(de, line[2:])
                de = None
            elif not line.startswith("= "):
                de = line
    return out


def translate(de: str, cat: dict[str, str], meaning: str | None) -> str:
    """Übersetzt einen Namen oder einen Pfad `A → B`."""
    if de in cat:
        return cat[de]
    parts = [p.strip() for p in de.split("→")]
    meanings = [m.strip() for m in meaning.split("→")] if meaning else []
    if len(parts) > 1:
        out = []
        for i, p in enumerate(parts):
            m = meanings[i] if len(meanings) == len(parts) else None
            out.append(translate(p, cat, m))
        return " → ".join(out)
    return meaning if meaning else de


GERMANISH = re.compile(r"[äöüÄÖÜß]|\b(und|oder|der|die|das|nicht|Ordner|Konto|Einstellungen|anzeigen|Alle)\b")


def main() -> int:
    write = "--write" in sys.argv
    cat = catalog()
    pair = re.compile(r"\*\*([^*\n]{1,80})\*\* \(\*([^*)\n]{1,80})\*\)")
    learned: dict[str, str] = {}
    pages = sorted(DOCS.rglob("*.md")) + sorted(DOCS.rglob("*.mdx"))
    texts = {p: p.read_text(encoding="utf-8") for p in pages}
    for p, text in texts.items():
        for de, meaning in pair.findall(text):
            learned.setdefault(de, translate(de, cat, meaning))
    names = {**learned, **{k: v for k, v in cat.items() if len(k) <= 60}}
    leftovers = []
    for p, text in texts.items():
        new = pair.sub(lambda m: f"**{translate(m.group(1), cat, m.group(2))}**", text)

        def bold(m: re.Match) -> str:
            inner = m.group(1)
            if inner in names:
                return f"**{names[inner]}**"
            if "→" in inner:
                return f"**{translate(inner, names, None)}**"
            return m.group(0)

        new = re.sub(r"\*\*([^*\n]{1,80})\*\*", bold, new)
        for b in re.findall(r"\*\*([^*\n]{1,80})\*\*", new):
            if GERMANISH.search(b):
                leftovers.append(f"{p.relative_to(ROOT)}: **{b}**")
        if new != text:
            print(f"geändert: {p.relative_to(ROOT)}")
            if write:
                p.write_text(new, encoding="utf-8")
    if leftovers:
        print("\nNoch deutsch aussehend (von Hand prüfen):")
        print("\n".join(sorted(set(leftovers))))
    return 0


if __name__ == "__main__":
    sys.exit(main())
