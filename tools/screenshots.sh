#!/bin/sh
# Screenshots für Website und Hilfe neu erzeugen (Verfahren: docs/plan/SCREENSHOTS.md).
# Zeichnet die echte App headless (tiny-skia, Faktor 2) mit erfundenen Konten auf Mock-Servern,
# je Sprache ein eigener Prozess, jeweils hell und dunkel.
set -eu
cd "$(dirname "$0")/.."
for lang in de en; do
    ICED_TEST_BACKEND=tiny-skia FRANKO_SCREENSHOTS="$lang" \
        cargo test -q -p franko-app --test screenshots -- --ignored --nocapture
done
echo "Fertig: site/src/assets/screens/ (deutsch) und site/src/assets/screens/en/ (englisch)"
