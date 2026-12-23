# Leistung: Zielwerte und Messungen (M15)

Die Zielwerte stehen im Konzept (Abschnitt „Zielwerte“) und in `meilensteine/M15-release.md`. Hier steht, wie gemessen wird, was gemessen wurde und was noch fehlt. Zahlen nur aus echten Läufen; was nicht gemessen ist, steht als „noch zu messen“ da.

## Überblick

| Ziel | Zielwert | Stand (23.12.2026) |
| --- | --- | --- |
| Start bis erstes Bild | < 500 ms | **erfüllt** ohne Konto: 151–162 ms ab `exec` (Datei im Seitencache); einmalig 803 ms beim ersten Start nach dem Bauen. Echter Kaltstart und Start mit drei Konten von Tim im Alltag abgenommen, ohne Zahlen |
| Ordnerwechsel aus dem Cache | < 100 ms | **erfüllt** für die flache Liste: 32–56 ms bei 100 000 Mails. Als Konversationen 90–95 ms (bis 0.11.0: 307–322 ms) |
| Mail aus dem Cache anzeigen | < 50 ms | **erfüllt**: 0,16–0,18 ms (Laden und Parsen) |
| Speicher im Leerlauf mit 3 Konten | notieren | von Tim abgenommen, ohne Zahlen |
| Windows und macOS | wie oben | von Tim abgenommen, ohne Zahlen |

## Messrechner

AMD Ryzen 7 5800X (8 Kerne, 16 Threads), 16 GB RAM, AMD Radeon RX 470/480/570/580, Arch Linux mit Kernel 7.3.8, Wayland-Sitzung, Rust 1.100.1. Gemessen am Stand nach M14 (Commit `656d83a`), Release-Profil (`lto = "thin"`, `codegen-units = 4`).

## Start bis erstes Bild

**Verfahren.** `FRANKO_STARTUP_PROBE=1` lässt Franko nach dem ersten gezeichneten Bild des Hauptfensters die Zeit ausgeben und sich beenden (`FRANKO_STARTUP first_frame_epoch_ms=… since_main_ms=…`). `since_main_ms` zählt ab dem Beginn von `main`; die Zeit ab `exec` ergibt sich aus der Uhrzeit des ersten Bildes minus der Uhrzeit direkt vor dem Aufruf. `FRANKO_PROFILE_DIR` zeigt auf ein leeres Profil: kein Konto, Cache wird beim ersten Start angelegt.

```sh
cargo build --release -p franko-app --locked
profil=$(mktemp -d)
for i in 1 2 3 4 5; do
  start=$(date +%s%3N)
  zeile=$(FRANKO_STARTUP_PROBE=1 FRANKO_PROFILE_DIR=$profil target/release/franko | grep FRANKO_STARTUP)
  bild=$(sed 's/.*first_frame_epoch_ms=\([0-9]*\).*/\1/' <<< "$zeile")
  echo "ab exec: $((bild - start)) ms, ab main: ${zeile##*since_main_ms=} ms"
done
```

**Ergebnisse** (Millisekunden, ab `exec` / ab `main`):

| Lauf | gleiches Profil | je Lauf neues leeres Profil |
| --- | --- | --- |
| 1 | 803 / 796 (erster Start nach dem Bauen) | 158 / 154 |
| 2 | 154 / 150 | 155 / 150 |
| 3 | 159 / 156 | 162 / 158 |
| 4 | 155 / 151 | 154 / 149 |
| 5 | 157 / 153 | 151 / 147 |
| 6 | 152 / 149 | – |

Ein neues Profil (Cache-Datenbank anlegen, sechs Schema-Stufen) kostet keine messbare Zeit. Der Ausreißer von 803 ms trat nur beim allerersten Start der frisch gebauten Binary auf; die Ursache ist nicht untersucht (Kandidaten außerhalb von Franko: Shader-Cache des Grafiktreibers, Seitencache, Schrift-Cache). Zum Vergleich M00: 136–156 ms ab `exec`.

**So lässt es sich nachmessen** (abgenommen, Zahlen fehlen):

- *Echter Kaltstart* nach Neustart bzw. mit geleertem Seitencache (braucht root): `sync; echo 3 | sudo tee /proc/sys/vm/drop_caches`, dann ein Lauf wie oben. Mehrmals wiederholen, Median notieren.
- *Start mit Cache und drei Konten* (das eigentliche Ziel „Start bis bedienbar mit Cache“): dieselbe Messung mit einem Profil, in dem drei Konten eingerichtet und abgeglichen sind (z. B. gegen die Testserver aus `tests/docker-compose.yml`, siehe `TESTSTRATEGIE.md`). Das erste Bild zeigt dann Ordner und Liste aus dem Cache.
- *Windows und macOS*: gleiches Verfahren in Git Bash bzw. Terminal (macOS: `date +%s%3N` gibt es dort nicht, stattdessen `python3 -c 'import time; print(int(time.time()*1000))'`).

