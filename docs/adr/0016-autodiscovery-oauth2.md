# 0016 – Autodiscovery und OAuth2 ohne `oauth2`-Crate

- **Status:** angenommen
- **Datum:** 2026-12-16
- **Meilenstein:** M13

## Kontext

M13 verlangt Autodiscovery (Anbieter-Autoconfig, Thunderbird-ISPDB, MX, DNS-SRV, Raten) und OAuth2
(Authorization Code mit PKCE, System-Browser, Loopback-Weiterleitung, Token-Erneuerung). Das Konzept
nennt als Bausteine `reqwest`, `hickory-resolver` und `oauth2`.

## Optionen (OAuth2)

| Option | Vorteile | Nachteile | Lizenz |
| --- | --- | --- | --- |
| A: `oauth2`-Crate | verbreitet, typisierte Abläufe | bringt in der aktuellen Fassung `reqwest` 0.12 mit; Franko nutzt 0.13 → zweiter HTTP-Stapel (hyper, h2, rustls-Anbindung) im Binary; für den einen Ablauf viel Abstraktion | MIT/Apache-2.0 |
| **B: eigener Ablauf in `franko-discovery::oauth`** | ~250 Zeilen, nutzt den vorhandenen HTTP-Client (keine Cookies, kein Referer, Größenlimit), keine Doppel-Abhängigkeit, vollständig getestet (RFC-7636-Beispiel, Loopback) | eigene Pflege; Sonderfälle einzelner Anbieter selbst nachziehen | – |

## Entscheidung

- **OAuth2: B.** PKCE (S256) nach RFC 7636, Loopback auf `127.0.0.1` mit freiem Port nach RFC 8252,
  `state`-Prüfung, Erneuerung nach RFC 6749 §6. Tokens gehen in den Schlüsselbund, `Debug` zeigt sie nie.
  Vorkonfigurierte Anbieter (Google, Microsoft) folgen erst nach Registrierung der Client-IDs durch den
  Maintainer; bis dahin ist OAuth2 mit eigenen Endpunkten und eigener Client-ID nutzbar.
- **DNS: `hickory-resolver` 0.26** (MIT/Apache-2.0) ohne Standard-Features, nur `system-config` und
  `tokio`: SRV- und MX-Abfragen mit der Resolver-Konfiguration des Systems.
- **XML: `roxmltree`** (MIT/Apache-2.0), steckt über `fontdb` schon im Baum; fehlertolerant, ein
  kaputter Server-Eintrag fällt weg, nicht die Datei.
- **HTTP:** der `Fetcher` aus `franko-net`, Größenlimit 256 KiB, Zeitlimit 6 s je Quelle.

## Folgen

- Die Suche läuft hinter einem `Net`-Trait; die Reihenfolge ist mit einem Netz aus Tabellen
  getestet (Unit). Der Integrationstest (`franko-discovery/tests/discovery.rs`) nutzt den echten
  `SystemNet` mit `SystemNet::with_name_server` gegen einen kleinen UDP-DNS-Server im Test (SRV, MX)
  und einen lokalen HTTP-Server für Autoconfig und ISPDB.
- OAuth2 ist im Backend vollständig: `oauth::start_authorization` → `Authorization::finish` →
  `tokens::TokenStore` (Schlüsselbund, Erneuerung; ADR 0017). Test gegen einen lokalen
  Anmeldeserver und die IMAP-/SMTP-Mocks (`franko-discovery/tests/oauth.rs`).
- Per HTTP (ohne TLS) geladene Konfigurationen sind als unsicher markiert; unverschlüsselte Vorschläge
  übernimmt der Assistent nur nach ausdrücklicher Bestätigung.
- Die ISPDB erfährt nur die Domain, der Anbieter beim eigenen Autoconfig zusätzlich die Adresse (wie
  bei Thunderbird).