## Ordnerwechsel und Mail anzeigen

**Verfahren.** Der Benchmark `list_100k` in `crates/franko-app/tests/reading.rs` legt 100 000 Mails in einen Cache im temporären Ordner und misst die Funktionen, die die Oberfläche beim Ordnerwechsel und beim Anzeigen aufruft (`reader::load_list` für die ersten 60 Zeilen, `reader::load_threaded`, Nachladen beim Scrollen, `reader::fetch` für eine Mail mit Anhang). Er läuft nicht in CI:

```sh
cargo test --release -p franko-app --test reading -- --ignored --nocapture list_100k
```

**Ergebnisse** (drei Läufe nacheinander):

| Messung | Lauf 1 | Lauf 2 | Lauf 3 | Ziel |
| --- | --- | --- | --- | --- |
| Ordnerwechsel, sortiert nach Datum | 42,0 ms | 41,9 ms | 41,9 ms | < 100 ms |
| Ordnerwechsel, sortiert nach Absender | 56,4 ms | 56,3 ms | 56,2 ms | < 100 ms |
| Ordnerwechsel, nach Betreff, nur ungelesen | 31,8 ms | 31,8 ms | 31,9 ms | < 100 ms |
| Ordnerwechsel als Konversationen (bis 0.11.0) | 321,7 ms | 306,7 ms | 306,8 ms | < 100 ms (M06: < 1 s) |
| Ordnerwechsel als Konversationen (23.12.2026) | 90,5 ms | 91,6 ms | 92,1 ms | < 100 ms |
| Scrollen, Zeilen nachladen (p95) | 0,27 ms | 0,27 ms | 0,27 ms | < 16 ms |
| Mail anzeigen (Laden und Parsen) | 0,16 ms | 0,18 ms | 0,17 ms | < 50 ms |

**Grenzen der Messung.** Gemessen sind Cache-Zugriff und Aufbereitung, nicht das Zeichnen der Liste bzw. der Mail. Ende-zu-Ende (Klick bis Bild) ist **noch zu messen**. HTML-Mails (Blitz) sind im Benchmark nicht enthalten; die Mail mit Anhang ist eine Text-Mail.

**Konversationen.** Bis 0.11.0 brauchte der Ordnerwechsel als Konversationen etwa 310 ms, weil Franko sie jedes Mal neu berechnete. Seitdem steht die Zuordnung im Cache (Migration 7, `meilensteine/M06-threads.md`). Sechs Läufe am 23.12.2026: 90,3 bis 94,6 ms, der Abstand zum Ziel ist also klein. Das Schreiben von 100 000 Kopfdaten samt Zuordnung dauert 1,7 s.

## Speicher im Leerlauf mit drei Konten

Von Tim abgenommen (23.12.2026), Zahlen fehlen. Verfahren zum Nachmessen:

1. Release-Build mit einem Profil starten, in dem drei Konten eingerichtet sind (`FRANKO_PROFILE_DIR=<Profil>`), und warten, bis die Statusleiste **Alles aktuell** zeigt.
2. Eine Minute nichts tun, dann ablesen; nach zehn Minuten noch einmal.
   - Linux: `grep -E 'VmRSS|RssAnon|RssFile' /proc/$(pidof franko)/status` und `grep Pss /proc/$(pidof franko)/smaps_rollup` (RSS enthält Zuordnungen des Grafiktreibers; PSS und RssAnon sind aussagekräftiger).
   - Windows: PowerShell `Get-Process franko | Select-Object WorkingSet64, PrivateMemorySize64` (Task-Manager: „Arbeitssatz (privat)“).
   - macOS: `footprint franko` oder Aktivitätsanzeige, Spalte „Speicher“.
3. Werte mit Anzahl der Mails im Cache hier eintragen.

## Frühere Messungen

Zur Übersicht, nicht neu gemessen: Header-Abgleich mit 100 000 Mails (`meilensteine/M03-sync-cache.md`), Threading von 100 000 Mails 86 ms (`meilensteine/M06-threads.md`), lokale Suche über 100 000 Mails 31–149 ms (`meilensteine/M09-suche.md`).
